//! A dialogue's yes-or-no question on the TV's run (openspec AU.6, AU
//! design decision 2): what the scripts ask and how the answer goes back.
//!
//! - **The question.** A dialogue made with a yes-or-no title (Cali's
//!   challenge question in her hub intro, Flynn's ready question before the
//!   next chapter) says its lines, then, at state 11 of the dialogue UI
//!   (`UI Systems`' `current dialogue ui`), shows the original's confirmation
//!   prompt (`Dialogue - Show Yes/No Prompt`): its `control - yes_no prompt
//!   status` set to 0 and a menu page shown whose definition's `extra def
//!   data` holds the dialogue UI. The dialogue waits there until the status
//!   moves off 0: 1 for no, 2 for yes ([`up`]).
//! - **The answer.** The page's buttons run `Dialogue - No Action` or
//!   `Dialogue - Yes Action` on the page (the dialogue's `dialogue accepted`
//!   or `dialogue cancelled` set, the status moved, `Dialogue Last YesNo
//!   Accepted` written), then `Menu - Close Menu Immediately`, which takes
//!   the page off. [`answer`] runs those same three macros on the page, in
//!   the game systems' name, as the original's menu does when its button is
//!   pressed.
//!
//! What's ours (stand-in ledger: `yes-no`): the TV asks the question on a
//! modal of its own and runs the answer, in place of the menu system drawing
//! the confirmation prompt's page and taking its accept press (the host
//! feeds no menu buttons, and the interface draws nothing yet).
//!
//! The hub's people offer screens the TV doesn't have (openspec AU.34), and
//! none may leave the player stuck under it:
//!
//! - **A cutscene's menu** (`Cutscene - Add Scene - Show Menu`: Persephone's
//!   upgrade pre-menu, the disc's only one on the hub and level 214) holds
//!   its scene until a button picks a branch, and the menu system the TV
//!   doesn't run never puts its page up. [`back_out_of_menu`] picks the
//!   branch the menu's back button picks the step it waits (stand-in ledger:
//!   `cutscene-menu`).
//! - **A screen a yes brings up** (Auric's and Hatterson's stores, Brock's
//!   arenas, Cali's challenges, every card pirate's game: [`SCREENS`]): each queues
//!   a screen on the update macros the TV doesn't run, and every dialogue
//!   refuses its talk button from then on, Flynn's way on among them. The
//!   macro is answered with nothing shown ([`answer_screen`]; stand-in
//!   ledger: `hub-screens`). In a build that doesn't play the card game
//!   (`played-card-games` off, the default), only a card pirate (Dreadbeard on the hub,
//!   Fangs and the others on 205, 211's and 215's) waits on what his screen
//!   would have done, his game's end: he's told it's quit
//!   ([`quit_card_game`]), which plays his quit scene and gives his talk
//!   back, nothing won, lost or saved. While the hero stays where he said
//!   yes, that pirate's question asked again is answered with the pirate's
//!   own no and never put up ([`hold_card_question`], openspec AS.822: a
//!   kid pressing talk met the same empty question each time); walked
//!   [`LEFT_A_CARD_PIRATE`] away, the next talk asks it again. The log says
//!   once a run, at INFO, that the card game isn't in this build.

use guac_script::{Halt, Value, Vm};

use crate::scripts::{ScriptWorld, WorldHost, running};

/// The dialogue UI's state while its yes-or-no question waits.
pub const ASKING: i32 = 11;
/// `control - yes_no prompt status`: waiting, no, yes.
pub const WAITING: i32 = 0;
pub const NO: i32 = 1;
pub const YES: i32 = 2;

/// The macros the confirmation prompt's buttons run.
pub const YES_ACTION: &str = "Dialogue - Yes Action";
pub const NO_ACTION: &str = "Dialogue - No Action";
pub const CLOSE_MENU: &str = "Menu - Close Menu Immediately";

/// The macros a yes on the hub calls for a screen the TV doesn't have:
/// answered by the host ([`answer_screen`]).
pub const SCREENS: [&str; 4] = [
    "System - Store UI - Show Menu",
    "Arena UI - Show Arena Select UI",
    "System - Show Heroic Challenge Select UI",
    "Card Game - Start Card Game",
];

/// What each of [`SCREENS`] would open, as its line in the log names it
/// (openspec AS.453): a yes to it writes that it isn't built yet, once a
/// yes, and the talk ends as before with nothing on the screen.
pub const UNBUILT: [(&str, &str); 4] = [
    (SCREENS[0], "the stores (Auric's, Hatterson's)"),
    (SCREENS[1], "the arenas (Brock's)"),
    (SCREENS[2], "the Heroic Challenges (Cali's)"),
    (
        SCREENS[3],
        "the card game (a card pirate's: Dreadbeard's on the hub, Fangs' and the other pirates' on 205, 211's, 215's)",
    ),
];

/// The card game among [`SCREENS`], whose pirate waits on its end.
const CARD_GAME: &str = "Card Game - Start Card Game";
/// The pirate's variable the card game ends by writing, and what a game
/// quit leaves in it.
const WIN_VALUE: &str = "win val";
const GAME_QUIT: i32 = -2;

/// How far the hero goes across the ground, metres, from where a card
/// pirate's yes was answered as a quit before that pirate's question is put
/// up again (openspec AS.822): past a talk's reach of where he stood.
pub const LEFT_A_CARD_PIRATE: f32 = 6.0;

/// A card game a yes asked for, quit (openspec AS.822): the question that
/// asked for it and, from the TV's next read, where the hero stood across
/// the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardQuit {
    pub question: Value,
    pub hero_at: Option<(f32, f32)>,
}

/// The game systems' script, in whose name the answer runs.
const GAME_SYSTEMS: &str = "GameSystems.ai";

