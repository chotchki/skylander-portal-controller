//! The TV's one input router (openspec AP, design decision 2). `route_input`
//! reads every pad, the keys the widgets don't take (the arrows, Esc,
//! NumpadEnter) and the presses posted to `/api/_test/tv/press`, then hands
//! the frame to the top layer only: an intro playing over the portal or the
//! level takes any button or key as its skip and nothing under it sees the
//! press; a modal open under it (AH.26's Restart chapter, [`ModalOpen`])
//! hears it as [`TvInput`]s, the level's pads still; while the level shows,
//! its layer takes the pads ([`crate::pad`], AG.20) and the screen hears
//! nothing; otherwise the screen gets it as [`TvInput`]s. Mapping is
//! positional (the design doc's Controllers): South activates, East goes
//! back, Mode is Home (nothing yet), the D-pad, the arrows and the left
//! stick move, held ones repeating per [`NavRepeat`].
//!
//! Enter and Space are never mapped: `bevy_ui_widgets`' button takes them
//! from the focused entity, so nothing activates twice.
//!
//! Then [`keep_focus`] puts the focus back on one of the screen's choices if
//! it strayed and [`act_on_input`] does what the screen heard: Activate
//! presses the focused button, Back closes the startup-error screens.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::ecs::system::SystemParam;
use bevy::input::InputSystems;
use bevy::input::gamepad::{
    Gamepad, GamepadButton, gamepad_connection_system, gamepad_event_processing_system,
};
use bevy::input_focus::{AutoFocus, FocusCause, InputFocus, InputFocusVisible};
use bevy::math::CompassOctant;
use bevy::prelude::*;
use bevy::ui::{InteractionDisabled, Pressed};
// Not the prelude's `Button`: that's bevy_ui's deprecated one.
use bevy::ui_widgets::{Activate, Button};
use serde::Serialize;
use tracing::{debug, info};

use crate::hero::{HeroActions, HeroInput, HeroRest};
use crate::intro::{IntroEvent, IntroQueue};
use crate::intro_player::{self, IntroOverlay};
use crate::pad::{self, FacesPrinted, HeroPad, LevelPads, Pause, labels};
use crate::pause::{self, OverlayShot, OverlayShots};
use crate::tv_state::Current;

/// Long enough that a tap is one move; a hold starts repeating after it.
pub(crate) const REPEAT_DELAY: Duration = Duration::from_millis(400);

/// A hold's pace, about seven moves a second: quick through a list, slow
/// enough to let go on the one wanted.
pub(crate) const REPEAT_EVERY: Duration = Duration::from_millis(150);

/// The left stick moves only past this deflection (0 to 1), so a stick
/// resting off centre moves nothing.
pub(crate) const STICK_THRESHOLD: f32 = 0.5;

/// Posted presses waiting for the router; more than this and the oldest go.
const POSTED_MAX: usize = 64;

/// A choice's name, for the router's focus and the mirror's `focus`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FocusId(pub(crate) &'static str);

/// What a press means to the screen under it.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TvInput {
    /// South or NumpadEnter: press the focused choice.
    Activate,
    /// East or Esc.
    Back,
    /// Mode: nothing until the design doc's Open question 1 says what Home does.
    Home,
    /// The D-pad, the arrows or the left stick: a press, then repeats while held.
    Move(CompassOctant),
}

/// A press posted to `/api/_test/tv/press`, by the name the route takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TestPress {
    South,
    East,
    Mode,
    Up,
    Down,
    Left,
    Right,
}

impl TestPress {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "south" => Self::South,
            "east" => Self::East,
            "mode" => Self::Mode,
            "up" => Self::Up,
            "down" => Self::Down,
            "left" => Self::Left,
            "right" => Self::Right,
            _ => return None,
        })
    }

    /// What the screen makes of it; a posted direction is one move, no hold.
    fn input(self) -> TvInput {
        match self {
            Self::South => TvInput::Activate,
            Self::East => TvInput::Back,
            Self::Mode => TvInput::Home,
            Self::Up => TvInput::Move(CompassOctant::North),
            Self::Down => TvInput::Move(CompassOctant::South),
            Self::Left => TvInput::Move(CompassOctant::West),
            Self::Right => TvInput::Move(CompassOctant::East),
        }
    }
}

/// Presses posted over HTTP, waiting for the router, which takes one a
/// frame, as a hand would.
#[derive(Resource, Clone, Default)]
pub(crate) struct PostedPresses(Arc<Mutex<VecDeque<TestPress>>>);

impl PostedPresses {
    pub(crate) fn push(&self, press: TestPress) {
        let mut queue = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if queue.len() == POSTED_MAX {
            queue.pop_front();
        }
        queue.push_back(press);
    }

    pub(crate) fn pop(&self) -> Option<TestPress> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).pop_front()
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

/// One frame of input as the router read it, before a layer takes it.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Frame {
    /// A pad button or key went down, or a press was posted: an intro's skip.
    pub(crate) pressed: bool,
    /// What the screen would make of it, in order.
    pub(crate) inputs: Vec<TvInput>,
}

/// A modal's choices are open over the level or the screen (AH.26's
/// Restart chapter): the router hands it the frame as [`TvInput`]s, under
/// an intro. Whatever draws the modal keeps this.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ModalOpen(pub(crate) bool);

