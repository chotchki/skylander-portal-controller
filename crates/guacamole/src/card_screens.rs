//! The card game's three screens a kid needs on the TV (openspec AS.555 to
//! AS.557, the design doc's The card game's screen): Bevy pieces of ours in
//! the disc's images over the VM's state, where the original draws menus
//! and interface sprites the TV doesn't run yet (AT.16). Each is on the
//! stand-in ledger (`card-hand-select`, `card-score`, `card-quit`).
//!
//! - **The hand select**, while the hand select's page is up and ready
//!   ([`card_game::hand_offer`]): the hand in the stones' own pictures
//!   (`Card_Sprite_NNN`), Begin and Custom on the record's buttons. Begin
//!   plays the hand shown, the recommended one unless it was changed;
//!   Custom (offered when the save holds five stones or more) moves the focus
//!   onto the hand, where left and right pick a slot and up and down change
//!   its stone through the collection, never to a stone the hand holds;
//!   accept or back go back to Begin. Back on Begin backs out of the page as
//!   its own back button does. A kid who presses nothing gets the
//!   recommended hand played after [`IDLE_PLAY`].
//! - **The score header**, while a board is up: both scores as the board's
//!   script holds them ([`card_game::score`]) on the board record's
//!   `ScoreBox` pieces, the player's left, at the top of the picture.
//! - **The quit**, the board player's Start while a board is up (the walking
//!   pad's, AS.930: another pad's Start pauses the level as anywhere, its
//!   overlay up and no quit asked): the level waits under Start as
//!   it does anywhere, and in place of its overlay a confirm asks whether to
//!   quit the game, the focus on No; Yes runs the board's own `Quit - Yes`
//!   ([`card_game::quit`]), which tells the pirate and takes the board
//!   down, and the hero comes back through the TV's swap (AS.553); No goes
//!   back to the board, and so does the board player's B (AS.934: another
//!   pad's B leaves the question up). Either answer lets the level go on.
//!
//! None of it shows on a run that plays no game: the hand select's page and
//! the board come up only where a yes at a pirate plays the game, which only
//! a build with `played-card-games` does (off by default, with `test-hooks`).

use std::sync::OnceLock;
use std::time::Duration;

use bevy::image::CompressedImageFormats;
use bevy::math::CompassOctant;
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use guacamole::card_game::{self, HandChoice, HandOffer};
use guacamole::scripts::{ScriptClone, ScriptRuntime, ScriptWorld, WorldHost};
use serde::Serialize;
use tracing::{info, warn};

use crate::completion::{Art, FONT_ARCHIVE, bitmap_text, load_art_of, upright_image};
use crate::hero_scripts::ScriptSource;
use crate::input::TvInput;
use crate::pad::LevelPads;
use crate::theme::{Role, Step, TvTheme};
use crate::tv_state::{Pen, Redrawn, TvAssets};

/// Over the level and Start's overlay (900), with the dialogue's question
/// (955), under the corner join code (960).
const CARD_Z: i32 = 955;
/// The score header's, under every overlay.
const SCORE_Z: i32 = 880;

/// How long the hand select waits on a kid who presses nothing before the
/// hand shown is played (ours: the original waits).
pub(crate) const IDLE_PLAY: Duration = Duration::from_secs(30);

/// The original's screen units to the TV's design pixels (the completion
/// screen's).
const UNIT: f32 = 2.0;
const LABEL_SIZE: f32 = 40.0;
const SCORE_SIZE: f32 = 64.0;
const BOX_FILL: Color = Color::srgba(0.03, 0.05, 0.16, 0.86);
const LABEL_COLOR: Color = Color::WHITE;
const FOCUS_RING: Color = Color::srgb(1.0, 0.82, 0.25);
const PLAYER_TINT: Color = Color::srgb(0.35, 0.6, 1.0);
const OPPONENT_TINT: Color = Color::srgb(1.0, 0.45, 0.35);

/// The hand select's record and pieces, by template name.
const BEGIN: &str = "UI CardGame HandSelect Button Begin";
const CUSTOM: &str = "UI CardGame HandSelect Button Custom";
/// The board record's score box pieces.
const SCORE_CAP: &str = "ScoreBox_Cap";

/// The end-of-game strip's words (openspec AS.875), ours: the report the
/// original draws there isn't drawn, and its choice is the kid's to make.
pub(crate) const PLAY_AGAIN: &str = "Play again";
pub(crate) const LEAVE: &str = "Leave";

/// What a strip at the bottom of the board asks of the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Strip {
    /// A lost game (openspec AS.875): A plays again, B leaves (the report's
    /// first action and cancel).
    Lost,
    /// A won game (AS.875): A goes on.
    Won,
    /// A tutorial stop (openspec AS.879): the board's manager waits on the
    /// player's accept under a line the TV doesn't draw (AS.877); A goes on.
    Tutorial,
}

/// The strip the board asks for, by its behaviour (openspec AS.875,
/// AS.879): over a finished game, or at a stop of the tutorial's that waits
/// on the accept ([`card_game::tutorial_waits_on_accept`]). None mid-game.
pub(crate) fn game_over(board: Option<&str>) -> Option<Strip> {
    match board {
        Some("lost") => Some(Strip::Lost),
        Some("won") => Some(Strip::Won),
        Some(b) if card_game::tutorial_waits_on_accept(b) => Some(Strip::Tutorial),
        _ => None,
    }
}
const SCORE_TILE: &str = "ScoreBox_Tile";
/// How far a score box's tile reaches under each end cap, in design px
/// (openspec AS.1321): over one of the TV's pixels at any of its scales.
pub(crate) const SCORE_SEAM: f32 = 2.0;
/// A tutorial stop's line box (openspec AS.877), in design px: a column at
/// the left, under the score header's height, its width short of where the
/// board and the hand start (a fifth of the 1920), so it never covers the
/// stones a stop talks about (as-cards-first `look/f1-b-tutorial.jpg`).
const TUTORIAL_LEFT: f32 = 32.0;
const TUTORIAL_TOP: f32 = 220.0;
const TUTORIAL_WIDTH: f32 = 340.0;
// Short of the board's left edge, a fifth of the screen's 1920.
const _: () = assert!(TUTORIAL_LEFT + TUTORIAL_WIDTH < 1920.0 / 5.0);

/// A stone's tile in the hand select's record (openspec AS.1322): the stone
/// a picture sits on, twice the picture's size in the record's templates.
const STONE_TILE: &str = "CardArt_Back";

/// A stone's picture in the hand select's record, by its index.
fn stone_sprite(stone: u16) -> String {
    format!("Card_Sprite_{stone:03}")
}

/// Every name the hand select draws, its 82 stones' pictures and its two
/// buttons, for the art's load.
fn hand_art_names() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut names: Vec<&'static str> = card_game::stones()
            .iter()
            .filter(|s| s.contains("cardgame_deck_"))
            .filter_map(|s| s.rsplit('_').next()?.split('.').next()?.parse::<u16>().ok())
            .map(|n| &*Box::leak(stone_sprite(n).into_boxed_str()))
            .collect();
        names.sort_unstable();
        names.dedup();
        names.extend([BEGIN, CUSTOM, STONE_TILE]);
        names.extend(LOOK_ART);
        names
    })
}

/// What a press on the hand select acts on: Play, Custom, or a slot of the
/// hand while it's being changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) enum HandFocus {
    Begin,
    Custom,
    /// A slot of the hand being changed.
    Slot(usize),
}

/// What a press on the hand select asks of the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HandOutcome {
    Play(HandChoice),
    BackOut,
}

/// The hand select as a kid moves through it: the offer it opened on, the
/// hand Play would deal now and where the next press lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HandEdit {
    pub(crate) offer: HandOffer,
    pub(crate) hand: Vec<u16>,
    pub(crate) focus: HandFocus,
}

impl HandEdit {
    pub(crate) fn new(offer: HandOffer) -> Self {
        Self {
            hand: offer.recommended.clone(),
            offer,
            focus: HandFocus::Begin,
        }
    }

    /// The collection's distinct stones, in its order.
    fn stones(&self) -> Vec<u16> {
        let mut out: Vec<u16> = Vec::new();
        for s in &self.offer.collection {
            if !out.contains(s) {
                out.push(*s);
            }
        }
        out
    }

    /// Whether a hand of the player's own can be built: five stones collected.
    pub(crate) fn can_custom(&self) -> bool {
        self.stones().len() >= card_game::HAND_SIZE
    }

    /// The choice Begin plays: the recommended hand, unless it was changed.
    pub(crate) fn choice(&self) -> HandChoice {
        if self.hand == self.offer.recommended {
            HandChoice::Recommended
        } else {
            HandChoice::Custom(self.hand.clone())
        }
    }