/// A question the scripts wait on.
#[derive(Debug, Clone, PartialEq)]
pub struct Prompt {
    /// The dialogue UI asking it.
    pub ui: Value,
    /// Its question: the string the dialogue was made with.
    pub question: Value,
    /// The question's English text, once the interface's model reads it.
    pub text: Option<String>,
    /// Whether the original's prompt starts on Yes (`force yes focus`).
    pub yes_first: bool,
    /// The menu page showing it, whose buttons the answer runs as.
    pub page: Value,
    /// A hat box asking whether to wear its hat (openspec AS.2105,
    /// [`up_or_hat`]), answered by its own page's actions
    /// ([`crate::treasure::answer_wear`]); none for a dialogue's question.
    pub hat_box: Option<guac_script::PlacementId>,
}

fn global(vm: &Vm, name: &str) -> Option<Value> {
    let g = vm.program().global_named(name)?;
    vm.global_peek(g).map(|v| vm.value(v))
}

fn field(vm: &Vm, v: Value, name: &str) -> Option<Value> {
    vm.field(v, name).map(|f| vm.value(f))
}

/// The question the current dialogue UI waits on, if one does and its page
/// is up.
pub fn up(vm: &Vm, world: &ScriptWorld) -> Option<Prompt> {
    let ui = global(vm, "UI Systems").and_then(|u| field(vm, u, "current dialogue ui"))?;
    if ui == Value::Null
        || field(vm, ui, "state").and_then(|s| s.as_i32()) != Some(ASKING)
        || field(vm, ui, "control - yes_no prompt status").and_then(|s| s.as_i32()) != Some(WAITING)
    {
        return None;
    }
    let text = field(vm, ui, "text data")?;
    let question = field(vm, text, "yes_no dialogue string").filter(|q| *q != Value::Null)?;
    let page = global(vm, "menu control data").and_then(|m| field(vm, m, "current menu"))?;
    let holds = field(vm, page, "menu def")
        .and_then(|d| field(vm, d, "extra def data"))
        .and_then(|s| vm.set(s).map(|e| e.contains(&ui)))
        .unwrap_or(false);
    if !holds {
        return None;
    }
    let yes_first = field(vm, text, "force yes focus")
        .and_then(|f| f.as_i32())
        .is_some_and(|f| f > 0);
    Some(Prompt {
        ui,
        question,
        text: world.text_of(question),
        yes_first,
        page,
        hat_box: None,
    })
}

/// The question the TV asks a hat's wearer in its own words, the hat's name
/// read at run time where its string reads (openspec AS.2105): the box's
/// own question isn't drawn, and ours keeps clear of its words (the
/// as-hat-wear review).
pub fn wear_line(name: Option<&str>) -> String {
    match name {
        Some(n) if !n.trim().is_empty() => format!("Put the {} on your head?", n.trim()),
        _ => "Put it on your head?".to_owned(),
    }
}

/// A dialogue's question ([`up`]), else a hat box's wear question
/// ([`crate::treasure::wear_asked`]) as one: the box as its asker, the
/// hat's name as its question, the TV's own line ([`wear_line`]) as its
/// text and the focus on Yes.
pub fn up_or_hat(vm: &Vm, world: &ScriptWorld) -> Option<Prompt> {
    up(vm, world).or_else(|| {
        let ask = crate::treasure::wear_asked(vm, world)?;
        let ui = vm
            .handle_of(ask.hat_box)
            .map_or(Value::Int(ask.hat_box as i32), Value::Entity);
        let name = (ask.name != Value::Null)
            .then(|| world.text_of(ask.name))
            .flatten();
        Some(Prompt {
            ui,
            question: ask.name,
            text: Some(wear_line(name.as_deref())),
            yes_first: true,
            page: ask.page,
            hat_box: Some(ask.hat_box),
        })
    })
}

/// Whether `a` and `b` are one question: the same dialogue UI asking the
/// same string on the same page.
pub fn same(a: &Prompt, b: &Prompt) -> bool {
    (a.ui, a.question, a.page) == (b.ui, b.question, b.page)
}

/// `prompt` answered as its page's yes or no button answers it: the
/// button's action on the page, then the page closed. False when that
/// question is no longer up (another on the same dialogue UI included) or
/// the run has no game systems to answer in.
pub fn answer(
    vm: &mut Vm,
    host: &mut WorldHost<'_, '_>,
    prompt: &Prompt,
    yes: bool,
) -> Result<bool, Halt> {
    if let Some(hat_box) = prompt.hat_box {
        let ask = crate::treasure::WearAsk {
            hat_box,
            page: prompt.page,
            name: prompt.question,
        };
        let done = crate::treasure::answer_wear(vm, host, &ask, yes)?;
        if done {
            host.world.last_yes = None;
        }
        return Ok(done);
    }
    if !up(vm, host.world).is_some_and(|p| same(&p, prompt)) {
        return Ok(false);
    }
    // The original's menu runs its buttons in the UI's tick; the game
    // systems' placement stands in for it, as the level end's skip does.
    let Some(gs) = running(vm, host.world, GAME_SYSTEMS) else {
        return Ok(false);
    };
    let Some(control) = global(vm, "menu control data") else {
        return Ok(false);
    };
    let action = if yes { YES_ACTION } else { NO_ACTION };
    vm.call_for(gs, action, &[("current page info", prompt.page)], &[], host)?;
    vm.call_for(
        gs,
        CLOSE_MENU,
        &[
            ("current page info", prompt.page),
            ("cur menu control data", control),
        ],
        &[],
        host,
    )?;
    host.world.last_yes = yes.then_some(prompt.question);
    Ok(true)
}

/// Whether `up`, the question the run asks now, is a card pirate's asked
/// again while the hero stays where its yes was answered as a quit
/// (openspec AS.822): the TV answers it no without putting it up. `heroes`
/// are the joined heroes across the ground; the first read after the quit
/// marks where they stood, and once none is within [`LEFT_A_CARD_PIRATE`]
/// of it (or none is joined) the quit is forgotten and the next question is
/// asked.
pub fn hold_card_question(
    world: &mut ScriptWorld,
    up: Option<&Prompt>,
    heroes: &[(f32, f32)],
) -> bool {
    let Some(quit) = world.card_quit.as_mut() else {
        return false;
    };
    let Some(&first) = heroes.first() else {
        world.card_quit = None;
        return false;
    };
    let (x, z) = *quit.hero_at.get_or_insert(first);
    if !heroes
        .iter()
        .any(|(hx, hz)| (hx - x).hypot(hz - z) <= LEFT_A_CARD_PIRATE)
    {
        world.card_quit = None;
        return false;
    }
    up.is_some_and(|p| p.question == quit.question)
}