/// Whether a modal holds the pads, the router's one notion of it: Restart
/// chapter's ([`ModalOpen`]), a dialogue's yes-or-no question (AU.6,
/// `crate::yes_no::PromptOpen`) or the level's completion screen (AU.5,
/// `crate::completion::CompletionOpen`) or the card game's hand select and
/// quit confirm (openspec AS.555, AS.557, `crate::card_screens`). The question and the completion
/// screen each step aside while the portal holds the level (its alert, an
/// arrival card), so neither is answered blind under it.
#[derive(SystemParam)]
pub(crate) struct Modals<'w> {
    restart: Option<Res<'w, ModalOpen>>,
    prompt: Option<Res<'w, crate::yes_no::PromptOpen>>,
    completion: Option<Res<'w, crate::completion::CompletionOpen>>,
    cards: Option<Res<'w, crate::card_screens::CardScreensOpen>>,
    /// A puzzle lock's board (openspec AS.1690, `crate::lock_screen`).
    #[cfg(feature = "played-lock-puzzles")]
    lock_board: Option<Res<'w, crate::lock_screen::LockBoardOpen>>,
}

impl Modals<'_> {
    #[cfg(feature = "played-lock-puzzles")]
    fn lock_board_holds(&self) -> bool {
        self.lock_board.as_ref().is_some_and(|b| b.0)
    }

    #[cfg(not(feature = "played-lock-puzzles"))]
    fn lock_board_holds(&self) -> bool {
        false
    }

    pub(crate) fn hold(&self) -> bool {
        self.restart.as_ref().is_some_and(|m| m.0)
            || self.prompt.as_ref().is_some_and(|p| p.0)
            || self.completion.as_ref().is_some_and(|c| c.0)
            || self.cards.as_ref().is_some_and(|c| c.0)
            || self.lock_board_holds()
    }
}

/// Who takes a frame's input: the top layer, and only it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layer {
    /// An intro over the portal or the level: any button or key skips it.
    Intro,
    /// A modal's choices ([`ModalOpen`]): the screen's moves and presses,
    /// over the level, whose pads move no one meanwhile.
    Modal,
    /// The level (AG.20): its own read of the pads.
    Level,
    /// The screen's own choices.
    Screen,
}

/// What the top layer did with a frame.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Taken {
    Skip,
    /// The level reads the pads itself ([`crate::pad::Seat`]).
    Level,
    Screen(Vec<TvInput>),
    Nothing,
}

impl Layer {
    pub(crate) fn top(intro_playing: bool, level_shows: bool) -> Self {
        if intro_playing {
            Self::Intro
        } else if level_shows {
            Self::Level
        } else {
            Self::Screen
        }
    }

    /// The top layer with a modal open or not: a modal over anything but
    /// an intro.
    pub(crate) fn over(self, modal: bool) -> Self {
        match self {
            Self::Intro => self,
            _ if modal => Self::Modal,
            _ => self,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Intro => "intro",
            Self::Modal => "modal",
            Self::Level => "level",
            Self::Screen => "screen",
        }
    }

    /// The frame as this layer takes it; nothing passes under it.
    pub(crate) fn take(self, frame: Frame) -> Taken {
        match self {
            // A stick move is no button: it neither skips nor reaches the screen.
            Self::Intro if frame.pressed => Taken::Skip,
            Self::Intro => Taken::Nothing,
            Self::Level => Taken::Level,
            Self::Screen | Self::Modal if frame.inputs.is_empty() => Taken::Nothing,
            Self::Screen | Self::Modal => Taken::Screen(frame.inputs),
        }
    }
}

/// A held direction as moves: one on the press, the first repeat
/// [`REPEAT_DELAY`] later, then one every [`REPEAT_EVERY`] until it's let go.
#[derive(Debug, Default)]
pub(crate) struct NavRepeat {
    /// The direction held and when its next move is due.
    held: Option<(CompassOctant, Duration)>,
    /// The hold down now moves nothing until it's let go (a layer above took it).
    swallowed: bool,
}

impl NavRepeat {
    /// `dpad` is the D-pad and arrows (each axis -1, 0 or 1), `stick` the
    /// left stick, `now` any steady clock. The D-pad wins over the stick.
    pub(crate) fn step(&mut self, dpad: Vec2, stick: Vec2, now: Duration) -> Option<CompassOctant> {
        let Some(dir) = held_direction(dpad, stick) else {
            *self = Self::default();
            return None;
        };
        let moved = match self.held {
            Some((was, due)) if was == dir => {
                if now < due {
                    return None;
                }
                // On the cadence, not a frame late each time; after a
                // stall, one move and the cadence again from here.
                let next = due + REPEAT_EVERY;
                self.held = Some((dir, if next > now { next } else { now + REPEAT_EVERY }));
                dir
            }
            // A press, or the hold turned to another direction: a new
            // press, which a layer above can swallow again this frame.
            _ => {
                self.held = Some((dir, now + REPEAT_DELAY));
                self.swallowed = false;
                dir
            }
        };
        (!self.swallowed).then_some(moved)
    }

    /// The hold down now, if any, moves nothing more until it's let go.
    pub(crate) fn swallow(&mut self) {
        if self.held.is_some() {
            self.swallowed = true;
        }
    }
}

/// The direction a frame holds, if any; the stick only past [`STICK_THRESHOLD`].
fn held_direction(dpad: Vec2, stick: Vec2) -> Option<CompassOctant> {
    let v = if dpad != Vec2::ZERO {
        dpad
    } else if stick.length() >= STICK_THRESHOLD {
        stick
    } else {
        return None;
    };
    Dir2::new(v).ok().map(CompassOctant::from)
}