    /// The slot's stone moved through the collection, `up` forward, to the
    /// next stone the hand doesn't hold.
    fn cycle(&mut self, slot: usize, up: bool) {
        let stones = self.stones();
        let Some(&now) = self.hand.get(slot) else {
            return;
        };
        let n = stones.len();
        let at = stones.iter().position(|s| *s == now).unwrap_or(0);
        for k in 1..n {
            let i = if up { (at + k) % n } else { (at + n - k) % n };
            if !self.hand.contains(&stones[i]) {
                self.hand[slot] = stones[i];
                return;
            }
        }
    }

    /// One press: what it asks of the page, if anything.
    pub(crate) fn input(&mut self, input: TvInput) -> Option<HandOutcome> {
        use CompassOctant::{East, North, South, West};
        match (self.focus, input) {
            (HandFocus::Begin, TvInput::Activate) => return Some(HandOutcome::Play(self.choice())),
            (HandFocus::Begin, TvInput::Back) => return Some(HandOutcome::BackOut),
            (HandFocus::Begin, TvInput::Move(West | East)) if self.can_custom() => {
                self.focus = HandFocus::Custom;
            }
            (HandFocus::Custom, TvInput::Move(West | East) | TvInput::Back) => {
                self.focus = HandFocus::Begin;
            }
            (HandFocus::Custom, TvInput::Activate) => {
                if !card_game::hand_takes(&self.hand, &self.stones()) {
                    self.hand = self.stones()[..card_game::HAND_SIZE].to_vec();
                }
                self.focus = HandFocus::Slot(0);
            }
            (HandFocus::Slot(k), TvInput::Move(West)) => {
                self.focus = HandFocus::Slot(k.saturating_sub(1))
            }
            (HandFocus::Slot(k), TvInput::Move(East)) => {
                self.focus = HandFocus::Slot((k + 1).min(card_game::HAND_SIZE - 1));
            }
            (HandFocus::Slot(k), TvInput::Move(North)) => self.cycle(k, true),
            (HandFocus::Slot(k), TvInput::Move(South)) => self.cycle(k, false),
            (HandFocus::Slot(_), TvInput::Activate | TvInput::Back) => {
                self.focus = HandFocus::Begin
            }
            _ => {}
        }
        None
    }
}

/// The quit confirm's focus: Yes or No.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub(crate) enum QuitFocus {
    Yes,
    #[default]
    No,
}

/// What the scripts' step reads of the game for the screens.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub(crate) struct CardRead {
    pub(crate) offer: Option<HandOffer>,
    /// The board's pick state, for `/api/_test/tv`'s drivers.
    pub(crate) pick: Option<card_game::BoardRead>,
    pub(crate) score: Option<(i32, i32)>,
    pub(crate) board: bool,
    /// A pirate's loot reports up (openspec AS.673), their words read.
    pub(crate) loot: Option<LootShown>,
    /// A tutorial stop's line, the disc's words read (openspec AS.877).
    pub(crate) tutorial: Option<String>,
    /// The name of the stone landing on the board while its box is up, the
    /// disc's words read (openspec AS.911).
    pub(crate) stone_name: Option<String>,
    /// The hand select's stones' names, read once an offer (openspec AS.911).
    pub(crate) names: Vec<(u16, String)>,
    /// The hand select's stones' pips and badges, read once an offer
    /// (openspec AS.1370).
    pub(crate) looks: Vec<(u16, card_game::StoneLook)>,
    /// The board's own end report up, its words read (openspec AS.1323).
    pub(crate) report: Option<ReportShown>,
}

/// The board's end report as the TV draws it (openspec AS.1323): won or
/// lost, its stage, and its words read at run time (the won or lost line,
/// the opponent's name, the score line); none for a string that didn't
/// read.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ReportShown {
    pub won: bool,
    pub stage: i32,
    pub line: Option<String>,
    pub name: Option<String>,
    pub score: Option<String>,
}

impl ReportShown {
    pub(crate) fn of(r: &card_game::CardReport, vm: &guac_script::Vm, world: &ScriptWorld) -> Self {
        let text = |n: &str| card_game::named_text(vm, world, n);
        let line = text(if r.won {
            card_game::CARD_REPORT_WON
        } else {
            card_game::CARD_REPORT_LOST
        });
        let score = text(card_game::CARD_REPORT_SCORE).map(|label| {
            let colon = text(card_game::CARD_REPORT_COLON).unwrap_or_else(|| ":".into());
            card_game::score_line(label.trim(), colon.trim(), (r.player, r.enemy))
        });
        Self {
            won: r.won,
            stage: r.stage,
            line,
            name: r.name.and_then(|v| world.text_of(v)),
            score,
        }
    }

    /// The bar's two lines are up.
    pub(crate) fn lines_up(&self) -> bool {
        self.stage >= card_game::CardReport::LINES_AT
    }
    /// The box under the bar is up.
    pub(crate) fn box_up(&self) -> bool {
        self.stage >= card_game::CardReport::BOX_AT
    }
    /// The score line is in the box.
    pub(crate) fn score_up(&self) -> bool {
        self.stage >= card_game::CardReport::SCORE_AT
    }
}

impl CardRead {
    /// A stone's name as read for the hand select.
    pub(crate) fn name_of(&self, stone: u16) -> Option<&str> {
        self.names
            .iter()
            .find(|(s, _)| *s == stone)
            .map(|(_, n)| n.as_str())
    }

    /// A stone's pips and badge as read for the hand select.
    pub(crate) fn look_of(&self, stone: u16) -> Option<card_game::StoneLook> {
        self.looks
            .iter()
            .find(|(s, _)| *s == stone)
            .map(|(_, l)| *l)
    }
}

/// Each stone an offer can deal, its look read ([`card_game::stone_look`]).
fn offer_looks(
    offer: Option<&HandOffer>,
    look: impl Fn(u16) -> Option<card_game::StoneLook>,
) -> Vec<(u16, card_game::StoneLook)> {
    let mut out: Vec<(u16, card_game::StoneLook)> = Vec::new();
    for s in offer
        .into_iter()
        .flat_map(|o| o.recommended.iter().chain(&o.collection))
    {
        if !out.iter().any(|(k, _)| k == s)
            && let Some(l) = look(*s)
        {
            out.push((*s, l));
        }
    }
    out
}

/// Each stone an offer can deal, its name read ([`card_game::stone_name`]).
fn offer_names(
    offer: Option<&HandOffer>,
    name: impl Fn(u16) -> Option<String>,
) -> Vec<(u16, String)> {
    let mut out: Vec<(u16, String)> = Vec::new();
    for s in offer
        .into_iter()
        .flat_map(|o| o.recommended.iter().chain(&o.collection))
    {
        if !out.iter().any(|(k, _)| k == s)
            && let Some(n) = name(*s)
        {
            out.push((*s, n));
        }
    }
    out
}

/// A pirate's loot as the TV draws it (openspec AS.673): the reward card's
/// title, the stone given and its name, the coins' title, each the
/// interface's own words read at run time; none for a string that didn't
/// read.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LootShown {
    pub card_title: Option<String>,
    pub stone: Option<u16>,
    pub stone_name: Option<String>,
    /// The stone's pips and badge (openspec AS.1370).
    pub stone_look: Option<card_game::StoneLook>,
    pub coins_title: Option<String>,
    /// The coins' report's counts (openspec AS.1324).
    pub coins: Option<card_game::CoinCounts>,
    pub waiting: bool,
}

impl LootShown {
    pub(crate) fn of(up: &card_game::LootUp, world: &ScriptWorld) -> Self {
        let text = |v: Option<guac_script::Value>| v.and_then(|v| world.text_of(v));
        Self {
            card_title: text(up.card_title),
            stone: up.stone,
            stone_name: text(up.stone_name),
            stone_look: None,
            coins_title: text(up.coins_title),
            coins: up.coin_counts,
            waiting: up.waiting,
        }
    }
}

/// What the screens ask of the next step.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub(crate) struct CardAsk {
    pub(crate) hand: Option<HandOutcome>,
    pub(crate) quit: bool,
}

/// What the screens show between the scripts' steps: the hand select's edit,
/// the quit confirm's focus and the answers given, kept apart from what the
/// step reads ([`CardRead`]) so a press never waits on a step.
#[derive(Resource, Debug, Default)]
pub(crate) struct CardScreens {
    pub(crate) hand: Option<HandEdit>,
    /// When the hand select opened or last took a press (the real clock).
    hand_since: Duration,
    pub(crate) quit: Option<QuitFocus>,
    /// What's been answered this session, for `/api/_test/tv`.
    pub(crate) answered: Vec<String>,
}

/// The hand select or the quit confirm is up: the router hands them the
/// pads (`crate::input::Modals`).
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CardScreensOpen(pub(crate) bool);

/// The quit confirm is up: Start's overlay steps aside for it.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CardQuitOpen(pub(crate) bool);

pub(crate) struct CardScreensPlugin;