/// What the TV puts up of `now`, the question the run asks after its step
/// (openspec AS.822): a card pirate's question held by
/// [`hold_card_question`] is answered with his own no and none is put up;
/// any other is put up as asked. `heroes` are the joined heroes across the
/// ground.
pub fn ask_or_hold(
    vm: &mut Vm,
    host: &mut WorldHost<'_, '_>,
    now: Option<Prompt>,
    heroes: &[(f32, f32)],
) -> Result<Option<Prompt>, Halt> {
    let Some(p) = now else {
        hold_card_question(host.world, None, heroes);
        return Ok(None);
    };
    if !hold_card_question(host.world, Some(&p), heroes) {
        return Ok(Some(p));
    }
    answer(vm, host, &p, false)?;
    tracing::debug!("a card pirate asks again where his yes was quit: answered no");
    Ok(None)
}

/// Whether `name` is one of [`SCREENS`].
fn is_screen(name: &str) -> bool {
    SCREENS.iter().any(|s| name.eq_ignore_ascii_case(s))
}

/// Whether `name` is one of [`SCREENS`], which the host answers with
/// nothing shown (the module docs; stand-in ledger: `hub-screens`), a card
/// game's left for [`quit_card_game`].
pub fn answer_screen(world: &mut ScriptWorld, name: &str) -> bool {
    let card_game = name.eq_ignore_ascii_case(CARD_GAME);
    // A run playing the game (openspec AS.366: headless, or a TV build with
    // `played-card-games`) runs the original's own start; every other run
    // answers it here.
    if card_game && world.card_streams.plays_games() {
        return false;
    }
    world.card_game_answered |= card_game;
    if let Some((_, what)) = UNBUILT.iter().find(|(s, _)| name.eq_ignore_ascii_case(s)) {
        // The card game's line once a run (openspec AS.822): every pirate
        // asks for it at each talk, and the line said nothing new after the
        // first.
        if card_game && std::mem::replace(&mut world.card_line_said, true) {
            tracing::debug!(screen = name, "a yes asks for {what} again: quit");
        } else {
            tracing::info!(
                screen = name,
                "a yes asks for {what}, not built yet: the talk ends with nothing shown{}",
                if card_game {
                    " (the card game isn't in this build: every pirate's yes is answered as a quit)"
                } else {
                    ""
                }
            );
        }
        world.unbuilt.push(what);
    }
    is_screen(name)
}

/// A card game answered with nothing shown, quit as a player quitting would
/// (the module docs): the game's result the pirate waits on, in his `win
/// val`, set to the quit the card game's end would leave there. Whether a
/// pirate was told.
pub fn quit_card_game(vm: &mut Vm, world: &mut ScriptWorld) -> bool {
    if !std::mem::take(&mut world.card_game_answered) {
        return false;
    }
    let pirates: Vec<_> = world
        .people()
        .into_iter()
        .filter_map(|h| vm.placement_of(h))
        .filter(|id| vm.local(*id, WIN_VALUE).is_some())
        .collect();
    let mut told = false;
    for id in pirates {
        told |= vm.set_local(id, WIN_VALUE, Value::Int(GAME_QUIT));
    }
    // The question that yes answered, held while he stays (AS.822).
    if told && let Some(question) = world.last_yes.take() {
        world.card_quit = Some(CardQuit {
            question,
            hero_at: None,
        });
    }
    told
}

/// What a cutscene's menu scene waits on (openspec AS.76): a scene made by
/// `Cutscene - Add Scene - Show Menu` (Persephone's upgrade menu on level
/// 214) keeps a `menu info` among its scene's extra data and advances once
/// that info's `pick branch` is set, by its menu's buttons or, backed out
/// of, to the branch its definition names (`no branch title`). The info and
/// that branch, while a scene waits so.
pub fn cutscene_menu(vm: &Vm) -> Option<(Value, Value)> {
    let cs = global(vm, "cs control data")?;
    let scene = field(vm, field(vm, cs, "current cs")?, "cur scene data")?;
    let extra = field(vm, scene, "extra data")?;
    let info = vm
        .set(extra)?
        .iter()
        .copied()
        .find(|i| field(vm, *i, "pick branch") == Some(Value::Null))?;
    let def = field(vm, field(vm, scene, "scene definition")?, "extra def data")?;
    let branch = vm
        .set(def)?
        .iter()
        .find_map(|d| field(vm, *d, "no branch title"))?;
    Some((info, branch))
}