/// The press half of a frame from the keys and pads, with the D-pad and
/// arrows held (each axis clamped to -1..1) and the most deflected stick;
/// with `flags` (AS.440's taken) their key and button press nothing.
/// A direction pressed this frame counts as held in it, so a tap whose
/// press and release land in one frame still moves (AH.279: GameController
/// drains a pad's queue each frame, both halves of a quick tap with it).
pub(crate) fn read_devices<'a>(
    keys: Option<&ButtonInput<KeyCode>>,
    pads: impl Iterator<Item = &'a Gamepad>,
    flags: bool,
) -> (Frame, Vec2, Vec2) {
    let mut frame = Frame::default();
    let mut dpad = Vec2::ZERO;
    let mut stick = Vec2::ZERO;
    let mapped = [
        (GamepadButton::South, TvInput::Activate),
        (GamepadButton::East, TvInput::Back),
        (GamepadButton::Mode, TvInput::Home),
    ];
    for pad in pads {
        // A flag's press (openspec AS.440) is no "any button" while flags
        // are taken: flagging an intro doesn't skip it.
        frame.pressed |= pad
            .get_just_pressed()
            .any(|b| !(flags && *b == crate::flags::FLAG_BUTTON));
        for (button, input) in mapped {
            if pad.just_pressed(button) {
                frame.inputs.push(input);
            }
        }
        dpad += axes(|b| pad.pressed(b) || pad.just_pressed(b), DPAD);
        if pad.left_stick().length() > stick.length() {
            stick = pad.left_stick();
        }
    }
    if let Some(keys) = keys {
        frame.pressed |= keys
            .get_just_pressed()
            .any(|k| !(flags && *k == crate::flags::FLAG_KEY));
        if keys.just_pressed(KeyCode::NumpadEnter) {
            frame.inputs.push(TvInput::Activate);
        }
        if keys.just_pressed(KeyCode::Escape) {
            frame.inputs.push(TvInput::Back);
        }
        dpad += axes(|k| keys.pressed(k) || keys.just_pressed(k), ARROWS);
    }
    (frame, dpad.clamp(Vec2::NEG_ONE, Vec2::ONE), stick)
}

/// Up, down, left, right.
const DPAD: [GamepadButton; 4] = [
    GamepadButton::DPadUp,
    GamepadButton::DPadDown,
    GamepadButton::DPadLeft,
    GamepadButton::DPadRight,
];

const ARROWS: [KeyCode; 4] = [
    KeyCode::ArrowUp,
    KeyCode::ArrowDown,
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
];

fn axes<T: Copy>(held: impl Fn(T) -> bool, [up, down, left, right]: [T; 4]) -> Vec2 {
    let axis =
        |plus: T, minus: T| f32::from(u8::from(held(plus))) - f32::from(u8::from(held(minus)));
    Vec2::new(axis(right, left), axis(up, down))
}

pub(crate) struct InputRouter;

impl Plugin for InputRouter {
    fn build(&self, app: &mut App) {
        // Console-style: the focus ring shows from the start (a mouse press
        // hides it, the next pad or key input brings it back).
        app.add_message::<TvInput>()
            // The overlays tell the shots when they come and go.
            .add_message::<crate::tv_state::Redrawn>()
            .insert_resource(InputFocusVisible(true))
            .init_resource::<LevelPads>()
            // Between a pad's connection and its first axis event, so its
            // move stick reads raw from that event on.
            .add_systems(
                PreUpdate,
                pad::read_sticks_raw
                    .after(gamepad_connection_system)
                    .before(gamepad_event_processing_system),
            )
            .add_systems(
                PreUpdate,
                (route_input, pause::hold_time, keep_focus, act_on_input)
                    .chain()
                    .after(InputSystems),
            )
            .add_systems(Update, pause::show_overlay);
    }
}