impl Plugin for CardScreensPlugin {
    fn build(&self, app: &mut App) {
        guacamole::frame::ensure(app);
        app.init_resource::<CardRead>()
            .init_resource::<CardAsk>()
            .init_resource::<CardScreens>()
            .init_resource::<CardScreensOpen>()
            .init_resource::<CardQuitOpen>()
            .add_message::<TvInput>()
            .add_systems(
                FixedUpdate,
                answer_and_read
                    .in_set(guacamole::frame::Frame::Scripts)
                    .after(crate::hero_scripts::step_scripts)
                    .run_if(resource_exists::<ScriptRuntime>)
                    .run_if(resource_exists::<ScriptWorld>),
            )
            .init_resource::<ReportClock>()
            .add_systems(Update, (open, presses, show, slide_report).chain());
    }
}

/// After the scripts' step: what the screens asked run on the game, then the
/// game read for them.
fn answer_and_read(
    mut commands: Commands,
    mut runtime: ResMut<ScriptRuntime>,
    mut world: ResMut<ScriptWorld>,
    mut ask: ResMut<CardAsk>,
    mut read: ResMut<CardRead>,
) {
    // A run that plays no game (every build without the feature) reads nothing: the
    // board's read walks every placement, three times a step.
    if !world.card_streams.plays_games() {
        return;
    }
    let hand = ask.hand.take();
    let quit = std::mem::take(&mut ask.quit);
    if hand.is_some() || quit {
        let ScriptRuntime { vm, generator, .. } = &mut *runtime;
        let mut spawn = |template: guac_script::Value| -> guac_script::Handle {
            commands.spawn(ScriptClone(template)).id().to_bits()
        };
        let mut engine = guacamole::script_engine::NoEngine;
        let mut host = WorldHost {
            world: &mut world,
            engine: &mut engine,
            generator,
            spawn: &mut spawn,
        };
        let done = match (&hand, quit) {
            (Some(HandOutcome::Play(choice)), _) => card_game::play_hand(vm, &mut host, choice),
            (Some(HandOutcome::BackOut), _) => card_game::back_out_of_hand_select(vm, &mut host),
            (None, _) => card_game::quit(vm, &mut host),
        };
        match done {
            Ok(true) => info!(?hand, quit, "the card game's screen answered"),
            Ok(false) => warn!(?hand, quit, "the card game's screen answered nothing up"),
            Err(h) => warn!(%h, "the card game's screen's answer stopped"),
        }
    }
    // The board read again after the whole step (openspec AS.876): one its
    // own ticks took down reads gone before the camera draws this frame.
    card_game::note_board(&runtime.vm, &mut world);
    let vm = &runtime.vm;
    let offer = card_game::hand_offer(vm);
    // The names a scan of the program's objects each: read once an offer.
    let (names, looks) = if offer == read.offer {
        (read.names.clone(), read.looks.clone())
    } else {
        (
            offer_names(offer.as_ref(), |s| card_game::stone_name(vm, &world, s)),
            offer_looks(offer.as_ref(), |s| card_game::stone_look(vm, s)),
        )
    };
    let now = CardRead {
        offer,
        pick: card_game::board_read(vm, &world),
        score: card_game::score(vm, &world),
        board: card_game::manager(vm, &world).is_some(),
        loot: card_game::loot_up(vm, &world).map(|l| {
            let mut shown = LootShown::of(&l, &world);
            shown.stone_look = l.stone.and_then(|s| card_game::stone_look(vm, s));
            shown
        }),
        tutorial: card_game::tutorial_line(vm, &world),
        stone_name: card_game::placed_stone_name(vm, &world),
        names,
        looks,
        report: card_game::card_report(vm, &world).map(|r| ReportShown::of(&r, vm, &world)),
    };
    if *read != now {
        *read = now;
    }
}

/// The hand select opens with the page and the quit confirm with Start over
/// a board; each closes as its page or board goes, or once answered. A kid
/// who presses nothing on the hand select gets its hand played.
#[allow(clippy::too_many_arguments)]
fn open(
    read: Res<CardRead>,
    mut screens: ResMut<CardScreens>,
    mut ask: ResMut<CardAsk>,
    pads: Res<LevelPads>,
    mut open: ResMut<CardScreensOpen>,
    mut quit_open: ResMut<CardQuitOpen>,
    time: Res<Time<Real>>,
) {
    match (&read.offer, &screens.hand) {
        (Some(o), None) if ask.hand.is_none() => {
            info!(?o, "the card game's hand select opens");
            screens.hand = Some(HandEdit::new(o.clone()));
            screens.hand_since = time.elapsed();
        }
        (None, Some(_)) => screens.hand = None,
        _ => {}
    }
    if let Some(edit) = &screens.hand
        && idle_due(screens.hand_since, time.elapsed())
        && ask.hand.is_none()
    {
        let choice = edit.choice();
        info!(
            ?choice,
            "nothing pressed on the hand select: its hand played"
        );
        screens.answered.push("hand: played unpressed".into());
        ask.hand = Some(HandOutcome::Play(choice));
        screens.hand = None;
    }
    let started = pads
        .seat()
        .is_some_and(|s| asks_quit(s.pause(), s.walking()));
    let was = screens.quit;
    screens.quit = quit_shown(was, read.board, started);
    if was.is_none() && screens.quit.is_some() {
        info!("Start over a card game's board: its quit asked");
    }
    // Answered (or the board gone): the level goes on.
    let up = screens.hand.is_some() || screens.quit.is_some();
    if open.0 != up {
        open.0 = up;
    }
    let q = screens.quit.is_some();
    if quit_open.0 != q {
        quit_open.0 = q;
    }
}

/// Whether a hand select open since `since` (the real clock) has waited
/// [`IDLE_PLAY`] on a kid who pressed nothing by `now`.
pub(crate) fn idle_due(since: Duration, now: Duration) -> bool {
    now.saturating_sub(since) >= IDLE_PLAY
}

/// Whether the level's pause is the board player's own Start (openspec
/// AS.930): the board takes the walking pad's presses alone, so its quit is
/// his too. A second kid's Start over the board pauses the level as it does
/// anywhere and asks no quit of the first kid's game.
pub(crate) fn asks_quit<Id: PartialEq>(
    pause: Option<crate::pad::Pause<Id>>,
    walking: Option<Id>,
) -> bool {
    matches!((pause, walking), (Some(crate::pad::Pause::Start { by }), Some(w)) if by == w)
}

/// Whether a Back this frame is the board player's (openspec AS.934): the
/// quit confirm is the walking pad's (AS.930), so another pad's B leaves it
/// up. `east_down` are the pads whose East went down this frame; a Back no
/// pad's East made (Esc, a posted press) is the board player's.
pub(crate) fn back_is_walkers<Id: PartialEq>(walking: Option<Id>, east_down: &[Id]) -> bool {
    east_down.is_empty() || walking.is_some_and(|w| east_down.contains(&w))
}

/// The quit confirm as it stands next: up (focus on No) once Start waits
/// the level over a board, kept as it was while both hold, gone when
/// either ends.
pub(crate) fn quit_shown(was: Option<QuitFocus>, board: bool, started: bool) -> Option<QuitFocus> {
    match (board && started, was) {
        (false, _) => None,
        (true, None) => Some(QuitFocus::default()),
        (true, kept) => kept,
    }
}

/// The router's presses, to the screen up.
fn presses(
    mut inputs: MessageReader<TvInput>,
    open: Res<CardScreensOpen>,
    mut screens: ResMut<CardScreens>,
    mut ask: ResMut<CardAsk>,
    mut pads: ResMut<LevelPads>,
    time: Res<Time<Real>>,
    gamepads: Query<(Entity, &Gamepad)>,
) {
    let read: Vec<TvInput> = inputs.read().copied().collect();
    if !open.0 {
        return;
    }
    let east_down: Vec<Entity> = gamepads
        .iter()
        .filter(|(_, g)| g.just_pressed(GamepadButton::East))
        .map(|(e, _)| e)
        .collect();
    let walkers_back = back_is_walkers(pads.seat().and_then(|s| s.walking()), &east_down);
    for input in read {
        if let Some(focus) = screens.quit {
            let answer = match input {
                TvInput::Move(CompassOctant::West | CompassOctant::East) => {
                    screens.quit = Some(match focus {
                        QuitFocus::Yes => QuitFocus::No,
                        QuitFocus::No => QuitFocus::Yes,
                    });
                    None
                }
                TvInput::Activate => Some(focus == QuitFocus::Yes),
                TvInput::Back if walkers_back => Some(false),
                _ => None,
            };
            if let Some(yes) = answer {
                info!(yes, "the card game's quit answered");
                screens
                    .answered
                    .push(format!("quit: {}", if yes { "yes" } else { "no" }));
                ask.quit = yes;
                screens.quit = None;
                if let Some(seat) = pads.seat_mut() {
                    seat.resume();
                }
            }
            continue;
        }
        if let Some(edit) = screens.hand.as_mut() {
            let outcome = edit.input(input);
            screens.hand_since = time.elapsed();
            if let Some(o) = outcome {
                info!(?o, "the card game's hand select answered");
                screens.answered.push(format!("hand: {o:?}"));
                ask.hand = Some(o);
                screens.hand = None;
            }
        }
    }
}