/// A cutscene's menu backed out of as a player backing out would, the step
/// its scene waits on it: the TV draws no such menu and buys no upgrade
/// (AK), so the scene goes on by its own back-out branch (stand-in ledger:
/// `cutscene-menu`). Whether one was.
pub fn back_out_of_menu(vm: &mut Vm) -> bool {
    match cutscene_menu(vm) {
        Some((info, branch)) => vm.set_reference(info, "pick branch", branch),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use guac_formats::igz::Igz;
    use guac_formats::igz::builder::IgzBuilder;
    use guac_formats::script::builder::{El, Writer};
    use guac_formats::script::{Class, Graph, StackClass};
    use guac_script::{Config, Generator, Mode, Obj, Program, Role, Unit, Whitelist};

    use super::*;

    /// openspec AS.453's line names every card pirate who waits on his game,
    /// not the hub's alone (the as-cards-play review: Fangs' and the jail's
    /// yes logged Dreadbeard's).
    #[test]
    fn the_card_games_unbuilt_line_names_every_card_pirate() {
        let (_, what) = UNBUILT
            .iter()
            .find(|(s, _)| *s == CARD_GAME)
            .expect("the card game's line");
        for pirate in ["Dreadbeard", "Fangs", "205", "211", "215"] {
            assert!(what.contains(pirate), "{what}");
        }
    }
    use crate::script_engine::NoEngine;
    use crate::scripts::{Files, Placed, headless_objects, headless_spawner};

    const FILE: Obj = Obj { unit: 0, index: 2 };
    const HANDLE: u64 = 0x30;
    const PATH: &str = "C:/tfb/Content/Levels/Includes/Global/scripts/GameSystems.ai";

    /// A file in the original's shape, our ops, as the game systems' script:
    /// `UI Systems`' current dialogue UI at `state`, its prompt status
    /// `status`, its text's question a marker named as Flynn's and `force
    /// yes focus` 1, and `menu control data`'s current page holding it in
    /// its definition's extra data when `held`; the prompt's buttons' three
    /// macros, the yes and no actions setting the status 2 and 1 and the
    /// close raising the page's `closed`.
    fn asking(state: i32, status: i32, held: bool) -> Arc<Program> {
        let mut b = IgzBuilder::new();
        {
            let mut w = Writer::new(&mut b);
            let w = &mut w;
            let text_ty = w.op(Class::DefineStructure, "Dialogue Text Data");
            let question = w.variable("yes_no dialogue string", "ScriptReference", None);
            let yes_first = w.variable("force yes focus", "ValueInfo", Some("IntMeasurement"));
            let ui_ty = w.op(Class::DefineStructure, "Dialogue UI Control");
            let state_var = w.variable("state", "ValueInfo", Some("IntMeasurement"));
            let status_var = w.variable(
                "control - yes_no prompt status",
                "ValueInfo",
                Some("IntMeasurement"),
            );
            let text = w.variable("text data", "ScriptStructure", None);
            w.refer(text, 0x24, text_ty);
            let systems_ty = w.op(Class::DefineStructure, "UI Systems Data");
            let current_ui = w.variable("current dialogue ui", "ScriptStructure", None);
            w.refer(current_ui, 0x24, ui_ty);
            let def_ty = w.op(Class::DefineStructure, "Menu Def");
            let extra = w.variable("extra def data", "ScriptSet", None);
            w.refer(extra, 0x24, ui_ty);
            let page_ty = w.op(Class::DefineStructure, "Menu Page Info");
            let menu_def = w.variable("menu def", "ScriptStructure", None);
            w.refer(menu_def, 0x24, def_ty);
            let closed = w.variable("closed", "ValueInfo", Some("IntMeasurement"));
            let control_ty = w.op(Class::DefineStructure, "Menu Control Data");
            let page = w.variable("current menu", "ScriptStructure", None);
            w.refer(page, 0x24, page_ty);
            let systems = w.b.object(0, "ScriptStructure", 0x20);
            w.text(systems, 0x08, "UI Systems");
            w.refer(systems, 0x1C, systems_ty);
            let control = w.b.object(0, "ScriptStructure", 0x20);
            w.text(control, 0x08, "menu control data");
            w.refer(control, 0x1C, control_ty);
            let marker = w.op(Class::DefineMacro, "Flynn_YES/NO_string");
            let yes = w.op(Class::DefineMacro, YES_ACTION);
            let no = w.op(Class::DefineMacro, NO_ACTION);
            let close = w.op(Class::DefineMacro, CLOSE_MENU);
            let ui = [El::Local(systems), El::Local(current_ui)];
            let (pre, _) = w.open(Class::PreScript, "PRESCRIPT");
            let (start, _) = w.open(Class::StartUp, "STARTUP");
            let n = w.int(state);
            w.set(&[ui[0], ui[1], El::Local(state_var)], n);
            let n = w.int(status);
            w.set(&[ui[0], ui[1], El::Local(status_var)], n);
            let one = w.int(1);
            w.set(&[ui[0], ui[1], El::Local(text), El::Local(yes_first)], one);
            let l = w.value(&[ui[0], ui[1], El::Local(text), El::Local(question)]);
            let r = w.reference(&[El::Local(marker)], None);
            let o = w.op(Class::SetReference, "setref||=");
            w.refer(o, 0x1C, l);
            w.refer(o, 0x20, r);
            w.push(o);
            // The page up either way, its extra data holding the UI or not.
            let zero = w.int(0);
            w.set(
                &[El::Local(control), El::Local(page), El::Local(closed)],
                zero,
            );
            if held {
                let set = w.stack(
                    StackClass::Set,
                    &[
                        El::Local(control),
                        El::Local(page),
                        El::Local(menu_def),
                        El::Local(extra),
                    ],
                );
                let element = w.group(&ui, None);
                let o = w.op(Class::ChangeMembership, "set [set]||to");
                w.refer(o, 0x1C, set);
                w.word(o, 0x20, 0);
                w.refer(o, 0x24, element);
                w.push(o);
            }
            w.end_block(start);
            let (shut, _) = w.open(Class::ShutDown, "SHUTDOWN");
            w.end_block(shut);
            let (section, _) = w.open(Class::MacroSection, "MACROS");
            let null = w.reference(&[El::Member("abstractscriptgroup", "null")], None);
            for (def, to) in [
                (marker, None),
                (yes, Some(YES)),
                (no, Some(NO)),
                (close, None),
            ] {
                let mut params = vec![("current page info", "ScriptReference", null)];
                if def == close {
                    params.push(("cur menu control data", "ScriptReference", null));
                }
                let p = w.open_macro(def, &params);
                if let Some(to) = to {
                    let n = w.int(to);
                    w.set(&[ui[0], ui[1], El::Local(status_var)], n);
                }
                if def == close {
                    let one = w.int(1);
                    w.set(
                        &[El::Local(control), El::Local(page), El::Local(closed)],
                        one,
                    );
                }
                w.end_block(p);
            }
            w.end_block(section);
            let (types, _) = w.open(Class::StructureSection, "STRUCTURES");
            for (ty, vars) in [
                (text_ty, vec![question, yes_first]),
                (ui_ty, vec![state_var, status_var, text]),
                (systems_ty, vec![current_ui]),
                (def_ty, vec![extra]),
                (page_ty, vec![menu_def, closed]),
                (control_ty, vec![page]),
            ] {
                let p = w.push(ty);
                for v in vars {
                    w.push(v);
                }
                w.end_block(p);
            }
            w.end_block(types);
            w.end_block(pre);
            w.end(PATH);
        }
        let bytes = b.build();
        let igz = Igz::parse(&bytes).unwrap();
        let graph = Graph::read(&igz).unwrap();
        let unit = Unit {
            name: "global",
            role: Role::Other,
            igz: &igz,
            graph: &graph,
        };
        Arc::new(Program::link(&[unit]).unwrap())
    }

    /// The fixture's STARTUP run on the game systems' placement; the
    /// prompt [`up`] reads then, answered by `answer` when given (the
    /// question as `asked` leaves what was read), and the status and the
    /// page's `closed` after.
    fn run(
        state: i32,
        status: i32,
        held: bool,
        answer_yes: Option<bool>,
    ) -> (
        Option<Prompt>,
        Option<bool>,
        Option<Prompt>,
        i32,
        i32,
        Option<Value>,
    ) {
        run_asking(state, status, held, answer_yes, |p| p.clone())
    }

    fn run_asking(
        state: i32,
        status: i32,
        held: bool,
        answer_yes: Option<bool>,
        asked: impl Fn(&Prompt) -> Prompt,
    ) -> (
        Option<Prompt>,
        Option<bool>,
        Option<Prompt>,
        i32,
        i32,
        Option<Value>,
    ) {
        let program = asking(state, status, held);
        let files = Files {
            placed: vec![Placed::named(FILE, "Macros_GameSystems", Some(PATH), 4)],
            ..Files::default()
        };
        let handles = HashMap::from([(FILE, HANDLE)]);
        let mut world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        let mut config = Config::new(Mode::Strict);
        config.whitelist = Whitelist::only(&[], &["GameSystems.ai"]);
        let sid = program.script_named("GameSystems.ai").unwrap();
        let mut vm = Vm::new(program, config);
        vm.add_at(HANDLE, "Macros_GameSystems", sid, FILE);
        let mut generator = Generator::seeded(1);
        let mut engine = NoEngine;
        let mut spawn = headless_spawner(0x1000);
        let mut host = WorldHost {
            world: &mut world,
            engine: &mut engine,
            generator: &mut generator,
            spawn: &mut spawn,
        };
        vm.step(&mut host).unwrap();
        let before = up(&vm, host.world);
        let answered = match (answer_yes, &before) {
            (Some(yes), Some(p)) => Some(answer(&mut vm, &mut host, &asked(p), yes).unwrap()),
            _ => None,
        };
        let after = up(&vm, host.world);
        let g = |vm: &Vm, name| vm.program().global_named(name).unwrap();
        let systems = vm.global(g(&vm, "UI Systems")).unwrap();
        let ui = vm.field(systems, "current dialogue ui").unwrap();
        let status = vm
            .field(ui, "control - yes_no prompt status")
            .and_then(|v| v.as_i32())
            .unwrap();
        let control = vm.global(g(&vm, "menu control data")).unwrap();
        let page = vm.field(control, "current menu").unwrap();
        let closed = vm
            .field(page, "closed")
            .and_then(|v| v.as_i32())
            .unwrap_or(0);
        let last_yes = host.world.last_yes;
        (before, answered, after, status, closed, last_yes)
    }

    /// A cutscene's control in the original's shape, our ops, as the game
    /// systems' script: `cs control data`'s current scene, its extra data
    /// holding a menu's info with no branch picked when `held`, and its
    /// definition's extra data the menu's back-out branch.
    fn scene_menu(held: bool) -> Arc<Program> {
        let mut b = IgzBuilder::new();
        {
            let mut w = Writer::new(&mut b);
            let w = &mut w;
            let info_ty = w.op(Class::DefineStructure, "Scene Menu Info");
            let pick = w.variable("pick branch", "ScriptReference", None);
            let def_ty = w.op(Class::DefineStructure, "Scene Menu Def");
            let title = w.variable("no branch title", "ScriptReference", None);
            let scene_def_ty = w.op(Class::DefineStructure, "Scene Def");
            let extra_def = w.variable("extra def data", "ScriptSet", None);
            w.refer(extra_def, 0x24, def_ty);
            let scene_ty = w.op(Class::DefineStructure, "Scene Data");
            let extra = w.variable("extra data", "ScriptSet", None);
            w.refer(extra, 0x24, info_ty);
            let scene_def = w.variable("scene definition", "ScriptStructure", None);
            w.refer(scene_def, 0x24, scene_def_ty);
            let cs_ty = w.op(Class::DefineStructure, "Cutscene Data");
            let cur_scene = w.variable("cur scene data", "ScriptStructure", None);
            w.refer(cur_scene, 0x24, scene_ty);
            let control_ty = w.op(Class::DefineStructure, "Cutscene Control");
            let current = w.variable("current cs", "ScriptStructure", None);
            w.refer(current, 0x24, cs_ty);
            let structure = |w: &mut Writer<'_>, name: &str, ty| {
                let o = w.b.object(0, "ScriptStructure", 0x20);
                w.text(o, 0x08, name);
                w.refer(o, 0x1C, ty);
                o
            };
            let control = structure(w, "cs control data", control_ty);
            let info = structure(w, "the menu's info", info_ty);
            let def = structure(w, "the menu's def", def_ty);
            let back = w.op(Class::DefineMacro, "the menu's back-out");
            let (pre, _) = w.open(Class::PreScript, "PRESCRIPT");
            let (start, _) = w.open(Class::StartUp, "STARTUP");
            let l = w.value(&[El::Local(def), El::Local(title)]);
            let r = w.reference(&[El::Local(back)], None);
            let o = w.op(Class::SetReference, "setref||=");
            w.refer(o, 0x1C, l);
            w.refer(o, 0x20, r);
            w.push(o);
            let scene = [El::Local(control), El::Local(current), El::Local(cur_scene)];
            let add = |w: &mut Writer<'_>, to: &[El], what| {
                let set = w.stack(StackClass::Set, to);
                let element = w.group(&[El::Local(what)], None);
                let o = w.op(Class::ChangeMembership, "set [set]||to");
                w.refer(o, 0x1C, set);
                w.word(o, 0x20, 0);
                w.refer(o, 0x24, element);
                w.push(o);
            };
            add(
                w,
                &[
                    scene[0],
                    scene[1],
                    scene[2],
                    El::Local(scene_def),
                    El::Local(extra_def),
                ],
                def,
            );
            if held {
                add(w, &[scene[0], scene[1], scene[2], El::Local(extra)], info);
            }
            w.end_block(start);
            let (shut, _) = w.open(Class::ShutDown, "SHUTDOWN");
            w.end_block(shut);
            let (section, _) = w.open(Class::MacroSection, "MACROS");
            let p = w.open_macro(back, &[]);
            w.end_block(p);
            w.end_block(section);
            let (types, _) = w.open(Class::StructureSection, "STRUCTURES");
            for (ty, vars) in [
                (info_ty, vec![pick]),
                (def_ty, vec![title]),
                (scene_def_ty, vec![extra_def]),
                (scene_ty, vec![extra, scene_def]),
                (cs_ty, vec![cur_scene]),
                (control_ty, vec![current]),
            ] {
                let p = w.push(ty);
                for v in vars {
                    w.push(v);
                }
                w.end_block(p);
            }
            w.end_block(types);
            w.end_block(pre);
            w.end(PATH);
        }
        let bytes = b.build();
        let igz = Igz::parse(&bytes).unwrap();
        let graph = Graph::read(&igz).unwrap();
        let unit = Unit {
            name: "global",
            role: Role::Other,
            igz: &igz,
            graph: &graph,
        };
        Arc::new(Program::link(&[unit]).unwrap())
    }

    /// What [`cutscene_menu`] reads.
    type Menu = Option<(Value, Value)>;

    /// The fixture's STARTUP run: what [`cutscene_menu`] reads then, whether
    /// [`back_out_of_menu`] backed out and what it reads after.
    fn run_scene(held: bool) -> (Menu, bool, Menu) {
        let program = scene_menu(held);
        let files = Files {
            placed: vec![Placed::named(FILE, "Macros_GameSystems", Some(PATH), 4)],
            ..Files::default()
        };
        let handles = HashMap::from([(FILE, HANDLE)]);
        let mut world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        let mut config = Config::new(Mode::Strict);
        config.whitelist = Whitelist::only(&[], &["GameSystems.ai"]);
        let sid = program.script_named("GameSystems.ai").unwrap();
        let mut vm = Vm::new(program, config);
        vm.add_at(HANDLE, "Macros_GameSystems", sid, FILE);
        let mut generator = Generator::seeded(1);
        let mut engine = NoEngine;
        let mut spawn = headless_spawner(0x1000);
        let mut host = WorldHost {
            world: &mut world,
            engine: &mut engine,
            generator: &mut generator,
            spawn: &mut spawn,
        };
        vm.step(&mut host).unwrap();
        let before = cutscene_menu(&vm);
        let backed = back_out_of_menu(&mut vm);
        (before, backed, cutscene_menu(&vm))
    }

    /// openspec AS.76: a scene waiting on its menu is backed out of by its
    /// definition's own branch, the info picking it, so it's no longer
    /// waiting; a scene holding no menu has nothing to back out of.
    #[test]
    fn a_scenes_menu_is_backed_out_of_by_its_own_branch() {
        let (before, backed, after) = run_scene(true);
        let (_, branch) = before.expect("a scene waiting on its menu");
        assert_ne!(branch, Value::Null, "its back-out branch");
        assert!(backed);
        assert_eq!(after, None, "its branch picked");
        assert_eq!(run_scene(false), (None, false, None));
    }

    /// openspec AU.34: a card game answered tells its pirate it's quit,
    /// once; a store's answered, or none, leaves him as he is.
    #[test]
    fn a_card_game_answered_is_quit_once() {
        const PIRATE: &str = "C:/tfb/Content/Levels/Includes/GameElement_CardGame_Sky2/Scripts/CardPirate_Template.ai";
        let mut b = IgzBuilder::new();
        {
            let mut w = Writer::new(&mut b);
            let w = &mut w;
            let win = w.variable(WIN_VALUE, "ValueInfo", Some("IntMeasurement"));
            let (pre, _) = w.open(Class::PreScript, "PRESCRIPT");
            let (start, _) = w.open(Class::StartUp, "STARTUP");
            let zero = w.int(0);
            w.set(&[El::Local(win)], zero);
            w.end_block(start);
            let (shut, _) = w.open(Class::ShutDown, "SHUTDOWN");
            w.end_block(shut);
            w.end_block(pre);
            w.end(PIRATE);
        }
        let bytes = b.build();
        let igz = Igz::parse(&bytes).unwrap();
        let graph = Graph::read(&igz).unwrap();
        let unit = Unit {
            name: "global",
            role: Role::Other,
            igz: &igz,
            graph: &graph,
        };
        let program = Arc::new(Program::link(&[unit]).unwrap());
        let files = Files {
            placed: vec![Placed::named(FILE, "Dreadbeard", Some(PIRATE), 4)],
            ..Files::default()
        };
        let handles = HashMap::from([(FILE, HANDLE)]);
        let mut world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        let mut config = Config::new(Mode::Strict);
        config.whitelist = Whitelist::only(&[], &["CardPirate_Template.ai"]);
        let sid = program.script_named("CardPirate_Template.ai").unwrap();
        let mut vm = Vm::new(program, config);
        let id = vm.add_at(HANDLE, "Dreadbeard", sid, FILE);
        let mut generator = Generator::seeded(1);
        let mut engine = NoEngine;
        let mut spawn = headless_spawner(0x1000);
        vm.step(&mut WorldHost {
            world: &mut world,
            engine: &mut engine,
            generator: &mut generator,
            spawn: &mut spawn,
        })
        .unwrap();
        let win = |vm: &Vm| vm.local(id, WIN_VALUE).map(|v| vm.value(v));
        assert_eq!(win(&vm), Some(Value::Int(0)));
        assert!(!quit_card_game(&mut vm, &mut world), "none answered");
        assert!(answer_screen(&mut world, SCREENS[0]));
        assert!(!quit_card_game(&mut vm, &mut world), "a store answered");
        assert_eq!(win(&vm), Some(Value::Int(0)));
        assert!(answer_screen(&mut world, &CARD_GAME.to_ascii_lowercase()));
        // openspec AS.822: the question the yes answered is held with it.
        world.last_yes = Some(Value::Int(7));
        assert!(quit_card_game(&mut vm, &mut world));
        assert_eq!(win(&vm), Some(Value::Int(GAME_QUIT)));
        assert_eq!(
            world.card_quit,
            Some(CardQuit {
                question: Value::Int(7),
                hero_at: None
            })
        );
        assert_eq!(world.last_yes, None, "taken");
        world.card_quit = None;
        assert!(vm.set_local(id, WIN_VALUE, Value::Int(0)));
        assert!(!quit_card_game(&mut vm, &mut world), "told once");
        assert_eq!(win(&vm), Some(Value::Int(0)));
        assert_eq!(world.card_quit, None, "nothing quit, nothing held");
    }

    /// openspec AS.822: after a card pirate's yes is answered as a quit, his
    /// same question asked again is held (the TV answers it no) while a hero
    /// stays within [`LEFT_A_CARD_PIRATE`] of where the first read found
    /// him; another question isn't; once no hero is that near (or none is
    /// joined) the quit is forgotten and the question is asked again.
    #[test]
    fn a_card_pirates_question_is_held_while_the_hero_stays() {
        let mut world = ScriptWorld::new(&Files::default(), &HashMap::new(), [1, 2, 3, 4, 5, 6, 7]);
        let ask = |q: i32| Prompt {
            ui: Value::Int(1),
            question: Value::Int(q),
            text: None,
            yes_first: true,
            page: Value::Int(2),
            hat_box: None,
        };
        let (his, other) = (ask(7), ask(8));
        assert!(
            !hold_card_question(&mut world, Some(&his), &[(10.0, 10.0)]),
            "nothing quit"
        );
        world.card_quit = Some(CardQuit {
            question: Value::Int(7),
            hero_at: None,
        });
        assert!(
            !hold_card_question(&mut world, None, &[(10.0, 10.0)]),
            "none up"
        );
        assert_eq!(
            world.card_quit.and_then(|q| q.hero_at),
            Some((10.0, 10.0)),
            "marked"
        );
        assert!(hold_card_question(&mut world, Some(&his), &[(10.0, 10.0)]));
        assert!(!hold_card_question(
            &mut world,
            Some(&other),
            &[(10.0, 10.0)]
        ));
        // 5 m off, still his: held; a second hero far off doesn't free it.
        assert!(hold_card_question(
            &mut world,
            Some(&his),
            &[(40.0, 0.0), (13.0, 14.0)]
        ));
        // Walked 7.1 m off: forgotten, and back by him he's asked again.
        assert!(!hold_card_question(&mut world, None, &[(15.0, 15.0)]));
        assert_eq!(world.card_quit, None);
        assert!(!hold_card_question(&mut world, Some(&his), &[(10.0, 10.0)]));
        // No hero joined: forgotten too.
        world.card_quit = Some(CardQuit {
            question: Value::Int(7),
            hero_at: Some((0.0, 0.0)),
        });
        assert!(!hold_card_question(&mut world, Some(&his), &[]));
        assert_eq!(world.card_quit, None);
    }

    /// openspec AS.822, the TV's call ([`ask_or_hold`], what `yes_no.rs`
    /// puts up after each step): the question a quit card game holds is
    /// answered with the run's own no through its page and none is put up;
    /// another question, or the same once the hero has walked off, is put up
    /// and left waiting; with nothing up the walk still frees the hold.
    #[test]
    fn the_tv_answers_a_held_card_question_no_and_puts_none_up() {
        let program = asking(ASKING, WAITING, true);
        let files = Files {
            placed: vec![Placed::named(FILE, "Macros_GameSystems", Some(PATH), 4)],
            ..Files::default()
        };
        let handles = HashMap::from([(FILE, HANDLE)]);
        let status_of = |vm: &mut Vm| {
            let g = |name| vm.program().global_named(name).unwrap();
            let systems = vm.global(g("UI Systems")).unwrap();
            let ui = vm.field(systems, "current dialogue ui").unwrap();
            vm.field(ui, "control - yes_no prompt status")
                .and_then(|v| v.as_i32())
                .unwrap()
        };
        // (what's held, where the hero stands) -> (put up, status after)
        let held = |q: Option<Value>, at: (f32, f32)| {
            let mut world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
            let mut config = Config::new(Mode::Strict);
            config.whitelist = Whitelist::only(&[], &["GameSystems.ai"]);
            let sid = program.script_named("GameSystems.ai").unwrap();
            let mut vm = Vm::new(program.clone(), config);
            vm.add_at(HANDLE, "Macros_GameSystems", sid, FILE);
            let (mut generator, mut engine) = (Generator::seeded(1), NoEngine);
            let mut spawn = headless_spawner(0x1000);
            let mut host = WorldHost {
                world: &mut world,
                engine: &mut engine,
                generator: &mut generator,
                spawn: &mut spawn,
            };
            vm.step(&mut host).unwrap();
            let now = up(&vm, host.world).expect("a question");
            host.world.card_quit = q.map(|question| CardQuit {
                question: if question == Value::Null {
                    now.question
                } else {
                    question
                },
                hero_at: Some((0.0, 0.0)),
            });
            let put = ask_or_hold(&mut vm, &mut host, Some(now.clone()), &[at]).unwrap();
            let kept = host.world.card_quit.is_some();
            (put.map(|p| p == now), status_of(&mut vm), kept)
        };
        // His own question, the hero still by him: answered no, none up.
        assert_eq!(held(Some(Value::Null), (1.0, 1.0)), (None, NO, true));
        // Nothing held: put up, still waiting.
        assert_eq!(held(None, (1.0, 1.0)), (Some(true), WAITING, false));
        // Another question held: this one put up.
        assert_eq!(
            held(Some(Value::Int(9)), (1.0, 1.0)),
            (Some(true), WAITING, true)
        );
        // Walked off past the reach: forgotten, and his question put up.
        let far = LEFT_A_CARD_PIRATE + 0.5;
        assert_eq!(
            held(Some(Value::Null), (far, 0.0)),
            (Some(true), WAITING, false)
        );
    }

    /// openspec AS.822: the card game's not-built line at INFO once a run,
    /// saying the game isn't in this build; a later yes isn't at INFO, and
    /// each yes is still counted.
    #[test]
    fn the_card_games_line_is_logged_once_a_run() {
        let mut world = ScriptWorld::new(&Files::default(), &HashMap::new(), [1, 2, 3, 4, 5, 6, 7]);
        let lines = logged(|| {
            for _ in 0..3 {
                assert!(answer_screen(&mut world, CARD_GAME));
            }
        });
        let info: Vec<&String> = lines.iter().filter(|l| l.contains("INFO")).collect();
        assert_eq!(info.len(), 1, "{lines:?}");
        assert!(info[0].contains("isn't in this build"), "{lines:?}");
        assert_eq!(world.unbuilt.len(), 3);
        assert!(world.card_game_answered);
    }

    /// The log's lines while `f` runs.
    fn logged(f: impl FnOnce()) -> Vec<String> {
        use std::sync::Mutex;
        #[derive(Clone, Default)]
        struct Buf(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Buf {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let buf = Buf::default();
        let out = buf.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || out.clone())
            .finish();
        tracing::subscriber::with_default(subscriber, f);
        let text = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        text.lines().map(str::to_owned).collect()
    }

    /// openspec AS.453: a yes asking for one of the hub's screens the TV
    /// hasn't built writes one line naming it (Cali's Heroic Challenges,
    /// the stores, the arenas, the card game), once a yes; anything else
    /// writes none.
    #[test]
    fn a_yes_to_a_screen_not_built_logs_it_once() {
        let mut world = ScriptWorld::new(&Files::default(), &HashMap::new(), [1, 2, 3, 4, 5, 6, 7]);
        let lines = logged(|| {
            assert!(!answer_screen(&mut world, "Some Other Macro"));
            assert!(answer_screen(&mut world, &SCREENS[2].to_ascii_lowercase()));
        });
        assert_eq!(world.unbuilt, [UNBUILT[2].1]);
        let named: Vec<&String> = lines
            .iter()
            .filter(|l| l.contains("not built yet"))
            .collect();
        assert_eq!(named.len(), 1, "{lines:?}");
        assert!(named[0].contains("Heroic Challenges"), "{lines:?}");
        for (screen, what) in UNBUILT {
            world.unbuilt.clear();
            let lines = logged(|| assert!(answer_screen(&mut world, screen)));
            assert_eq!(world.unbuilt, [what], "{screen}");
            assert_eq!(
                lines
                    .iter()
                    .filter(|l| l.contains(what) && l.contains("not built yet"))
                    .count(),
                1,
                "{screen}: {lines:?}"
            );
        }
    }

    /// openspec AU.34: the screens a yes on the hub calls for are answered
    /// (any case, as the VM's names come), and nothing else is.
    #[test]
    fn the_hubs_screens_are_answered_and_nothing_else() {
        for s in SCREENS {
            assert!(is_screen(s), "{s}");
            assert!(is_screen(&s.to_ascii_lowercase()), "{s}");
        }
        assert!(SCREENS.contains(&CARD_GAME));
        // openspec AS.453: each named, in the order of the screens.
        assert_eq!(UNBUILT.map(|(s, _)| s), SCREENS);
        assert!(!is_screen("Portal - Warp Player to Location"));
        assert!(!is_screen(""));
    }

    /// openspec AU.6: a dialogue UI at its asking state with its status
    /// waiting and its page up is a question, its marker the question and
    /// Yes first; answered yes, the yes action and the page's close run
    /// (status 2, closed), no the no action (status 1), and it's gone. Any
    /// other state, a status off waiting, or a page not holding it isn't one.
    #[test]
    fn a_dialogues_question_is_read_off_its_ui_and_answered_through_its_page() {
        let (before, answered, after, status, closed, last_yes) =
            run(ASKING, WAITING, true, Some(true));
        let p = before.expect("a question");
        // openspec AS.822: a yes keeps the question it answered.
        assert_eq!(last_yes, Some(p.question));
        assert!(p.yes_first);
        assert_eq!(p.text, None, "no interface to read it by");
        assert!(matches!(p.question, Value::Object(_)), "{:?}", p.question);
        assert_eq!(answered, Some(true));
        assert_eq!((status, closed), (YES, 1));
        assert_eq!(after, None, "answered, it's gone");
        let (_, answered, after, status, closed, last_yes) =
            run(ASKING, WAITING, true, Some(false));
        assert_eq!(answered, Some(true));
        assert_eq!((status, closed), (NO, 1));
        assert_eq!(last_yes, None, "a no keeps none");
        assert_eq!(after, None);
        for (state, status, held) in [
            (ASKING - 1, WAITING, true),
            (ASKING, NO, true),
            (ASKING, YES, true),
            (ASKING, WAITING, false),
        ] {
            let (before, ..) = run(state, status, held, None);
            assert_eq!(before, None, "{state} {status} {held}");
        }
        // An answer chosen for another question on the same dialogue UI (its
        // string or its page another) answers nothing.
        for other in [
            (|p: &Prompt| Prompt {
                question: Value::Int(99),
                ..p.clone()
            }) as fn(&Prompt) -> Prompt,
            |p: &Prompt| Prompt {
                page: Value::Int(98),
                ..p.clone()
            },
        ] {
            let (_, answered, after, status, closed, last_yes) =
                run_asking(ASKING, WAITING, true, Some(true), other);
            assert_eq!(last_yes, None, "nothing answered, nothing kept");
            assert_eq!(answered, Some(false));
            assert!(after.is_some(), "still asking");
            assert_eq!((status, closed), (WAITING, 0));
        }
    }
}