/// The router. Its repeats step on the real clock (AH.279): the level's
/// clock stops under a hold, an alert's or a modal's over it, where a held
/// direction still has to repeat.
fn route_input(
    time: Res<Time<Real>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    pads: Query<(Entity, &Gamepad)>,
    presses: Option<Res<PostedPresses>>,
    mut repeat: Local<NavRepeat>,
    mut queue: Option<ResMut<IntroQueue>>,
    mut visible: Option<ResMut<InputFocusVisible>>,
    mut level: ResMut<LevelPads>,
    (hero, rest): (Option<ResMut<HeroInput>>, Option<ResMut<HeroRest>>),
    actions: Option<ResMut<HeroActions>>,
    modals: Modals,
    ending: Option<Res<crate::completion::LevelEnding>>,
    mut out: MessageWriter<TvInput>,
    flags: Option<Res<crate::flags::FlagsTaken>>,
    #[cfg(any(feature = "test-hooks", test))] note: Option<Res<crate::capture_note::NoteOpen>>,
) {
    // A capture's note prompt (openspec AS.805) takes the keys and the pads
    // alone: nothing passes to an intro, a modal, the level or the screen.
    #[cfg(any(feature = "test-hooks", test))]
    let noting = note.is_some_and(|n| n.is_open());
    #[cfg(not(any(feature = "test-hooks", test)))]
    let noting = false;
    let (mut frame, dpad, stick) = read_devices(
        keys.as_deref(),
        pads.iter().map(|(_, p)| p),
        flags.is_some(),
    );
    let level_pads = level.frames(pads.iter());
    let moved = repeat.step(dpad, stick, time.elapsed());
    frame.inputs.extend(moved.map(TvInput::Move));
    if let Some(press) = presses.and_then(|p| p.pop()) {
        info!(?press, "tv press posted");
        frame.pressed = true;
        frame.inputs.push(press.input());
    }
    if (frame.pressed || moved.is_some())
        && let Some(visible) = visible.as_mut()
        && !visible.0
    {
        visible.0 = true;
    }

    let playing = queue.as_ref().is_some_and(|q| q.playing().is_some());
    let layer = if noting {
        // As under a modal: the pads move no one, a face held through it
        // stays the hero's only once let go.
        Layer::Modal
    } else {
        Layer::top(playing, level.shows()).over(modals.hold())
    };
    if noting || matches!(layer, Layer::Intro | Layer::Level) {
        repeat.swallow();
    }
    // The hero reads the walking pad only while the level's layer is on top
    // and the portal doesn't hold the level (AG.29); under an intro or a
    // hold, nothing, and a face held through it stays his only once let go.
    let held = level.held();
    // A level's end holds the players as the original's gameplay pause
    // does, its clock running on (AS.125): as under a layer above.
    let ending = ending.is_some_and(|e| e.0);
    let mut release = false;
    let walked = match (layer, level.seat_mut()) {
        (Layer::Level, Some(seat)) if held => {
            // Past the hold's first frame no attack is kept for a step
            // after it (AH.24's attacks under AG.29's hold).
            release = seat.holding();
            Some(seat.hold(&level_pads))
        }
        (Layer::Level, Some(seat)) if !ending => Some(seat.step(&level_pads)),
        (_, Some(seat)) => {
            seat.swallow(&level_pads);
            Some(HeroPad::STILL)
        }
        (_, None) => None,
    };
    if let (Some(walked), Some(mut actions)) = (walked, actions) {
        let next = {
            let mut a = *actions;
            if release {
                a.release();
            } else {
                a.frame(walked.actions(), walked.tapped());
            }
            a
        };
        if *actions != next {
            *actions = next;
        }
    }
    if let (Some(walked), Some(mut hero)) = (walked, hero)
        && (hero.0.stick, hero.0.buttons) != (walked.stick, walked.buttons)
    {
        hero.0.stick = walked.stick;
        hero.0.buttons = walked.buttons;
    }
    if let (Some(walked), Some(mut rest)) = (walked, rest)
        && rest.0 != walked.rest()
    {
        rest.0 = walked.rest();
    }
    let taken = if noting {
        Taken::Nothing
    } else {
        layer.take(frame)
    };
    match taken {
        Taken::Skip => {
            if let Some(queue) = queue.as_mut() {
                info!("intro skipped by a key or button");
                intro_player::apply(queue, IntroEvent::Skip);
            }
        }
        Taken::Screen(inputs) => {
            for input in inputs {
                debug!(?input, "tv input");
                out.write(input);
            }
        }
        Taken::Level | Taken::Nothing => {}
    }
}