/// What the screens draw with, read once a session off the run's extract.
#[derive(Clone)]
struct CardArt {
    hand: Option<Art>,
    score: Option<Art>,
    prompt: Option<Art>,
    /// The reports' bar, god-ray and coin (the global record's).
    report: Option<Art>,
}

/// The reports' pieces in the global record (openspec AS.1323, AS.1324).
const REPORT_BAR: &str = "UI TR Bar";
const REPORT_COIN: &str = "HUD2_Coin";

fn load_card_art(
    source: Option<&ScriptSource>,
    images: &mut Assets<Image>,
    device: Option<&RenderDevice>,
) -> CardArt {
    let formats = device.map_or(CompressedImageFormats::BC, |d| {
        CompressedImageFormats::from_features(d.features())
    });
    let Some((dir, ir)) = source.and_then(ScriptSource::extract) else {
        return CardArt {
            hand: None,
            score: None,
            prompt: None,
            report: None,
        };
    };
    let mut load = |archive: &str, names: &[&'static str]| match load_art_of(
        dir, *ir, archive, names, images, formats,
    ) {
        Ok(a) => Some(a),
        Err(why) => {
            warn!(archive, reason = %why, "a card game screen's art didn't load: the TV's own style");
            None
        }
    };
    CardArt {
        hand: load(card_game::HAND_SELECT, hand_art_names()),
        score: load(card_game::BOARD, &[SCORE_CAP, SCORE_TILE]),
        prompt: load(
            FONT_ARCHIVE,
            &[
                crate::yes_no::YES_ON,
                crate::yes_no::NO_ON,
                crate::yes_no::YES_OFF,
                crate::yes_no::NO_OFF,
            ],
        ),
        // The god-ray (`REPORT_RAYS`) is an effect's container, no image:
        // not drawn (openspec AS.1323's note).
        report: load(FONT_ARCHIVE, &[REPORT_BAR, REPORT_COIN]),
    }
}

/// What's drawn now, to redraw on a change.
#[derive(Debug, Clone, PartialEq)]
enum Drawn {
    /// The hand, the focus, Custom offered, and the focused slot's stone's
    /// name (openspec AS.911).
    Hand(
        Vec<u16>,
        HandFocus,
        bool,
        Option<String>,
        Vec<Option<card_game::StoneLook>>,
    ),
    Quit(QuitFocus),
    Loot(LootShown, crate::pad::Labels),
    /// The strip at the bottom: a game's end (lost: A again, B leave; won:
    /// A on) or a tutorial stop (A on); the tutorial's line while its box is
    /// up; the landing stone's name while its box is up (openspec AS.911).
    /// Any of them.
    Over(
        Option<Strip>,
        Option<String>,
        Option<String>,
        crate::pad::Labels,
        Option<ReportShown>,
    ),
}

/// A drawn card screen's root, for the shots.
#[derive(Component, Debug, Clone, PartialEq)]
pub(crate) struct CardScreenRoot(pub(crate) &'static str);

/// Spawns and despawns the screens as their state moves.
#[allow(clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    screens: Res<CardScreens>,
    read: Res<CardRead>,
    (assets, theme): (Option<Res<TvAssets>>, Option<Res<TvTheme>>),
    (source, mut images, device): (
        Option<Res<ScriptSource>>,
        ResMut<Assets<Image>>,
        Option<Res<RenderDevice>>,
    ),
    mut redrawn: MessageWriter<Redrawn>,
    (pads, gamepads): (
        Option<Res<LevelPads>>,
        Query<(&Gamepad, Option<&crate::pad::FacesPrinted>)>,
    ),
    mut shown: Local<Option<(Drawn, Entity)>>,
    mut score_shown: Local<Option<((i32, i32), Entity)>>,
    mut art: Local<Option<CardArt>>,
) {
    let labels = pads.as_deref().map_or(crate::pad::Labels::Position, |p| {
        crate::button_prompt::walking_labels(p, &gamepads)
    });
    let want = match (&screens.quit, &screens.hand, &read.loot) {
        (Some(q), _, _) => Some(Drawn::Quit(*q)),
        (None, Some(e), _) => Some(Drawn::Hand(
            e.hand.clone(),
            e.focus,
            e.can_custom(),
            focused_name(e, &read),
            e.hand.iter().map(|s| read.look_of(*s)).collect(),
        )),
        (None, None, Some(l)) => Some(Drawn::Loot(l.clone(), labels)),
        (None, None, None) => read.pick.as_ref().and_then(|p| {
            let strip = game_over(p.behaviour.as_deref());
            let line = read.tutorial.clone();
            let name = read.stone_name.clone();
            let report = read.report.clone();
            (strip.is_some() || line.is_some() || name.is_some() || report.is_some())
                .then_some(Drawn::Over(strip, line, name, labels, report))
        }),
    };
    let score_want = read.score.filter(|_| read.board);
    let modal_same = shown.as_ref().map(|(d, _)| d) == want.as_ref();
    let score_same = score_shown.map(|(s, _)| s) == score_want;
    if modal_same && score_same {
        return;
    }
    let (Some(assets), Some(theme)) = (assets, theme) else {
        return;
    };
    let pen = Pen::new(&assets, &theme);
    let art =
        art.get_or_insert_with(|| load_card_art(source.as_deref(), &mut images, device.as_deref()));
    if !modal_same {
        if let Some((_, e)) = shown.take()
            && let Ok(mut root) = commands.get_entity(e)
        {
            root.despawn();
        }
        if let Some(w) = want {
            let e = match &w {
                Drawn::Hand(hand, focus, custom, name, looks) => spawn_hand(
                    &mut commands,
                    &pen,
                    art,
                    (hand, looks),
                    *focus,
                    (*custom, name.as_deref()),
                ),
                Drawn::Quit(focus) => spawn_quit(&mut commands, &pen, art, *focus),
                Drawn::Loot(loot, labels) => spawn_loot(&mut commands, &pen, art, loot, *labels),
                Drawn::Over(strip, line, name, labels, report) => spawn_over(
                    &mut commands,
                    &pen,
                    art,
                    *strip,
                    (line.as_deref(), name.as_deref()),
                    *labels,
                    report.as_ref(),
                ),
            };
            *shown = Some((w, e));
        }
        redrawn.write(Redrawn::Alert);
    }
    if !score_same {
        if let Some((_, e)) = score_shown.take()
            && let Ok(mut root) = commands.get_entity(e)
        {
            root.despawn();
        }
        if let Some(s) = score_want {
            *score_shown = Some((s, spawn_score(&mut commands, &pen, art, s)));
        }
        redrawn.write(Redrawn::Text);
    }
}

/// The name the hand select shows (openspec AS.911): the focused slot's
/// stone's while the hand is being changed, as the original's hand select
/// names the stone a slot is set to (`CardGame Menu - Create Card Name
/// Sprite`); none on Play or Custom.
pub(crate) fn focused_name(edit: &HandEdit, read: &CardRead) -> Option<String> {
    let HandFocus::Slot(k) = edit.focus else {
        return None;
    };
    read.name_of(*edit.hand.get(k)?).map(str::to_owned)
}

/// Where the landing stone's name box sits, design px from the top: under
/// the score header, clear of the board (ours; the original's title bar
/// hangs off its gameplay container, its place unread).
const NAME_TOP: f32 = 150.0;

fn full_screen(name: &'static str, z: i32) -> impl Bundle {
    (
        CardScreenRoot(name),
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(0),
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        GlobalZIndex(z),
    )
}

/// A line of text in the disc's font where it loaded, else the TV's.
fn label(parent: &mut ChildSpawnerCommands, pen: &Pen, art: Option<&Art>, text: &str, size: f32) {
    match art {
        Some(a) => bitmap_text(parent, a, text, size, LABEL_COLOR),
        None => {
            parent.spawn(pen.text(text, Step::Md, Role::Accent));
        }
    }
}

/// A hand select button's title, design px: the hand select's item layout
/// sets its text to `UI Constants`' large point size, 32, and a point is a
/// unit of the screen the buttons' templates are sized in (openspec AS.2059:
/// 64 design px on a 100-high second button, where 40 left it short).
const HAND_LABEL_SIZE: f32 = 32.0 * UNIT;
/// How far a button's title's drop shadow sits from it, design px: the item
/// layout's `UI - Create Drop Shadow Sprite` offset is a unit each way (16
/// sixteenths); which way is ours, down and right.
const LABEL_SHADOW: f32 = UNIT;
const LABEL_SHADOW_COLOR: Color = Color::srgba(0.0, 0.0, 0.0, 0.85);

/// [`label`] with a dark copy under it, down and right (openspec AS.2051):
/// a button's title as the menu's item layout draws it, white over black, so
/// it reads on the hand select's white second bar as on the green first one.
/// The TV's own type (no art) is drawn plain.
fn shadowed_label(
    parent: &mut ChildSpawnerCommands,
    pen: &Pen,
    art: Option<&Art>,
    text: &str,
    size: f32,
) {
    let Some(a) = art else {
        return label(parent, pen, art, text, size);
    };
    parent.spawn(Node::default()).with_children(|w| {
        w.spawn((
            LabelShadow,
            Node {
                position_type: PositionType::Absolute,
                left: px(LABEL_SHADOW),
                top: px(LABEL_SHADOW),
                ..default()
            },
        ))
        .with_children(|s| bitmap_text(s, a, text, size, LABEL_SHADOW_COLOR));
        bitmap_text(w, a, text, size, LABEL_COLOR);
    });
}

/// A button label's drop shadow, for the layout tests.
#[derive(Component)]
pub(crate) struct LabelShadow;

/// The hand select's row of buttons, for the layout tests.
#[derive(Component)]
pub(crate) struct HandButtons;

/// A line named `root` for the shots: in the disc's bitmap font at `size`
/// where `art` holds it, else the TV's type at `step` and `role`. The name
/// goes on a `Node` the line sits in (openspec AS.1410): a bitmap line under
/// a parent that isn't a UI node is neither a UI root nor any node's child,
/// so Bevy never lays it out and it draws nothing.
#[allow(clippy::too_many_arguments)]
fn named_line(
    parent: &mut ChildSpawnerCommands,
    pen: &Pen,
    art: Option<&Art>,
    root: &'static str,
    text: &str,
    (size, color): (f32, Color),
    (step, role): (Step, Role),
) {
    match art {
        Some(a) => {
            parent
                .spawn((CardScreenRoot(root), Node::default()))
                .with_children(|t| bitmap_text(t, a, text, size, color));
        }
        None => {
            parent.spawn((CardScreenRoot(root), pen.text(text, step, role)));
        }
    }
}

/// A framed piece: a focus ring when focused.
fn ring(focused: bool) -> (BorderColor, Node) {
    (
        BorderColor::all(if focused { FOCUS_RING } else { Color::NONE }),
        Node {
            border: UiRect::all(px(6)),
            padding: UiRect::all(px(4)),
            border_radius: BorderRadius::all(px(12)),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            ..default()
        },
    )
}

fn spawn_hand(
    commands: &mut Commands,
    pen: &Pen,
    art: &CardArt,
    (hand, looks): (&[u16], &[Option<card_game::StoneLook>]),
    focus: HandFocus,
    (custom, name): (bool, Option<&str>),
) -> Entity {
    let a = art.hand.as_ref();
    commands
        .spawn(full_screen("hand-select", CARD_Z))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(40),
                    padding: UiRect::axes(px(56), px(40)),
                    border_radius: BorderRadius::all(px(32)),
                    ..default()
                },
                BackgroundColor(BOX_FILL),
            ))
            .with_children(|panel| {
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: px(16),
                        ..default()
                    })
                    .with_children(|row| {
                        for (i, stone) in hand.iter().enumerate() {
                            let mut slot = row.spawn(ring(focus == HandFocus::Slot(i)));
                            slot.with_children(|s| {
                                let name = stone_sprite(*stone);
                                match a.and_then(|a| a.pieces.get(name.as_str())) {
                                    // Stored upside down, as the stones'
                                    // faces are (openspec AS.554).
                                    Some(p) => {
                                        stone_on_tile(
                                            s,
                                            a,
                                            p,
                                            1.0,
                                            looks.get(i).copied().flatten(),
                                        );
                                    }
                                    None => {
                                        s.spawn(pen.text(
                                            &format!("#{stone:03}"),
                                            Step::Md,
                                            Role::Primary,
                                        ));
                                    }
                                }
                            });
                        }
                    });
                if let Some(name) = name {
                    panel.spawn((
                        CardScreenRoot("stone name"),
                        pen.text(name, Step::Md, Role::Primary),
                    ));
                }
                panel
                    .spawn((
                        HandButtons,
                        Node {
                            flex_direction: FlexDirection::Row,
                            // Each ring hugs its own button (openspec AS.2051):
                            // stretched, the second button's ring took the
                            // first's height, an empty box under its
                            // half-height bar.
                            align_items: AlignItems::Center,
                            column_gap: px(48),
                            ..default()
                        },
                    ))
                    .with_children(|buttons| {
                        let mut button = |name: &'static str, text: &str, focused: bool| {
                            buttons.spawn(ring(focused)).with_children(|b| {
                                match a.and_then(|a| a.pieces.get(name)) {
                                    Some(p) => {
                                        b.spawn(button_art(p)).with_children(|t| {
                                            shadowed_label(t, pen, a, text, HAND_LABEL_SIZE)
                                        });
                                    }
                                    None => label(b, pen, a, text, HAND_LABEL_SIZE),
                                }
                            });
                        };
                        button(BEGIN, "Play", focus == HandFocus::Begin);
                        if custom {
                            button(CUSTOM, "Custom", focus == HandFocus::Custom);
                        }
                    });
            });
        })
        .id()
}

fn spawn_quit(commands: &mut Commands, pen: &Pen, art: &CardArt, focus: QuitFocus) -> Entity {
    let a = art.prompt.as_ref();
    commands
        .spawn(full_screen("quit", CARD_Z))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(32),
                    padding: UiRect::axes(px(64), px(40)),
                    border_radius: BorderRadius::all(px(32)),
                    ..default()
                },
                BackgroundColor(BOX_FILL),
            ))
            .with_children(|panel| {
                label(panel, pen, a, "Quit this game?", 56.0);
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: px(32),
                        ..default()
                    })
                    .with_children(|row| {
                        for (text, on, off, me) in [
                            (
                                "Yes",
                                crate::yes_no::YES_ON,
                                crate::yes_no::YES_OFF,
                                QuitFocus::Yes,
                            ),
                            (
                                "No",
                                crate::yes_no::NO_ON,
                                crate::yes_no::NO_OFF,
                                QuitFocus::No,
                            ),
                        ] {
                            let focused = focus == me;
                            let piece =
                                a.and_then(|a| a.pieces.get(if focused { on } else { off }));
                            match piece {
                                Some(p) => {
                                    row.spawn(button_art(p)).with_children(|t| {
                                        if let Some(a) = a {
                                            bitmap_text(
                                                t,
                                                a,
                                                text,
                                                LABEL_SIZE,
                                                Color::srgb(0.03, 0.05, 0.16),
                                            );
                                        }
                                    });
                                }
                                None => {
                                    row.spawn(ring(focused))
                                        .with_children(|b| label(b, pen, a, text, LABEL_SIZE));
                                }
                            }
                        }
                    });
            });
        })
        .id()
}

/// The loot's words where a string didn't read (no interface model).
const LOOT_UNREAD: &str = "You won!";

/// A pirate's loot over the whole picture (openspec AS.673; stand-in
/// ledger `card-loot`): a backdrop the board's camera left on nothing is
/// hidden under, the reward card's title, the stone given in its own
/// picture with its name, the coins' title, and the prompt to go on, the
/// walking pad's bottom face as every prompt of the TV's draws it.
fn spawn_loot(
    commands: &mut Commands,
    pen: &Pen,
    art: &CardArt,
    loot: &LootShown,
    labels: crate::pad::Labels,
) -> Entity {
    let theme = &pen.theme;
    let a = art.prompt.as_ref();
    let picture = loot.stone.and_then(|n| {
        art.hand
            .as_ref()
            .and_then(|h| h.pieces.get(stone_sprite(n).as_str()))
    });
    commands
        .spawn((
            full_screen("loot", CARD_Z),
            BackgroundColor(Color::srgba(0.01, 0.02, 0.08, 0.97)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(28),
                    padding: UiRect::axes(px(72), px(44)),
                    border: UiRect::all(px(3)),
                    border_radius: BorderRadius::all(px(32)),
                    ..default()
                },
                BackgroundColor(BOX_FILL),
                BorderColor::all(theme.gold),
            ))
            .with_children(|panel| {
                // The coins' report draws no title (its title is the
                // reporter's default, openspec AS.1324): the reward card's
                // title alone, ours where neither report read.
                match (loot.card_title.as_deref(), loot.coins) {
                    (Some(title), _) => label(panel, pen, a, title, 56.0),
                    (None, Some(_)) => {}
                    (None, None) => label(panel, pen, a, LOOT_UNREAD, 56.0),
                }
                if let Some(p) = picture {
                    stone_on_tile(panel, art.hand.as_ref(), p, 2.0, loot.stone_look);
                }
                if let Some(name) = &loot.stone_name {
                    label(panel, pen, a, name, LABEL_SIZE);
                }
                if let Some(c) = loot.coins {
                    spawn_coins(panel, pen, art, c);
                }
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: px(16),
                        ..default()
                    })
                    .with_children(|line| {
                        crate::pause::glyph(
                            line,
                            pen,
                            crate::pad::prompt(labels, crate::pad::Face::South),
                        );
                        label(line, pen, a, crate::collected_box::CONTINUE, LABEL_SIZE);
                    });
            });
        })
        .id()
}