/// Where the focus belongs on a screen whose choices are `(entity, id,
/// default)`: where it is if that's one of them, else the one with the id it
/// last had (a button respawned under it), else the default; nowhere on a
/// screen without choices.
pub(crate) fn reseed<'a>(
    now: Option<Entity>,
    choices: &[(Entity, &'a str, bool)],
    last: Option<&str>,
) -> Option<(Entity, &'a str)> {
    now.and_then(|e| choices.iter().find(|c| c.0 == e))
        .or_else(|| last.and_then(|id| choices.iter().find(|c| c.1 == id)))
        .or_else(|| choices.iter().find(|c| c.2))
        .map(|c| (c.0, c.1))
}

/// Focus never strays from the screen's choices (a click off a button clears
/// it, a respawned button takes its entity along): it goes back per
/// [`reseed`], the default being the `AutoFocus` one. An intro's overlay
/// keeps it while it plays.
fn keep_focus(
    focus: Option<ResMut<InputFocus>>,
    choices: Query<(Entity, &FocusId, Has<AutoFocus>)>,
    overlays: Query<(), With<IntroOverlay>>,
    mut last: Local<Option<&'static str>>,
) {
    let Some(mut focus) = focus else {
        return;
    };
    let now = focus.get();
    if now.is_some_and(|e| overlays.contains(e)) {
        return;
    }
    let choices: Vec<_> = choices
        .iter()
        .map(|(e, id, auto)| (e, id.0, auto))
        .collect();
    let Some((entity, id)) = reseed(now, &choices, *last) else {
        return;
    };
    *last = Some(id);
    if now != Some(entity) {
        debug!(choice = id, "focus back on the screen's choice");
        focus.set(entity, FocusCause::Navigated);
    }
}

/// The screen's inputs. Activate presses the focused button, which shows
/// `Pressed` until South and NumpadEnter are both up; Back closes the
/// startup-error screens; Home does nothing yet; Move waits for AP.7's
/// navigator.
fn act_on_input(
    mut commands: Commands,
    mut inputs: MessageReader<TvInput>,
    focus: Option<Res<InputFocus>>,
    buttons: Query<(), (With<Button>, Without<InteractionDisabled>)>,
    current: Option<Res<Current>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    pads: Query<&Gamepad>,
    mut held: Local<Option<Entity>>,
    mut exit: MessageWriter<AppExit>,
) {
    let down = pads.iter().any(|p| p.pressed(GamepadButton::South))
        || keys.is_some_and(|k| k.pressed(KeyCode::NumpadEnter));
    if !down
        && let Some(was) = held.take()
        && let Ok(mut button) = commands.get_entity(was)
    {
        button.try_remove::<Pressed>();
    }
    for input in inputs.read() {
        match *input {
            TvInput::Activate => {
                let focused = focus.as_ref().and_then(|f| f.get());
                let Some(button) = focused.filter(|e| buttons.contains(*e)) else {
                    continue;
                };
                commands.entity(button).insert(Pressed);
                *held = Some(button);
                commands.trigger(Activate { entity: button });
            }
            TvInput::Back => {
                if let Some(current) = current.as_ref().filter(|c| c.screen.escape_quits()) {
                    info!(screen = ?current.screen, "closing on back");
                    exit.write(AppExit::Success);
                }
            }
            TvInput::Home | TvInput::Move(_) => {}
        }
    }
}

/// The pads as the router reads them, and the level's layer (AG.20).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct InputShot {
    /// Who takes the pads: `intro`, `modal`, `level` or `screen`.
    pub layer: String,
    /// Connected, in the order they connected.
    pub pads: Vec<PadShot>,
    /// While the level shows and waits: `start` or `controller`.
    pub pause: Option<String>,
    /// The waiting level's overlay as drawn.
    pub overlay: Option<OverlayShot>,
    /// The walking pad's stick as the hero read it this frame, raw; none
    /// while no level shows.
    pub hero_stick: Option<[f32; 2]>,
    /// The attacks the walking pad holds this frame (AH.24, pad-input's The
    /// face buttons attack: the first, second, third and a fourth no
    /// position raises yet); none while no level shows.
    pub hero_actions: Option<[bool; 4]>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PadShot {
    pub name: String,
    pub vendor: Option<u16>,
    pub product: Option<u16>,
    /// The resolver's pick: `xbox`, `nintendo` or `position`.
    pub labels: String,
    /// The left stick as stored, raw.
    pub stick: [f32; 2],
    /// This pad walks the hero.
    pub walking: bool,
}

/// The pads in the order they connected, the layer that takes them, and
/// while the level shows, who walks, why it waits and its overlay as drawn,
/// over the level's camera or not; and the focused choice. Their part of
/// `/api/_test/tv` (openspec AQ.8).
#[derive(SystemParam)]
pub(crate) struct InputShots<'w, 's> {
    level: Option<Res<'w, LevelPads>>,
    gamepads: Query<
        'w,
        's,
        (
            &'static Gamepad,
            Option<&'static Name>,
            Option<&'static FacesPrinted>,
        ),
    >,
    overlay: OverlayShots<'w, 's>,
    actions: Option<Res<'w, HeroActions>>,
    focus: Option<Res<'w, InputFocus>>,
    choices: Query<'w, 's, &'static FocusId>,
    modals: Modals<'w>,
}

impl InputShots<'_, '_> {
    pub(crate) fn shot(&self, intro_playing: bool) -> InputShot {
        let Some(level) = self.level.as_ref() else {
            return InputShot::default();
        };
        let seat = level.seat();
        let pads = level
            .order()
            .iter()
            .filter_map(|e| self.gamepads.get(*e).ok().map(|g| (*e, g)))
            .map(|(entity, (pad, name, printed))| {
                let stick = pad.left_stick();
                PadShot {
                    name: name.map(|n| n.as_str().to_owned()).unwrap_or_default(),
                    vendor: pad.vendor_id(),
                    product: pad.product_id(),
                    labels: labels(pad, printed).name().to_owned(),
                    stick: [stick.x, stick.y],
                    walking: seat.and_then(|s| s.walking()) == Some(entity),
                }
            })
            .collect();
        InputShot {
            layer: Layer::top(intro_playing, level.shows())
                .over(self.modals.hold())
                .name()
                .to_owned(),
            pads,
            pause: seat.and_then(|s| s.pause()).map(|p| {
                match p {
                    Pause::Start { .. } => "start",
                    Pause::NoPad => "controller",
                }
                .to_owned()
            }),
            overlay: self.overlay.shot(),
            hero_stick: seat.map(|s| [s.last().stick.x, s.last().stick.y]),
            hero_actions: seat.and(self.actions.as_ref().map(|a| a.held)),
        }
    }

    /// The focused choice's id.
    pub(crate) fn focus(&self) -> Option<String> {
        self.focus
            .as_ref()
            .and_then(|f| f.get())
            .and_then(|e| self.choices.get(e).ok())
            .map(|id| id.0.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    fn at(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    const UP: Vec2 = Vec2::Y;

    /// The moves a hold of `dpad` makes, sampled every 10 ms from 0 to `until_ms`.
    fn moves(dpad: Vec2, until_ms: u64) -> Vec<u64> {
        let mut repeat = NavRepeat::default();
        (0..=until_ms)
            .step_by(10)
            .filter(|ms| repeat.step(dpad, Vec2::ZERO, at(*ms)).is_some())
            .collect()
    }

    #[test]
    fn a_press_moves_once_then_repeats_after_the_delay_at_the_interval() {
        let delay = REPEAT_DELAY.as_millis() as u64;
        let every = REPEAT_EVERY.as_millis() as u64;
        // One on the press, none before the delay, then one per interval.
        let want: Vec<u64> = std::iter::once(0)
            .chain((0..4).map(|n| delay + n * every))
            .collect();
        assert_eq!(moves(UP, delay + 3 * every + 9), want);
        let mut repeat = NavRepeat::default();
        assert_eq!(
            repeat.step(UP, Vec2::ZERO, Duration::ZERO),
            Some(CompassOctant::North)
        );
        assert_eq!(repeat.step(UP, Vec2::ZERO, REPEAT_DELAY - MS), None);
        assert_eq!(
            repeat.step(UP, Vec2::ZERO, REPEAT_DELAY),
            Some(CompassOctant::North)
        );
    }

    #[test]
    fn a_release_stops_the_repeats_and_the_next_press_moves_at_once() {
        let mut repeat = NavRepeat::default();
        assert!(repeat.step(UP, Vec2::ZERO, at(0)).is_some());
        assert_eq!(repeat.step(Vec2::ZERO, Vec2::ZERO, at(100)), None);
        // Released past when the repeat was due: nothing.
        assert_eq!(repeat.step(Vec2::ZERO, Vec2::ZERO, at(1000)), None);
        assert_eq!(
            repeat.step(-Vec2::X, Vec2::ZERO, at(1010)),
            Some(CompassOctant::West)
        );
        // Turning while held is a new press.
        assert_eq!(
            repeat.step(Vec2::X, Vec2::ZERO, at(1020)),
            Some(CompassOctant::East)
        );
        assert_eq!(repeat.step(Vec2::X, Vec2::ZERO, at(1030)), None);
    }

    /// AH.279: a D-pad tap whose press and release reach Bevy in one frame
    /// (GameController drains both halves of a quick tap together) moves
    /// the router as a hold of one frame would; an arrow key's the same.
    #[test]
    fn a_tap_inside_one_frame_still_moves() {
        use crate::test_support::test_pad;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::input::InputPlugin));
        let pad = test_pad::connect(&mut app, None, None);
        app.update();
        test_pad::button(&mut app, pad, GamepadButton::DPadRight, true);
        test_pad::button(&mut app, pad, GamepadButton::DPadRight, false);
        app.update();
        let mut q = app.world_mut().query::<&Gamepad>();
        let (frame, dpad, stick) = read_devices(None, q.iter(app.world()), false);
        assert!(frame.pressed);
        assert_eq!(dpad, Vec2::X, "the tap counts as held this frame");
        let mut repeat = NavRepeat::default();
        assert_eq!(repeat.step(dpad, stick, at(0)), Some(CompassOctant::East));
        // Counted for its own frame only, so one tap never repeats.
        app.update();
        let (_, dpad, _) = read_devices(None, q.iter(app.world()), false);
        assert_eq!(dpad, Vec2::ZERO);

        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::ArrowLeft);
        keys.release(KeyCode::ArrowLeft);
        let (_, dpad, _) = read_devices(Some(&keys), std::iter::empty(), false);
        assert_eq!(dpad, -Vec2::X);
    }

    #[test]
    fn the_stick_moves_only_past_its_threshold() {
        let mut repeat = NavRepeat::default();
        let under = Vec2::new(0.0, -(STICK_THRESHOLD - 0.01));
        for ms in (0..2000).step_by(10) {
            assert_eq!(repeat.step(Vec2::ZERO, under, at(ms)), None, "{ms} ms");
        }
        let past = Vec2::new(0.0, -0.9);
        assert_eq!(
            repeat.step(Vec2::ZERO, past, at(2000)),
            Some(CompassOctant::South)
        );
        // The D-pad wins over a stick held another way.
        let mut repeat = NavRepeat::default();
        assert_eq!(repeat.step(Vec2::X, past, at(0)), Some(CompassOctant::East));
        // The navigator takes all eight octants, so a diagonal stays one.
        let mut repeat = NavRepeat::default();
        assert_eq!(
            repeat.step(Vec2::ZERO, Vec2::new(0.7, 0.7), at(0)),
            Some(CompassOctant::NorthEast)
        );
    }

    #[test]
    fn a_swallowed_hold_moves_nothing_until_let_go() {
        let mut repeat = NavRepeat::default();
        // Nothing held: swallowing keeps nothing for later.
        repeat.swallow();
        assert!(repeat.step(UP, Vec2::ZERO, at(0)).is_some());
        repeat.swallow();
        for ms in (10..2000).step_by(10) {
            assert_eq!(repeat.step(UP, Vec2::ZERO, at(ms)), None, "{ms} ms");
        }
        assert_eq!(repeat.step(Vec2::ZERO, Vec2::ZERO, at(2000)), None);
        assert!(repeat.step(UP, Vec2::ZERO, at(2010)).is_some());
    }

    /// AP.5 review: once the layer that swallowed a hold is gone, turning
    /// it is a new press and moves; the old direction still doesn't.
    #[test]
    fn a_turn_after_a_swallowed_hold_is_a_new_press() {
        let mut repeat = NavRepeat::default();
        assert!(repeat.step(-Vec2::X, Vec2::ZERO, at(0)).is_some());
        repeat.swallow();
        assert_eq!(repeat.step(-Vec2::X, Vec2::ZERO, at(1000)), None);
        // Up joins the held Left: north-west, a direction never swallowed.
        assert_eq!(
            repeat.step(Vec2::new(-1.0, 1.0), Vec2::ZERO, at(1010)),
            Some(CompassOctant::NorthWest)
        );
        // Swallowed again in the frame it turned (the layer still up): nothing
        // until the next turn or release.
        let mut repeat = NavRepeat::default();
        assert!(repeat.step(-Vec2::X, Vec2::ZERO, at(0)).is_some());
        repeat.swallow();
        assert!(repeat.step(UP, Vec2::ZERO, at(10)).is_some());
        repeat.swallow();
        for ms in (20..1000).step_by(10) {
            assert_eq!(repeat.step(UP, Vec2::ZERO, at(ms)), None, "{ms} ms");
        }
    }

    /// AP.5 review: the repeats keep their cadence at a frame rate that
    /// doesn't divide it (each one due on the last one's schedule, not on the
    /// late frame that made it: at 30 Hz that drifts to one every 167 ms), and
    /// a stall gives one move, not a burst.
    #[test]
    fn a_hold_keeps_its_cadence_at_30_hz_and_after_a_stall() {
        let frame = Duration::from_nanos(33_333_333);
        let mut repeat = NavRepeat::default();
        let mut moves = Vec::new();
        for n in 0..=90u32 {
            let now = frame * n;
            if repeat.step(UP, Vec2::ZERO, now).is_some() {
                moves.push(now);
            }
        }
        // 3 s: the press, then one at 400 ms and every 150 ms after,
        // 400 + 17 × 150 = 2950 being the last inside 3000.
        assert_eq!(moves.len(), 1 + 1 + 17, "{moves:?}");
        for (i, at) in moves.iter().enumerate().skip(1) {
            let due = REPEAT_DELAY + REPEAT_EVERY * (i as u32 - 1);
            assert!(
                *at >= due && *at < due + frame,
                "move {i} at {at:?}, due {due:?}"
            );
        }
        // A one-second stall mid-hold: one move when it ends, then on the
        // cadence again from there.
        let mut repeat = NavRepeat::default();
        assert!(repeat.step(UP, Vec2::ZERO, at(0)).is_some());
        assert!(repeat.step(UP, Vec2::ZERO, at(400)).is_some());
        assert!(repeat.step(UP, Vec2::ZERO, at(1550)).is_some());
        assert_eq!(repeat.step(UP, Vec2::ZERO, at(1560)), None);
        assert_eq!(repeat.step(UP, Vec2::ZERO, at(1699)), None);
        assert!(repeat.step(UP, Vec2::ZERO, at(1700)).is_some());
    }

    fn south() -> Frame {
        Frame {
            pressed: true,
            inputs: vec![TvInput::Activate],
        }
    }

    /// AH.26: a modal open over the level (Restart chapter) takes the
    /// frame as the screen would, the level's pads hearing nothing; an
    /// intro over it still takes the press as its skip.
    #[test]
    fn a_modal_over_the_level_hears_the_press_under_an_intro() {
        assert_eq!(Layer::top(false, true).over(true), Layer::Modal);
        assert_eq!(Layer::top(false, false).over(true), Layer::Modal);
        assert_eq!(Layer::top(true, true).over(true), Layer::Intro);
        assert_eq!(Layer::top(false, true).over(false), Layer::Level);
        assert_eq!(
            Layer::Modal.take(south()),
            Taken::Screen(vec![TvInput::Activate])
        );
        let stick = Frame {
            pressed: false,
            inputs: Vec::new(),
        };
        assert_eq!(Layer::Modal.take(stick), Taken::Nothing);
        assert_eq!(Layer::Modal.name(), "modal");
    }

    #[test]
    fn the_top_layer_takes_the_press_and_nothing_under_it_sees_it() {
        // South during an intro skips it and reaches no screen, over the
        // level too.
        assert_eq!(Layer::top(true, false), Layer::Intro);
        assert_eq!(Layer::top(true, true), Layer::Intro);
        assert_eq!(Layer::top(true, false).take(south()), Taken::Skip);
        assert_eq!(
            Layer::top(false, false).take(south()),
            Taken::Screen(vec![TvInput::Activate])
        );
        // The level reads the pads itself: the screen hears nothing.
        assert_eq!(Layer::top(false, true), Layer::Level);
        assert_eq!(Layer::Level.take(south()), Taken::Level);
        // A stick move is no button: it doesn't skip, and doesn't move under it.
        let stick = Frame {
            pressed: false,
            inputs: vec![TvInput::Move(CompassOctant::East)],
        };
        assert_eq!(Layer::Intro.take(stick.clone()), Taken::Nothing);
        assert_eq!(
            Layer::Screen.take(stick),
            Taken::Screen(vec![TvInput::Move(CompassOctant::East)])
        );
        // Any other key skips an intro and means nothing to a screen.
        let other = Frame {
            pressed: true,
            inputs: Vec::new(),
        };
        assert_eq!(Layer::Intro.take(other.clone()), Taken::Skip);
        assert_eq!(Layer::Screen.take(other), Taken::Nothing);
    }

    /// AB.10's skip rule, moved in: any key or pad button just pressed.
    #[test]
    fn any_key_or_controller_button_is_a_press() {
        let none: [Gamepad; 0] = [];
        let mut keys = ButtonInput::<KeyCode>::default();
        assert!(!read_devices(Some(&keys), none.iter(), false).0.pressed);
        keys.press(KeyCode::KeyQ);
        assert!(read_devices(Some(&keys), none.iter(), false).0.pressed);
        keys.clear();
        assert!(
            !read_devices(Some(&keys), none.iter(), false).0.pressed,
            "held, not new"
        );
        let mut pad = Gamepad::default();
        assert!(!read_devices(None, std::iter::once(&pad), false).0.pressed);
        pad.digital_mut().press(GamepadButton::Start);
        let (frame, _, _) = read_devices(None, std::iter::once(&pad), false);
        assert!(frame.pressed && frame.inputs.is_empty(), "{frame:?}");
    }

    /// AS.440: while flags are taken their key and the pad's capture button
    /// press nothing (an intro flagged isn't skipped), another key or
    /// button beside them still does; with flags off both are any press.
    #[test]
    fn a_flags_key_and_button_are_no_press_while_flags_are_taken() {
        use crate::flags::{FLAG_BUTTON, FLAG_KEY};
        let none: [Gamepad; 0] = [];
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(FLAG_KEY);
        assert!(!read_devices(Some(&keys), none.iter(), true).0.pressed);
        assert!(read_devices(Some(&keys), none.iter(), false).0.pressed);
        keys.press(KeyCode::KeyQ);
        assert!(read_devices(Some(&keys), none.iter(), true).0.pressed);
        let mut pad = Gamepad::default();
        pad.digital_mut().press(FLAG_BUTTON);
        assert!(!read_devices(None, std::iter::once(&pad), true).0.pressed);
        assert!(read_devices(None, std::iter::once(&pad), false).0.pressed);
        pad.digital_mut().press(GamepadButton::Start);
        assert!(read_devices(None, std::iter::once(&pad), true).0.pressed);
    }

    #[test]
    fn buttons_and_keys_map_by_position_and_enter_stays_the_widgets() {
        let mut pad = Gamepad::default();
        for button in [
            GamepadButton::South,
            GamepadButton::East,
            GamepadButton::Mode,
        ] {
            pad.digital_mut().press(button);
        }
        let (frame, _, _) = read_devices(None, std::iter::once(&pad), false);
        assert_eq!(
            frame.inputs,
            [TvInput::Activate, TvInput::Back, TvInput::Home]
        );

        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::NumpadEnter);
        keys.press(KeyCode::Escape);
        keys.press(KeyCode::Enter);
        keys.press(KeyCode::Space);
        let none: [Gamepad; 0] = [];
        let (frame, _, _) = read_devices(Some(&keys), none.iter(), false);
        assert_eq!(frame.inputs, [TvInput::Activate, TvInput::Back]);
    }

    #[test]
    fn the_dpad_and_arrows_hold_a_direction_and_the_widest_stick_wins() {
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::ArrowLeft);
        let mut pad = Gamepad::default();
        pad.digital_mut().press(GamepadButton::DPadLeft);
        pad.digital_mut().press(GamepadButton::DPadUp);
        let (_, dpad, _) = read_devices(Some(&keys), std::iter::once(&pad), false);
        assert_eq!(dpad, Vec2::new(-1.0, 1.0), "clamped");

        let mut calm = Gamepad::default();
        let mut pushed = Gamepad::default();
        use bevy::input::gamepad::{GamepadAxis, GamepadInput};
        calm.analog_mut()
            .set(GamepadInput::Axis(GamepadAxis::LeftStickX), 0.2);
        pushed
            .analog_mut()
            .set(GamepadInput::Axis(GamepadAxis::LeftStickY), -0.8);
        let (_, _, stick) = read_devices(None, [&calm, &pushed].into_iter(), false);
        assert_eq!(stick, Vec2::new(0.0, -0.8));
    }

    #[test]
    fn focus_goes_back_to_the_choice_it_had_else_the_default() {
        let mut world = World::new();
        let [first, second, other] = [(); 3].map(|_| world.spawn_empty().id());
        let choices = [(first, "first", true), (second, "second", false)];
        assert_eq!(
            reseed(Some(second), &choices, Some("first")),
            Some((second, "second")),
            "where it is"
        );
        // Off the choices (a click elsewhere, a respawned button): the one
        // it last had.
        for now in [Some(other), None] {
            assert_eq!(
                reseed(now, &choices, Some("second")),
                Some((second, "second"))
            );
        }
        assert_eq!(
            reseed(None, &choices, Some("gone")),
            Some((first, "first")),
            "the default"
        );
        assert_eq!(reseed(None, &choices, None), Some((first, "first")));
        assert_eq!(reseed(Some(other), &[], Some("first")), None);
    }

    #[test]
    fn posted_names_parse_and_unknown_ones_dont() {
        for (name, press) in [
            ("south", TestPress::South),
            ("east", TestPress::East),
            ("mode", TestPress::Mode),
            ("up", TestPress::Up),
            ("down", TestPress::Down),
            ("left", TestPress::Left),
            ("right", TestPress::Right),
        ] {
            assert_eq!(TestPress::parse(name), Some(press));
        }
        for name in ["jump", "South", "", "start"] {
            assert_eq!(TestPress::parse(name), None, "{name}");
        }
        let posted = PostedPresses::default();
        for _ in 0..POSTED_MAX + 3 {
            posted.push(TestPress::Up);
        }
        assert_eq!(posted.len(), POSTED_MAX);
    }
}