/// The coins' report (openspec AS.1324): the coin and the total it counts
/// up to, and the gain beside it once it counts (`UI - TR - Reward - Coins -
/// Update`'s inset and its plus label); digits ours, the coin the HUD's.
fn spawn_coins(
    panel: &mut ChildSpawnerCommands,
    pen: &Pen,
    art: &CardArt,
    c: card_game::CoinCounts,
) {
    panel
        .spawn((
            CardScreenRoot("coins"),
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(20),
                ..default()
            },
        ))
        .with_children(|row| {
            if let Some(coin) = art.report.as_ref().and_then(|r| r.pieces.get(REPORT_COIN)) {
                row.spawn(stone_picture(coin, 72.0 / (coin.size.y * UNIT).max(1.0)));
            }
            // The total and the gain whatever they read, a gain of 0
            // included, as `UI - TR - Reward - Coins - Update` shows both
            // (openspec AS.1520: a card pirate's repeat win pays nothing by
            // his reward tiers, and his total is the hero's gold).
            let a = art.prompt.as_ref();
            named_line(
                row,
                pen,
                a,
                "coins total",
                &c.shown().to_string(),
                (64.0, LABEL_COLOR),
                (Step::Lg, Role::Primary),
            );
            if c.gain_up() {
                named_line(
                    row,
                    pen,
                    a,
                    "coins gained",
                    &format!("+{}", c.gained),
                    (LABEL_SIZE, pen.theme.gold),
                    (Step::Md, Role::Accent),
                );
            }
        });
}

/// The strip's choices: each its pad face and our word (openspec AS.875,
/// AS.879).
pub(crate) fn choices(strip: Strip) -> &'static [(crate::pad::Face, &'static str)] {
    match strip {
        Strip::Lost => &[
            (crate::pad::Face::South, PLAY_AGAIN),
            (crate::pad::Face::East, LEAVE),
        ],
        Strip::Won | Strip::Tutorial => {
            &[(crate::pad::Face::South, crate::collected_box::CONTINUE)]
        }
    }
}

/// The strip at the bottom over the board (openspec AS.875, AS.879): each
/// choice its pad glyph and our word; at a tutorial stop its line (the
/// disc's words, read at run time) in a column at the left, in the TV's own
/// type, clear of the board and the stones the stop shows (openspec
/// AS.877).
fn spawn_over(
    commands: &mut Commands,
    pen: &Pen,
    art: &CardArt,
    strip: Option<Strip>,
    (line, name): (Option<&str>, Option<&str>),
    labels: crate::pad::Labels,
    report: Option<&ReportShown>,
) -> Entity {
    let a = art.prompt.as_ref();
    let choices = strip.map_or(&[][..], choices);
    let root = commands
        .spawn((
            CardScreenRoot("over"),
            // The whole screen, so the strip (at the bottom) and the line (at
            // the left) each sit where they're put.
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                ..default()
            },
            GlobalZIndex(SCORE_Z),
        ))
        .with_children(|screen| {
            if choices.is_empty() {
                return;
            }
            let mut row = screen.spawn(Node {
                position_type: PositionType::Absolute,
                left: px(0),
                bottom: px(48),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            });
            row.with_children(|root| {
                root.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: px(64),
                        padding: UiRect::axes(px(48), px(20)),
                        border: UiRect::all(px(3)),
                        border_radius: BorderRadius::all(px(28)),
                        ..default()
                    },
                    BackgroundColor(BOX_FILL),
                    BorderColor::all(pen.theme.gold),
                ))
                .with_children(|strip| {
                    for (face, word) in choices {
                        strip
                            .spawn(Node {
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: px(16),
                                ..default()
                            })
                            .with_children(|line| {
                                crate::pause::glyph(line, pen, crate::pad::prompt(labels, *face));
                                label(line, pen, a, word, LABEL_SIZE);
                            });
                    }
                });
            });
        })
        .id();
    if let Some(line) = line {
        let boxed = commands
            .spawn((
                CardScreenRoot("tutorial line"),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(TUTORIAL_LEFT),
                    top: px(TUTORIAL_TOP),
                    ..default()
                },
            ))
            .with_children(|top| {
                top.spawn((
                    Node {
                        width: px(TUTORIAL_WIDTH),
                        padding: UiRect::axes(px(28), px(24)),
                        border: UiRect::all(px(3)),
                        border_radius: BorderRadius::all(px(28)),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(BOX_FILL),
                    BorderColor::all(pen.theme.gold),
                ))
                .with_children(|b| {
                    b.spawn(pen.text(line, Step::Md, Role::Primary));
                });
            })
            .id();
        commands.entity(root).add_child(boxed);
    }
    if let Some(r) = report {
        let banner = spawn_report(commands, pen, art, r);
        commands.entity(root).add_child(banner);
    }
    if let Some(name) = name {
        let boxed = commands
            .spawn((
                CardScreenRoot("stone name"),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    top: px(NAME_TOP),
                    width: percent(100),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
            ))
            .with_children(|top| {
                top.spawn((
                    Node {
                        padding: UiRect::axes(px(40), px(16)),
                        border: UiRect::all(px(3)),
                        border_radius: BorderRadius::all(px(24)),
                        ..default()
                    },
                    BackgroundColor(BOX_FILL),
                    BorderColor::all(pen.theme.gold),
                ))
                .with_children(|b| {
                    b.spawn(pen.text(name, Step::Lg, Role::Primary));
                });
            })
            .id();
        commands.entity(root).add_child(boxed);
    }
    root
}

/// Where the report's bar sits, design px from the top: the update leaves
/// it 35 of the original's units over the screen's middle (its last slide).
const REPORT_TOP: f32 = 540.0 - 35.0 * 2.25 - REPORT_BAR_H / 2.0;
/// The bar's height, design px (its 88 units, at the hand's 2).
const REPORT_BAR_H: f32 = 88.0 * UNIT;

/// Where the update hangs the won or lost line and the opponent's name on
/// the bar, the original's screen units below its middle (openspec AS.1520,
/// `UI - Theatrical Report - Card Game - Update`'s stage 5: the line at -20,
/// the name at 12, both centred). Stacked in the bar's column instead, the
/// two sat a line's height apart and the name's top met the line.
pub(crate) const REPORT_LINE_Y: f32 = -20.0;
pub(crate) const REPORT_NAME_Y: f32 = 12.0;

/// A wrapper that centres a report line on the bar `y` units below its
/// middle, out of the bar's flow (openspec AS.1520).
fn report_line_at(y: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(0),
        top: px(y * UNIT),
        width: percent(100),
        height: percent(100),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}

/// A piece of the board's end report that slides (openspec AS.1411): the
/// bar (with all on it), the won or lost line, the opponent's name, the box.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReportPiece {
    Bar,
    Line,
    Name,
    Box,
}

/// When each of the report's stages first came, seconds on the TV's clock
/// (openspec AS.1411): a piece's slide runs from its stage's coming, so a
/// respawn of the screen at the next stage doesn't start it again.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub(crate) struct ReportClock {
    pub(crate) came: Vec<f32>,
}

impl ReportClock {
    /// The report at `stage` (none: gone) seen at `now`.
    pub(crate) fn note(&mut self, stage: Option<i32>, now: f32) {
        let Some(stage) = stage else {
            self.came.clear();
            return;
        };
        while self.came.len() <= stage.max(0) as usize {
            self.came.push(now);
        }
    }

    fn since(&self, stage: usize, now: f32) -> Option<f32> {
        self.came.get(stage).map(|t| now - t)
    }
}

/// One leg of a slide: `from` to `to` (the original's screen units off the
/// piece's resting place, + right and down) over `secs`, eased out.
fn leg(from: Vec2, to: Vec2, secs: f32, t: f32) -> Vec2 {
    let k = (t / secs).clamp(0.0, 1.0);
    let k = 1.0 - (1.0 - k) * (1.0 - k);
    from.lerp(to, k)
}

/// Where `piece` stands off its resting place, in the original's screen
/// units, `now` on the clock (openspec AS.1411, from `UI - Theatrical
/// Report - Card Game - Layout` and `- Update`): the bar raised from 700
/// below its gameplay container's middle to 50 over it in 0.5 s, then to 30
/// over 0.1 s and 35 over 0.05 s (its rest), and down 1000 over 0.5 s from
/// stage 12; the won or lost line from 900 left over 0.3 s and the name
/// over 0.7 s, from stage 6; the box from 1000 down to 0 over 0.5 s from
/// stage 7 and to 15 over 0.1 s from 8 (its rest). Each from the stage its
/// branch moves on to ([`card_game::CardReport::LINES_AT`]).
pub(crate) fn report_offset(piece: ReportPiece, clock: &ReportClock, now: f32) -> Vec2 {
    let since = |s| clock.since(s, now);
    match piece {
        ReportPiece::Bar => {
            if let Some(t) = since(12) {
                return leg(Vec2::ZERO, Vec2::new(0.0, 1035.0), 0.5, t);
            }
            let Some(t) = since(0) else {
                return Vec2::new(0.0, 735.0);
            };
            if t < 0.5 {
                leg(Vec2::new(0.0, 735.0), Vec2::new(0.0, -15.0), 0.5, t)
            } else if t < 0.6 {
                leg(Vec2::new(0.0, -15.0), Vec2::new(0.0, 5.0), 0.1, t - 0.5)
            } else {
                leg(Vec2::new(0.0, 5.0), Vec2::ZERO, 0.05, t - 0.6)
            }
        }
        ReportPiece::Line | ReportPiece::Name => {
            let secs = if piece == ReportPiece::Line { 0.3 } else { 0.7 };
            let t = since(card_game::CardReport::LINES_AT as usize).unwrap_or(0.0);
            leg(Vec2::new(-900.0, 0.0), Vec2::ZERO, secs, t)
        }
        ReportPiece::Box => {
            if let Some(t) = since(card_game::CardReport::BOX_AT as usize + 1) {
                return leg(Vec2::new(0.0, -15.0), Vec2::ZERO, 0.1, t);
            }
            let t = since(card_game::CardReport::BOX_AT as usize).unwrap_or(0.0);
            leg(Vec2::new(0.0, 985.0), Vec2::new(0.0, -15.0), 0.5, t)
        }
    }
}

/// Each frame: the report's stages noted as they come, and each piece set
/// where its slide has it (openspec AS.1411).
fn slide_report(
    read: Res<CardRead>,
    time: Res<Time>,
    mut clock: ResMut<ReportClock>,
    mut pieces: Query<(&ReportPiece, &mut UiTransform)>,
) {
    let now = time.elapsed_secs();
    clock.note(read.report.as_ref().map(|r| r.stage), now);
    for (piece, mut t) in &mut pieces {
        let off = report_offset(*piece, &clock, now) * UNIT;
        let want = Val2::px(off.x, off.y);
        if t.translation != want {
            t.translation = want;
        }
    }
}

/// The board's end report (openspec AS.1323; stand-in ledger
/// `card-report`): the report bar across the screen in the global
/// record's own art, from the report's raising (the god-ray it raises at
/// stage 4 is an effect's container, no image, so not drawn); the won or
/// lost line and the opponent's name on the bar from stage 6, each
/// centred where the update hangs it ([`REPORT_LINE_Y`], [`REPORT_NAME_Y`]);
/// the box under it from stage 7, the score line in it from stage 9; every
/// word the interface's, read at run time. Ours:
/// the places (the update's slides end there), the type, no 3D stack, no
/// god-ray.
fn spawn_report(commands: &mut Commands, pen: &Pen, art: &CardArt, r: &ReportShown) -> Entity {
    let ra = art.report.as_ref();
    let a = art.prompt.as_ref();
    commands
        .spawn((
            CardScreenRoot("report"),
            ReportPiece::Bar,
            UiTransform::default(),
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(REPORT_TOP),
                width: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            let mut bar = root.spawn((
                CardScreenRoot("report bar"),
                Node {
                    width: percent(100),
                    height: px(REPORT_BAR_H),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ));
            match ra.and_then(|a| a.pieces.get(REPORT_BAR)) {
                Some(b) => {
                    bar.insert(ImageNode {
                        image_mode: NodeImageMode::Stretch,
                        ..upright_image(b.image.clone())
                    });
                }
                None => {
                    bar.insert(BackgroundColor(BOX_FILL));
                }
            }
            if r.lines_up() {
                bar.with_children(|b| {
                    if let Some(line) = &r.line {
                        b.spawn((
                            report_line_at(REPORT_LINE_Y),
                            ReportPiece::Line,
                            UiTransform::default(),
                        ))
                        .with_children(|b| {
                            named_line(
                                b,
                                pen,
                                a,
                                "report line",
                                line,
                                (LABEL_SIZE, LABEL_COLOR),
                                (Step::Md, Role::Primary),
                            );
                        });
                    }
                    if let Some(name) = &r.name {
                        b.spawn((
                            report_line_at(REPORT_NAME_Y),
                            ReportPiece::Name,
                            UiTransform::default(),
                        ))
                        .with_children(|b| {
                            named_line(
                                b,
                                pen,
                                a,
                                "report name",
                                name,
                                (56.0, pen.theme.gold),
                                (Step::Lg, Role::Accent),
                            );
                        });
                    }
                });
            }
            if r.box_up() {
                root.spawn((
                    CardScreenRoot("report box"),
                    ReportPiece::Box,
                    UiTransform::default(),
                    Node {
                        margin: UiRect::top(px(16)),
                        padding: UiRect::axes(px(48), px(20)),
                        min_width: px(480),
                        min_height: px(72),
                        border: UiRect::all(px(3)),
                        border_radius: BorderRadius::all(px(24)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(BOX_FILL),
                    BorderColor::all(pen.theme.gold),
                ))
                .with_children(|bx| {
                    if r.score_up()
                        && let Some(score) = &r.score
                    {
                        named_line(
                            bx,
                            pen,
                            a,
                            "report score",
                            score,
                            (LABEL_SIZE, LABEL_COLOR),
                            (Step::Md, Role::Primary),
                        );
                    }
                });
            }
        })
        .id()
}

fn spawn_score(
    commands: &mut Commands,
    pen: &Pen,
    art: &CardArt,
    (me, them): (i32, i32),
) -> Entity {
    let a = art.score.as_ref();
    commands
        .spawn((
            CardScreenRoot("score"),
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(24),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(SCORE_Z),
        ))
        .with_children(|root| {
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: px(240),
                ..default()
            })
            .with_children(|row| {
                // The scripts tint each side's box; ours: blue the player's,
                // red the opponent's, the stones' own frame colours.
                for (n, tint) in [(me, PLAYER_TINT), (them, OPPONENT_TINT)] {
                    let tile = a.and_then(|a| a.pieces.get(SCORE_TILE));
                    let cap = a.and_then(|a| a.pieces.get(SCORE_CAP));
                    row.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|bx| {
                        let h = cap.map_or(88.0, |c| c.size.y * UNIT);
                        if let Some(c) = cap {
                            bx.spawn((score_cap(c, h, tint, false), ScorePiece { cap: true }));
                        }
                        // The tile runs under each cap's inner edge
                        // (openspec AS.1321): three abutting nodes rounded to
                        // the TV's pixels each on its own left a pixel of
                        // what's behind between them at 4/3 scale.
                        let mut mid = bx.spawn(Node {
                            min_width: px(96),
                            height: px(h),
                            margin: UiRect::horizontal(px(-SCORE_SEAM)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        });
                        mid.insert(ScorePiece { cap: false });
                        match tile {
                            Some(t) => {
                                mid.insert(ImageNode {
                                    image_mode: NodeImageMode::Stretch,
                                    color: tint,
                                    ..upright_image(t.image.clone())
                                });
                            }
                            None => {
                                mid.insert(BackgroundColor(BOX_FILL));
                            }
                        }
                        mid.with_children(|m| {
                            label(m, pen, art.hand.as_ref().or(a), &n.to_string(), SCORE_SIZE)
                        });
                        if let Some(c) = cap {
                            bx.spawn((score_cap(c, h, tint, true), ScorePiece { cap: true }));
                        }
                    });
                }
            });
        })
        .id()
}

/// A score box's piece, for the layout tests: `cap` its end caps, else the
/// tile between them.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScorePiece {
    pub(crate) cap: bool,
}

/// The card screens as `/api/_test/tv` reports them.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CardScreensShot {
    /// The hand select up: the hand shown, the recommended, the collection
    /// and the focus.
    pub hand: Option<HandShot>,
    /// The score header's numbers, the player's first, while a board is up.
    pub score: Option<(i32, i32)>,
    pub board: bool,
    /// The board's pick state as the manager holds it.
    pub pick: Option<card_game::BoardRead>,
    /// The quit confirm up, and its focus.
    pub quit: Option<QuitFocus>,
    /// A pirate's loot up, as drawn (openspec AS.673).
    pub loot: Option<LootShown>,
    /// The board's own end report up, as drawn (openspec AS.1411).
    pub report: Option<ReportShown>,
    /// A tutorial stop's line as read off the disc (openspec AS.877).
    pub tutorial: Option<String>,
    /// What the screens answered this session, in order.
    pub answered: Vec<String>,
    /// The hand select's stones' pips and badges as read (openspec AS.1370).
    pub looks: Vec<(u16, card_game::StoneLook)>,
    /// Which screens are drawn now, by name.
    pub drawn: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HandShot {
    pub hand: Vec<u16>,
    pub recommended: Vec<u16>,
    pub collection: Vec<u16>,
    pub focus: HandFocus,
    pub custom: bool,
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct CardShots<'w, 's> {
    screens: Option<Res<'w, CardScreens>>,
    read: Option<Res<'w, CardRead>>,
    roots: Query<'w, 's, &'static CardScreenRoot>,
}

impl CardShots<'_, '_> {
    /// None until the run has played a card game.
    pub(crate) fn shot(&self) -> Option<CardScreensShot> {
        let (screens, read) = (self.screens.as_ref()?, self.read.as_ref()?);
        let shot = CardScreensShot {
            hand: screens.hand.as_ref().map(|e| HandShot {
                hand: e.hand.clone(),
                recommended: e.offer.recommended.clone(),
                collection: e.offer.collection.clone(),
                focus: e.focus,
                custom: e.can_custom(),
            }),
            score: read.score.filter(|_| read.board),
            board: read.board,
            pick: read.pick.clone(),
            quit: screens.quit,
            loot: read.loot.clone(),
            report: read.report.clone(),
            tutorial: read.tutorial.clone(),
            answered: screens.answered.clone(),
            looks: read.looks.clone(),
            drawn: self.roots.iter().map(|r| r.0).collect(),
        };
        (shot != CardScreensShot::default()).then_some(shot)
    }
}

/// A button's disc art at its template's size, its label laid over it, the
/// right way up (openspec AS.581): the hand select's Play and Custom, the
/// quit confirm's two.
fn button_art(p: &crate::completion::Piece) -> (Node, ImageNode) {
    (
        Node {
            width: px(p.size.x * UNIT),
            height: px(p.size.y * UNIT),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        upright_image(p.image.clone()),
    )
}

/// A score box's end cap `h` high in its owner's `tint`, upright (openspec
/// AS.581), the right one `mirrored` across.
fn score_cap(
    c: &crate::completion::Piece,
    h: f32,
    tint: Color,
    mirrored: bool,
) -> (Node, ImageNode) {
    (
        Node {
            width: px(c.size.x * UNIT),
            height: px(h),
            ..default()
        },
        // Stretched as the tile is (openspec AS.2050): `Auto` fits the
        // 32 by 87 texture inside its 32 by 88 node by aspect, about a pixel
        // short top and bottom at his window's scale, a step at each end of
        // the tile.
        ImageNode {
            flip_x: mirrored,
            color: tint,
            image_mode: NodeImageMode::Stretch,
            ..upright_image(c.image.clone())
        },
    )
}

/// The hand select's back scale (`CardGame UI - Get Card Size`, openspec
/// AS.1370): the stone's tile and its pip strips drawn at this share of
/// their templates; its picture and badge at their own.
pub(crate) const BACK_SCALE: f32 = 0.59;
/// How far a pip strip's inner edge reaches over the tile, in template
/// units (the same macro's pip offset: 6 at the back scale).
pub(crate) const PIP_OFFSET: f32 = 6.0 * BACK_SCALE;
/// The element badge's side, template units, at the tile's bottom left.
pub(crate) const BADGE: f32 = 64.0;
/// The pip strip for a strength of 1 to 4.
fn pip_sprite(strength: u8) -> String {
    format!("CardArt_Pip{strength}")
}
/// The element badge for an element set's index.
fn badge_sprite(element: u8) -> String {
    format!("CardArt_ElementalIcon_({element:02})")
}
/// Every pip strip's and badge's name, for the art's load.
const LOOK_ART: [&str; 12] = [
    "CardArt_Pip1",
    "CardArt_Pip2",
    "CardArt_Pip3",
    "CardArt_Pip4",
    "CardArt_ElementalIcon_(00)",
    "CardArt_ElementalIcon_(01)",
    "CardArt_ElementalIcon_(02)",
    "CardArt_ElementalIcon_(03)",
    "CardArt_ElementalIcon_(04)",
    "CardArt_ElementalIcon_(05)",
    "CardArt_ElementalIcon_(06)",
    "CardArt_ElementalIcon_(07)",
];

/// Where a stone's pieces sit, as `CardGame UI - Create Card Sprite` lays
/// them out (openspec AS.1370), in template units from the stone's
/// top-left: the whole stone's side (the tile and the strips standing out
/// of its edges), the tile's corner and side, the picture's corner, the
/// badge's corner, and each edge's strip (north, east, south, west) as its
/// centre and its turn clockwise, its strip `pip` long and `pip_h` high.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct StoneLayout {
    pub(crate) side: f32,
    pub(crate) back_at: f32,
    pub(crate) back: f32,
    pub(crate) picture_at: f32,
    pub(crate) badge_at: Vec2,
    pub(crate) pip: Vec2,
    pub(crate) pips: [(Vec2, f32); 4],
}

/// [`StoneLayout`] for a tile template `back` wide, a picture `picture`
/// wide and pip strips `pip` (width, height) in the record.
pub(crate) fn stone_layout(back: f32, picture: f32, pip: Vec2) -> StoneLayout {
    let back = back * BACK_SCALE;
    let pip = pip * BACK_SCALE;
    let stand = (pip.y - PIP_OFFSET).max(0.0);
    let side = back + 2.0 * stand;
    let mid = side / 2.0;
    let half = pip.y / 2.0;
    StoneLayout {
        side,
        back_at: stand,
        back,
        picture_at: (side - picture) / 2.0,
        badge_at: Vec2::new(stand, stand + back - BADGE),
        pip,
        pips: [
            (Vec2::new(mid, half), 0.0),
            (Vec2::new(side - half, mid), 90.0),
            (Vec2::new(mid, side - half), 180.0),
            (Vec2::new(half, mid), 270.0),
        ],
    }
}

/// A stone as the hand select's 2D sprites make one (openspec AS.1322,
/// AS.1370; chotchki's playtest of 2026-11-29, capture
/// `2026-11-29T19-55-36.823Z-pad`): its tile ([`STONE_TILE`]) at the back
/// scale, its picture centred on it at its own size, its element badge at
/// the tile's bottom left and a pip strip for its strength standing out of
/// each edge that has one, all as [`stone_layout`] puts them; the whole in
/// the bare picture's place at `scale`. The picture bare where the record
/// holds no tile.
fn stone_on_tile(
    parent: &mut ChildSpawnerCommands,
    art: Option<&crate::completion::Art>,
    p: &crate::completion::Piece,
    scale: f32,
    look: Option<card_game::StoneLook>,
) {
    let Some((a, t)) = art.and_then(|a| Some((a, a.pieces.get(STONE_TILE)?))) else {
        parent.spawn(stone_picture(p, scale));
        return;
    };
    let pip_size = a
        .pieces
        .get("CardArt_Pip1")
        .map_or(Vec2::new(t.size.x, 37.0), |p| p.size);
    let l = stone_layout(t.size.x, p.size.x, pip_size);
    // Template units to design px: the whole stone in the bare picture's place.
    let f = p.size.x * UNIT * scale / l.side;
    let at = |left: f32, top: f32, w: f32, h: f32| Node {
        position_type: PositionType::Absolute,
        left: px(left * f),
        top: px(top * f),
        width: px(w * f),
        height: px(h * f),
        ..default()
    };
    parent
        .spawn((
            Node {
                width: px(l.side * f),
                height: px(l.side * f),
                ..default()
            },
            StoneTile,
        ))
        .with_children(|stone| {
            stone.spawn((
                at(l.back_at, l.back_at, l.back, l.back),
                upright_image(t.image.clone()),
                StonePiece::Tile,
            ));
            stone.spawn((
                at(l.picture_at, l.picture_at, p.size.x, p.size.y),
                upright_image(p.image.clone()),
                StonePiece::Picture,
            ));
            let Some(look) = look else {
                return;
            };
            if let Some(e) = look.element
                && let Some(b) = a.pieces.get(badge_sprite(e).as_str())
            {
                stone.spawn((
                    at(l.badge_at.x, l.badge_at.y, BADGE, BADGE),
                    upright_image(b.image.clone()),
                    StonePiece::Badge(e),
                ));
            }
            for (edge, (&strength, (centre, turn))) in look.strengths.iter().zip(l.pips).enumerate()
            {
                let Some(strip) = (strength > 0)
                    .then(|| a.pieces.get(pip_sprite(strength.min(4)).as_str()))
                    .flatten()
                else {
                    continue;
                };
                stone.spawn((
                    at(
                        centre.x - l.pip.x / 2.0,
                        centre.y - l.pip.y / 2.0,
                        l.pip.x,
                        l.pip.y,
                    ),
                    upright_image(strip.image.clone()),
                    UiTransform::from_rotation(Rot2::degrees(turn)),
                    StonePiece::Pips(edge as u8, strength),
                ));
            }
        });
}

/// A drawn stone's piece, for the tests: its tile, its picture, its badge
/// (the element) and a pip strip (the edge, north first, and the strength).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StonePiece {
    Tile,
    Picture,
    Badge(u8),
    Pips(u8, u8),
}

/// A stone's tile node, for the tests.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StoneTile;

/// A stone's hand-select picture at `scale` times its template's size, the
/// right way up (openspec AS.581: the interface's images run bottom row
/// first): the hand select's slots and the loot panel's stone.
fn stone_picture(p: &crate::completion::Piece, scale: f32) -> (Node, ImageNode) {
    (
        Node {
            width: px(p.size.x * UNIT * scale),
            height: px(p.size.y * UNIT * scale),
            ..default()
        },
        upright_image(p.image.clone()),
    )
}

#[cfg(test)]
mod tests;
