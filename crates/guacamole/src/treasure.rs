//! What's off the way (openspec AU.39): the treasure chests and the hat
//! boxes a kid walks to, on every level, run on their own scripts.
//!
//! - **A chest** (`Chest.ai`) rises and turns to a hero who comes within
//!   18 ft (30 for a Giant) and 5 ft of its height, then hangs there for as
//!   long as he stays within 28 ft (40). Mashing his fourth action (△, the
//!   gesture manager's alternate gesture: a press within the last 0.25 s)
//!   shakes it, the two locks popping at 0.4 and 0.75 and the master lock at
//!   1 after 3 s of it (a second for a Giant). It flings out treasure
//!   pieces, each worth what its own template's id says, in batches until
//!   its count, a piece's worth and one more a piece, passes the level's
//!   chest value (`Loot - Set Treasure Chest Value`: 63 on chapter 1, so
//!   62-72 gold in 10-12 pieces), for him to walk up, one past a rim brought
//!   back by its own `already corrected trajectory`,
//!   sets its slot of the level's saved flags (`chest 1` to `chest
//!   4`, by its id) and takes itself off; a chest whose flag reads set takes
//!   itself off at its start. It's drawn as the hub's people are
//!   ([`is_treasure`]), a skinned model of the level's, unwalked.
//! - **A hat box** (`Hat_Pickup.ai`) shakes the same way, opens over 3 s of
//!   mashing and hands over its hat: `Save - Collection Get/Set - Hat
//!   Collectable` marks it collected in the story save, so the box takes
//!   itself off at every start after, and the level's hat objective counts
//!   it. The original then shows the hat in a report (its bar, its buffs, a
//!   continue prompt) and puts it on the hero if the player says so. The
//!   TV draws the report's Continue with the pad's button
//!   ([`hat_report_waiting`]; the kid's press passes it, served to the
//!   scripts as `accept button`) and the question on its yes-or-no modal
//!   ([`wear_asked`], answered by the page's own actions through
//!   [`answer_wear`], openspec AS.2105); a yes runs the box's own way to his
//!   head: the hat's number in his figure's saved values, the hat's stream
//!   for his slot, his figure brought back in through the portal, and his
//!   join's equip hanging it on his `hat` node. A no keeps the hat in the
//!   collection, worn by nobody. The hat itself is the box's clone of its
//!   stream's template, joined as the box asks for it ([`crate::hats`],
//!   openspec AS.2104) and drawn at the reveal. Before any hat joins, the
//!   TV registers an outfit with no actor once a run ([`answer_hat_load`],
//!   openspec AS.158), so a box whose hat never joins (its stream not in the
//!   extract, its archive unreadable, an id off the disc's) clones nothing
//!   and never the hero; a hat that joins registers over it.
//! - A legendary treasure (`Loot_Specials.ai`, openspec AS.151) is a prop till
//!   a hero comes within 15 ft, when it takes itself into the collection
//!   (its STARTUP takes it off once it's there, so it waits for the save as
//!   a chest does), spins up in a scene of its own and pays out its
//!   definition's gold past the same report, passed here. Equipping a ship
//!   part is the treasure menu's, a screen the TV doesn't have: the TV
//!   equips one as it's collected ([`crate::ship_parts`], openspec AS.157;
//!   stand-in ledger: `ship-parts`).

use std::collections::HashMap;

use guac_script::{Halt, Obj, PlacementId, Value, Vm};

use crate::script_engine::Actor;
use crate::scripts::{Placed, ScriptWorld, WorldHost};

/// A chest and what it spawns (openspec AU.39, design decision 2's
/// whitelist), every tick, by script, on every level: the chest, its three
/// locks and their flash, the treasure pieces (`Chest_Loot`, whose script is
/// empty), the sound ducking under its fanfare and the confetti rockets.
pub const CHEST_SCRIPTS: [&str; 6] = [
    "/Chest.ai",
    "/Chest_Lock.ai",
    "/Lock_Flash.ai",
    "/Treasure_unit.ai",
    "/ducking_actor.ai",
    "/ConfettiRocket_Dummy.ai",
];

/// A hat box and what it spawns (openspec AU.39), every tick, by script, on
/// every level: the box, its lid and bow, and the report that names the hat
/// (`UI_TheatricalReporter.ai`), which the box waits out.
pub const HAT_SCRIPTS: [&str; 3] = ["/Hat_Pickup.ai", "/Hat_Lid.ai", "/UI_TheatricalReporter.ai"];

/// A legendary treasure and its definition (openspec AS.151), by script: the
/// `Legendary_Treasure_*` a level places, walked up to, spun and paid out in
/// a scene of its own, and each level's `Def_Ship_Part_<level>.ai`, which
/// defines what it pays. Equipping one is the treasure menu's, a screen the
/// TV doesn't have ([`crate::ship_parts`] equips it as it's collected).
pub const LEGENDARY_SCRIPTS: [&str; 17] = [
    "/Loot_Specials.ai",
    "/Def_Ship_Part_200.ai",
    "/Def_Ship_Part_201.ai",
    "/Def_Ship_Part_202.ai",
    "/Def_Ship_Part_203.ai",
    "/Def_Ship_Part_204.ai",
    "/Def_Ship_Part_205.ai",
    "/Def_Ship_Part_206.ai",
    "/Def_Ship_Part_207.ai",
    "/Def_Ship_Part_208.ai",
    "/Def_Ship_Part_209.ai",
    "/Def_Ship_Part_210.ai",
    "/Def_Ship_Part_211.ai",
    "/Def_Ship_Part_212.ai",
    "/Def_Ship_Part_213.ai",
    "/Def_Ship_Part_214.ai",
    "/Def_Ship_Part_215.ai",
];

/// Whether a placement whose script is `script` is treasure the TV draws as
/// it does the hub's people, on its placement's skinned model, unwalked: a
/// chest. A hat box's model is static: a prop's draw has it.
pub fn is_treasure(script: &str) -> bool {
    script.ends_with(CHEST_SCRIPTS[0])
}

/// Whether `actor` is a chest or hat box of the file, whose STARTUP reads
/// the story save and takes it off if it's been opened: it stays asleep
/// until the run's save is in ([`crate::story_save::start_run`]), which the
/// original's memory holds before a level loads and the TV's run only makes
/// after its first step, past any resume.
pub(crate) fn waits_for_the_save(templates: &HashMap<Obj, Placed>, actor: &Actor) -> bool {
    actor
        .obj
        .and_then(|o| templates.get(&o))
        .and_then(|p| p.script.as_deref())
        .is_some_and(|s| {
            s.ends_with(CHEST_SCRIPTS[0])
                || s.ends_with(HAT_BOX)
                || s.ends_with(LEGENDARY_SCRIPTS[0])
        })
}

/// The hat box's script, by its file name.
const HAT_BOX: &str = "/Hat_Pickup.ai";
/// What a box waits on in its `show player` behaviour, by that behaviour's
/// stage: the report that names the hat, then whether to wear it, whose
/// variable reads -1 waiting, 1 yes and 0 no.
const SHOWING: &str = "show player";
const SHOW_STAGE: &str = "show player stage";
const REPORTS: i32 = 1;
const ASKS_TO_WEAR: i32 = 2;
const WEAR_IT: &str = "equip hat?";
/// The report's stage waiting on the accept button, and the box's variables
/// holding it and the hat's name.
const REPORT_WAITS: i32 = 12;
const REPORT: &str = "tr actor ref";
const HAT_NAME: &str = "hat name";
/// A legendary treasure's name, its `show player` holding the same report
/// (openspec AS.151).
const TREASURE_NAME: &str = "treasure name";
/// What a hat's stream runs once it's in, leaving the level's outfit record
/// for the box to clone.
const REGISTER_OUTFIT: &str = "Portal - Register Outfit Item";

/// The placements the run holds of a script ending `script`.
fn placed_by(vm: &Vm, world: &ScriptWorld, script: &str) -> Vec<PlacementId> {
    world
        .templates
        .values()
        .filter(|p| p.script.as_deref().is_some_and(|s| s.ends_with(script)))
        .filter_map(|p| world.objects.get(&p.obj))
        .filter_map(|&h| vm.placement_of(h))
        .collect()
}

/// The hat boxes the run holds, by their placements.
fn hat_boxes(vm: &Vm, world: &ScriptWorld) -> Vec<PlacementId> {
    placed_by(vm, world, HAT_BOX)
}

/// The legendary treasures the run holds, by their placements.
fn legendary(vm: &Vm, world: &ScriptWorld) -> Vec<PlacementId> {
    placed_by(vm, world, LEGENDARY_SCRIPTS[0])
}

/// The legendary treasures in their `show player`, the report of what was
/// collected: what equips its ship part (openspec AS.157,
/// [`crate::ship_parts::on_collection`]).
pub(crate) fn legendary_showing(vm: &Vm, world: &ScriptWorld) -> Vec<PlacementId> {
    legendary(vm, world)
        .into_iter()
        .filter(|&id| vm.behaviour(id) == Some(SHOWING))
        .collect()
}

fn local(vm: &Vm, id: PlacementId, name: &str) -> Option<Value> {
    vm.local(id, name).map(|v| vm.value(v))
}

/// A box in `show player` at `stage`.
fn showing(vm: &Vm, id: PlacementId, stage: i32) -> bool {
    vm.behaviour(id) == Some(SHOWING)
        && local(vm, id, SHOW_STAGE).and_then(|v| v.as_i32()) == Some(stage)
}

/// The `anim info` of the report a box in its report stage shows.
fn report_anim(vm: &Vm, id: PlacementId) -> Option<Value> {
    let Value::Entity(report) = local(vm, id, REPORT)? else {
        return None;
    };
    let def = local(vm, vm.placement_of(report)?, "tr def ref")?;
    vm.field(def, "anim info").map(|v| vm.value(v))
}

/// `id`'s report, waiting on the accept button, passed as a press does.
fn pass_report(vm: &mut Vm, id: PlacementId) -> bool {
    if showing(vm, id, REPORTS)
        && let Some(anim) = report_anim(vm, id)
        && vm
            .field(anim, "stage")
            .map(|v| vm.value(v))
            .and_then(|v| v.as_i32())
            == Some(REPORT_WAITS)
    {
        return vm.set_field(anim, "stage", Value::Int(REPORT_WAITS + 1));
    }
    false
}

/// Each legendary treasure's report waiting on the accept button passed as a
/// press passes it (openspec AS.151; stand-in ledger: `ship-parts`): nothing
/// the TV draws asks a kid to press there. How many were. A hat box's report
/// and its wear question are the kid's own since openspec AS.2105: the TV
/// draws both ([`hat_report_waiting`], [`wear_asked`]) and a press or the
/// question's answer moves them on.
pub fn pass_legendary_reports(vm: &mut Vm, world: &ScriptWorld) -> usize {
    if !world.treasure_reports_passed {
        return 0;
    }
    let mut answered = 0;
    for id in legendary(vm, world) {
        answered += usize::from(pass_report(vm, id));
    }
    answered
}

/// A hat box whose report waits on the scripts' accept button (its stage
/// 12), with the hat's name string as the box holds it (`Null` where it
/// holds none): what the TV draws a Continue for (openspec AS.2105). The
/// press that passes it is the joined player's own, served to the scripts
/// as `accept button` (openspec AS.670).
pub fn hat_report_waiting(vm: &Vm, world: &ScriptWorld) -> Option<(PlacementId, Value)> {
    hat_boxes(vm, world).into_iter().find_map(|id| {
        let anim = report_anim(vm, id).filter(|_| showing(vm, id, REPORTS))?;
        let stage = vm.field(anim, "stage").map(|v| vm.value(v))?;
        (stage.as_i32() == Some(REPORT_WAITS))
            .then(|| (id, local(vm, id, HAT_NAME).unwrap_or(Value::Null)))
    })
}

/// The title the TV gives a hat's report, in its own words and clear of
/// the report's (its own bar isn't drawn; the as-hat-wear review).
pub const HAT_REPORT_TITLE: &str = "Look what was in the box!";
/// The kind a hat's report goes by on the TV's collected box
/// (`collected type` 2 is the scripts' own for a hat).
pub const HAT_REPORT_KIND: i32 = 2;

/// [`hat_report_waiting`] as the collected box the TV draws for it
/// (openspec AS.2105): our title, the hat's name as its string reads at run
/// time, and the box's Continue on the pad's bottom button, which is the
/// press that passes it.
pub fn hat_report_box(vm: &Vm, world: &ScriptWorld) -> Option<crate::collected::Collected> {
    let (id, name) = hat_report_waiting(vm, world)?;
    let words = |text: Option<String>| crate::collected::Words { name: None, text };
    Some(crate::collected::Collected {
        collectible: vm
            .handle_of(id)
            .map_or(Value::Int(id as i32), Value::Entity),
        kind: HAT_REPORT_KIND,
        title: words(Some(HAT_REPORT_TITLE.to_owned())),
        description: words((name != Value::Null).then(|| world.text_of(name)).flatten()),
        prompt: None,
        prompt_strings: None,
    })
}

/// The wear question's two answers, as its page's buttons run them: the box
/// adds the answering player to the ones it puts the hat on (or, with no
/// acting controller, the players that opened it) and sets `equip hat?` 1,
/// or sets it 0.
pub const WEAR_YES: &str = "Hat Confirm Menu - Action - Yes";
pub const WEAR_NO: &str = "Hat Confirm Menu - Action - No";
/// What closes the question's page after either.
const CLOSE_MENU: &str = "Menu - Close Menu Immediately";
/// The game systems' script, in whose name the answer runs, as a
/// dialogue's question's does ([`crate::prompt::answer`]).
const GAME_SYSTEMS: &str = "GameSystems.ai";

/// A hat box asking whether to wear its hat (openspec AS.2105): the box at
/// its question's stage with `equip hat?` waiting (-1), the menu page it
/// put up (`Null` where none is the current one), and the hat's name string
/// (`Null` where it holds none).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WearAsk {
    pub hat_box: PlacementId,
    pub page: Value,
    pub name: Value,
}

fn global(vm: &Vm, name: &str) -> Option<Value> {
    let g = vm.program().global_named(name)?;
    vm.global_peek(g).map(|v| vm.value(v))
}

/// The question a hat box waits on, if one does: what the TV puts on its
/// yes-or-no modal ([`crate::prompt::up_or_hat`]).
pub fn wear_asked(vm: &Vm, world: &ScriptWorld) -> Option<WearAsk> {
    hat_boxes(vm, world).into_iter().find_map(|id| {
        if !showing(vm, id, ASKS_TO_WEAR)
            || local(vm, id, WEAR_IT).and_then(|v| v.as_i32()) != Some(-1)
        {
            return None;
        }
        let page = global(vm, "menu control data")
            .and_then(|m| vm.field(m, "current menu").map(|v| vm.value(v)))
            .unwrap_or(Value::Null);
        Some(WearAsk {
            hat_box: id,
            page,
            name: local(vm, id, HAT_NAME).unwrap_or(Value::Null),
        })
    })
}

/// `ask` answered as its page's yes or no button answers it: the action on
/// the page in the game systems' name with no acting controller (so a yes
/// puts the hat on the players who opened the box), then the page closed.
/// False when that box no longer asks or the run has no game systems.
pub fn answer_wear(
    vm: &mut Vm,
    host: &mut WorldHost<'_, '_>,
    ask: &WearAsk,
    yes: bool,
) -> Result<bool, Halt> {
    if wear_asked(vm, host.world).map(|a| a.hat_box) != Some(ask.hat_box) {
        return Ok(false);
    }
    let Some(gs) = crate::scripts::running(vm, host.world, GAME_SYSTEMS) else {
        return Ok(false);
    };
    let control = global(vm, "menu control data").unwrap_or(Value::Null);
    let args = [
        ("current page info", ask.page),
        ("cur menu control data", control),
    ];
    vm.call_for(gs, if yes { WEAR_YES } else { WEAR_NO }, &args, &[], host)?;
    if ask.page != Value::Null {
        vm.call_for(gs, CLOSE_MENU, &args, &[], host)?;
    }
    Ok(true)
}

/// What a hat box's yes asks of the portal once his hat is in his slot:
/// his figure brought in again, so his spawn equips it.
pub const RESPAWN: &str = "Portal - Respawn Player";
/// What a player's spawn runs on his joined data: his figure's saved hat
/// hung on his `hat` node, its buffs set (`Spyro_PortalManager.ai`).
const EQUIP: &str = "Game - Equip Minion Hat";
const PORTAL_MANAGER: &str = "Spyro_PortalManager.ai";
/// What his figure's definition runs as he comes in: his totals (armor,
/// speed, crit, elemental strength) from his upgrades and his saved hat's
/// buffs, his armor written to his creature info.
pub const CALC_STATS: &str = "Minion - Calc Minion Stats";

/// `Portal - Respawn Player` answered by the TV (openspec AS.2105;
/// stand-in ledger: `hats`): the original takes his figure out and brings
/// it in again through the portal's own exit and entry, which the TV's join
/// stands in for and doesn't run, so run as written it took the hero off
/// for good. His minion is noted for [`equip_respawned`], which runs what
/// his spawn runs for the hat. Whether `name` was it.
pub fn answer_respawn(world: &mut ScriptWorld, name: &str, args: &[(&str, Value)]) -> bool {
    if !name.eq_ignore_ascii_case(RESPAWN) {
        return false;
    }
    if let Some(&(_, minion)) = args.iter().find(|(k, _)| *k == "respawn minion")
        && minion != Value::Null
    {
        world.hat_respawns.push(minion);
    }
    true
}

/// Each minion [`answer_respawn`] noted, brought back as his figure's way in
/// brings him: his totals worked out again from his figure's saved values
/// (`Minion - Calc Minion Stats` on his description, so the hat's buffs are
/// on), then `Game - Equip Minion Hat` on the joined data that holds him, in
/// the portal manager's name, which takes off any hat he wears, reads his
/// figure's saved hat and hangs the slot's outfit on his `hat` node at his
/// size. How many were.
pub fn equip_respawned(vm: &mut Vm, host: &mut WorldHost<'_, '_>) -> Result<usize, Halt> {
    let minions = std::mem::take(&mut host.world.hat_respawns);
    if minions.is_empty() {
        return Ok(0);
    }
    let Some(pm) = crate::scripts::running(vm, host.world, PORTAL_MANAGER) else {
        return Ok(0);
    };
    let joined: Vec<Value> = global(vm, "portal control data")
        .and_then(|p| vm.field(p, "player joined data").map(|v| vm.value(v)))
        .and_then(|s| vm.set(s).map(<[Value]>::to_vec))
        .unwrap_or_default();
    let mut equipped = 0;
    for minion in minions {
        let Some(&data) = joined
            .iter()
            .find(|&&j| vm.field(j, "minion").map(|v| vm.value(v)) == Some(minion))
        else {
            continue;
        };
        if let Some(desc) = vm
            .field(data, "minion description")
            .map(|v| vm.value(v))
            .filter(|d| *d != Value::Null)
        {
            vm.call_for(pm, CALC_STATS, &[("for minion data", desc)], &[], host)?;
        }
        vm.call_for(pm, EQUIP, &[("use joined data", data)], &[], host)?;
        if let Some(pp_hat) = global(vm, PP_HAT).filter(|v| *v != Value::Null)
            && let Some(tag) = vm
                .field(data, "loaded data")
                .map(|v| vm.value(v))
                .and_then(|l| vm.field(l, "tag data").map(|v| vm.value(v)))
                .filter(|t| *t != Value::Null)
        {
            read_saved_hat(vm, host, pm, pp_hat, tag)?;
        }
        equipped += 1;
    }
    Ok(equipped)
}

/// The portal's slot load of a figure's saved hat.
const LOAD_HAT: &str = "Portal - Load Hat";
use crate::figure::{PP_HAT, SAVE_VAL};

/// The hat `tag`'s saved values hold as the TV last read it (its number and
/// one; 0 bare), at his join ([`wear_at_join`]) or after a yes
/// ([`equip_respawned`]); none before either. What the TV keeps for his
/// figure ([`crate::figure::Values::hat`]).
pub fn saved_hat(world: &ScriptWorld, tag: Value) -> Option<u32> {
    world
        .saved_hats
        .iter()
        .rev()
        .find(|(t, _)| *t == tag)
        .map(|(_, h)| *h)
}

/// `tag`'s saved hat through the scripts' own getter, noted for
/// [`saved_hat`].
fn read_saved_hat(
    vm: &mut Vm,
    host: &mut WorldHost<'_, '_>,
    pm: PlacementId,
    pp_hat: Value,
    tag: Value,
) -> Result<u32, Halt> {
    let (_, saved) = vm.call_for(
        pm,
        SAVE_VAL,
        &[
            ("tag data", tag),
            ("save param info", pp_hat),
            ("set", Value::Int(0)),
        ],
        &["val"],
        host,
    )?;
    let hat = saved
        .first()
        .copied()
        .flatten()
        .and_then(|v| v.as_i32())
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0);
    host.world.saved_hats.retain(|(t, _)| *t != tag);
    host.world.saved_hats.push((tag, hat));
    Ok(hat)
}

/// A joined player's figure's saved hat put on him at his join (openspec
/// AS.2105; stand-in ledger: `hats`): the original's portal, as a tag
/// loads, asks `Portal - Load Hat` for the figure's slot (its stream into
/// the slot's outfit) and his spawn then equips it. The TV's join stands in
/// for that portal and runs neither, so once per join (his minion and his
/// tag data) the saved hat is read through the scripts' own `Save - Get/Set
/// Minion Save Val`; a hat there is asked for his slot through `Portal -
/// Load Hat` each step until it reads loaded, and then put on as a yes's
/// respawn puts it ([`equip_respawned`]). So a hat stays on through a swap,
/// a lift, a defeat's new hero and a new level. A bare figure is read once
/// and left. How many joins asked one this step.
pub fn wear_at_join(vm: &mut Vm, host: &mut WorldHost<'_, '_>) -> Result<usize, Halt> {
    let Some(pm) = crate::scripts::running(vm, host.world, PORTAL_MANAGER) else {
        return Ok(0);
    };
    let Some(pp_hat) = global(vm, PP_HAT).filter(|v| *v != Value::Null) else {
        return Ok(0);
    };
    let joined: Vec<Value> = global(vm, "portal control data")
        .and_then(|p| vm.field(p, "player joined data").map(|v| vm.value(v)))
        .and_then(|s| vm.set(s).map(<[Value]>::to_vec))
        .unwrap_or_default();
    let field = |vm: &Vm, v: Value, name: &str| {
        vm.field(v, name)
            .map(|f| vm.value(f))
            .filter(|x| *x != Value::Null)
    };
    let mut asked = 0;
    for data in joined {
        let (Some(minion), Some(loaded)) =
            (field(vm, data, "minion"), field(vm, data, "loaded data"))
        else {
            continue;
        };
        let Some(tag) = field(vm, loaded, "tag data") else {
            continue;
        };
        let key = (minion, tag);
        let loading = host.world.hats_loading.contains(&key);
        if !loading {
            if host.world.hats_read.contains(&key) {
                continue;
            }
            host.world.hats_read.push(key);
            // Loaded before his spawn (AS.2686): his spawn's own equip hung
            // it; only noted here.
            if host.world.hats_loaded_before_spawn.contains(&tag) {
                read_saved_hat(vm, host, pm, pp_hat, tag)?;
                continue;
            }
            // Whatever he came in wearing: his spawn's own equip runs at
            // the join on what his slot held then (the last figure's hat
            // after a swap), so the saved hat is loaded and put on all the
            // same, the equip taking off what he wears first.
            let hat = read_saved_hat(vm, host, pm, pp_hat, tag)?;
            if hat == 0 {
                continue;
            }
            // Any load state but done (3; the portal's tag load leaves 1),
            // so a slot holding another figure's finished hat load asks this
            // one's anew rather than reading that one done.
            vm.set_field(loaded, "load state", Value::Int(1));
        }
        // Off the list while it's asked, so a stop in the load leaves it
        // read and asked no more.
        host.world.hats_loading.retain(|k| *k != key);
        // His slot's (the level's hat number -1, as a box's yes passes it:
        // a parameter a host's call leaves out binds 0, the level's path).
        let (_, done) = vm.call_for(
            pm,
            LOAD_HAT,
            &[
                ("input loaded data", loaded),
                ("load hat index for level", Value::Int(-1)),
            ],
            &["hat load complete"],
            host,
        )?;
        if done.first().copied().flatten().and_then(|v| v.as_i32()) == Some(1) {
            host.world.hat_respawns.push(minion);
            asked += 1;
        } else {
            host.world.hats_loading.push(key);
        }
    }
    Ok(asked)
}

/// Steps a join waits on his hat's load before his spawn (openspec
/// AS.2686) before it gives up and lets him in, [`wear_at_join`] then
/// putting the hat on him once it loads: a hat's stream joins in a few
/// steps, and one that never does (an extract without the hats part, a
/// word no stream answers) mustn't keep him off the level.
pub const HAT_BEFORE_SPAWN_STEPS: u32 = 30;

/// His figure's saved hat loaded into his slot before his spawn (openspec
/// AS.2686), as the original's portal does at a tag's load: `Portal - Load
/// Hat` on the first player's slot (`tag` his tag data, just put on), its
/// load state set short of done the first time so a slot holding the last
/// figure's finished load asks his anew. True once it reads complete (at
/// once for a bare figure); his spawn's own equip then hangs his hat, and
/// [`wear_at_join`] leaves the join alone. The TV's and the harness's joins
/// call it each step between the tag and the activation, holding the
/// activation while it's false, up to [`HAT_BEFORE_SPAWN_STEPS`].
pub fn load_hat_before_spawn(
    vm: &mut Vm,
    host: &mut WorldHost<'_, '_>,
    tag: Value,
) -> Result<bool, Halt> {
    let Some(pm) = crate::scripts::running(vm, host.world, PORTAL_MANAGER) else {
        return Ok(true);
    };
    if vm.program().macro_named(LOAD_HAT).is_none() {
        return Ok(true);
    }
    let loaded = crate::scripts::slot_zero(vm)?;
    if vm.field(loaded, "tag data").map(|v| vm.value(v)) != Some(tag) {
        return Ok(true);
    }
    if !host.world.hats_before_spawn.contains(&tag) {
        host.world.hats_before_spawn.push(tag);
        vm.set_field(loaded, "load state", Value::Int(1));
    }
    let (_, done) = vm.call_for(
        pm,
        LOAD_HAT,
        &[
            ("input loaded data", loaded),
            ("load hat index for level", Value::Int(-1)),
        ],
        &["hat load complete"],
        host,
    )?;
    let complete = done.first().copied().flatten().and_then(|v| v.as_i32()) == Some(1);
    if complete && !host.world.hats_loaded_before_spawn.contains(&tag) {
        host.world.hats_loaded_before_spawn.push(tag);
    }
    Ok(complete)
}

/// The outfit record a hat box reads once its stream is in, registered with
/// no actor, once a run on a level placing a box (openspec AS.158), before
/// any box asks for its hat. With no record the box's two reads through it
/// drop, so its clone copies whatever `Actor Scratch G1` last held, the hero
/// as often as not, and its `my hat` is him: it hid him and took him off.
/// With this one the scratch reads nothing and the clone is skipped. A hat
/// that joins (openspec AS.2104, [`crate::hats`]) registers its own template
/// over it, so only a box whose hat never joins is left with it.
///
/// Whether it did, this step. A stop in the macro isn't tried again.
pub fn answer_hat_load(vm: &mut Vm, host: &mut WorldHost<'_, '_>) -> Result<bool, Halt> {
    if host.world.hat_load_answered
        || hat_boxes(vm, host.world).is_empty()
        || vm.program().macro_named(REGISTER_OUTFIT).is_none()
    {
        return Ok(false);
    }
    host.world.hat_load_answered = true;
    vm.call_with(None, REGISTER_OUTFIT, &[], &[], host)?;
    Ok(true)
}

/// The name of each hat a box and each legendary treasure is showing its
/// report for, as the report's bar names it: the strings the TV puts up in
/// its place.
pub fn hats_shown(vm: &Vm, world: &ScriptWorld) -> Vec<Value> {
    let named = |ids: Vec<PlacementId>, name: &str| {
        ids.into_iter()
            .filter(|id| showing(vm, *id, REPORTS))
            .filter_map(|id| local(vm, id, name))
            .filter(|s| *s != Value::Null)
            .collect::<Vec<_>>()
    };
    let mut shown = named(hat_boxes(vm, world), HAT_NAME);
    shown.extend(named(legendary(vm, world), TREASURE_NAME));
    shown
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use guac_formats::igz::Igz;
    use guac_formats::igz::builder::IgzBuilder;
    use guac_formats::script::builder::{El, Writer};
    use guac_formats::script::{Class, Graph};
    use guac_script::{Config, Generator, Handle, Mode, Program, Role, Unit, Whitelist};

    use super::*;
    use crate::script_engine::NoEngine;
    use crate::scripts::{Files, WorldHost, headless_objects, headless_spawner};

    const FILE: Obj = Obj {
        unit: 0,
        index: 0x7000,
    };
    const HANDLE: Handle = 0x30;
    const HAT: &str = "C:/tfb/Content/Levels/Includes/Hats/scripts/Hat_Pickup.ai";
    const CHEST: &str = "C:/tfb/Content/Levels/Includes/Spyro_GenericStuff/scripts/Chest.ai";

    /// A box in the original's shape, our ops: its `show player` behaviour
    /// and the variables the TV answers, `equip hat?` at -1 as the box sets
    /// it before it asks.
    fn hat_box() -> (Vm, ScriptWorld, PlacementId) {
        let mut b = IgzBuilder::new();
        {
            let mut w = Writer::new(&mut b);
            let w = &mut w;
            let stage = w.variable(SHOW_STAGE, "ValueInfo", Some("IntMeasurement"));
            let wear = w.variable(WEAR_IT, "ValueInfo", Some("IntMeasurement"));
            let showing = w.op(Class::UserBehavior, SHOWING);
            let script = w.script(
                HAT,
                |w| {
                    let none = w.int(-1);
                    w.set(&[El::Local(wear)], none);
                    let zero = w.int(0);
                    w.set(&[El::Local(stage)], zero);
                    w.set_behavior(showing);
                },
                |w| {
                    let (at, _) = w.define(REGISTER_OUTFIT, &[]);
                    w.flow_end();
                    w.end_block(at);
                },
                |w| {
                    let p = w.push(showing);
                    w.end_block(p);
                },
            );
            w.declare(script, &[stage, wear]);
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
            placed: vec![Placed::named(FILE, "HatBox_Pickup(1)", Some(HAT), 4)],
            ..Files::default()
        };
        let handles = HashMap::from([(FILE, HANDLE)]);
        let mut world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        let mut config = Config::new(Mode::Strict);
        config.whitelist = Whitelist::only(&[], &[HAT_BOX]);
        let sid = program.script_named("Hat_Pickup.ai").unwrap();
        let mut vm = Vm::new(program, config);
        let id = vm.add_at(HANDLE, "HatBox_Pickup(1)", sid, FILE);
        let mut generator = Generator::seeded(1);
        vm.step(&mut WorldHost {
            world: &mut world,
            engine: &mut NoEngine,
            generator: &mut generator,
            spawn: &mut headless_spawner(0x1000),
        })
        .unwrap();
        (vm, world, id)
    }

    fn wear(vm: &Vm, id: PlacementId) -> Option<i32> {
        local(vm, id, WEAR_IT).and_then(|v| v.as_i32())
    }

    fn answered(vm: &mut Vm, world: &mut ScriptWorld) -> bool {
        let mut host = WorldHost {
            world,
            engine: &mut NoEngine,
            generator: &mut Generator::seeded(1),
            spawn: &mut headless_spawner(0x2000),
        };
        answer_hat_load(vm, &mut host).unwrap()
    }

    /// openspec AS.158, kept past AS.2104: a level placing a box registers
    /// the hat's empty outfit once a run, before any hat joins, and one
    /// placing none registers nothing.
    #[test]
    fn a_box_has_its_empty_outfit_registered_once() {
        let (mut vm, mut world, _) = hat_box();
        assert!(answered(&mut vm, &mut world), "the box's level");
        assert!(!answered(&mut vm, &mut world), "registered again");
        let (mut vm, _, _) = hat_box();
        let handles = HashMap::new();
        let mut none = ScriptWorld::new(&Files::default(), &handles, headless_objects(&handles));
        assert!(!answered(&mut vm, &mut none), "a level with no box");
    }

    /// openspec AS.2105 (AU.39's automatic no retired): a box waiting on
    /// the wear question is the kid's to answer: it's asked, by the box,
    /// and nothing the TV runs each step answers it; a box at another stage,
    /// or one answered, asks nothing.
    #[test]
    fn a_box_asking_to_wear_its_hat_waits_for_the_kid() {
        let (mut vm, world, id) = hat_box();
        assert_eq!(vm.behaviour(id), Some(SHOWING));
        assert_eq!(wear_asked(&vm, &world), None, "at its first stage");
        assert!(vm.set_local(id, SHOW_STAGE, Value::Int(ASKS_TO_WEAR)));
        let ask = wear_asked(&vm, &world).expect("asked");
        assert_eq!(ask.hat_box, id);
        assert_eq!(ask.page, Value::Null, "no menu up in this run");
        assert_eq!(pass_legendary_reports(&mut vm, &world), 0);
        assert_eq!(wear(&vm, id), Some(-1), "nothing of the TV's answers it");
        assert!(wear_asked(&vm, &world).is_some(), "still asked");
        for answered in [0, 1] {
            assert!(vm.set_local(id, WEAR_IT, Value::Int(answered)));
            assert_eq!(wear_asked(&vm, &world), None, "answered {answered}");
        }
    }

    /// openspec AS.2105: the TV's modal reads a box's wear question as one
    /// of its own (no dialogue up): the box as its asker, the TV's own line,
    /// Yes first; answered, it's gone.
    #[test]
    fn the_tvs_modal_reads_a_boxs_wear_question() {
        let (mut vm, world, id) = hat_box();
        assert_eq!(crate::prompt::up_or_hat(&vm, &world), None);
        assert!(vm.set_local(id, SHOW_STAGE, Value::Int(ASKS_TO_WEAR)));
        let p = crate::prompt::up_or_hat(&vm, &world).expect("asked");
        assert_eq!(p.hat_box, Some(id));
        assert_eq!(p.ui, Value::Entity(HANDLE));
        assert_eq!(p.text.as_deref(), Some("Put it on your head?"));
        assert!(p.yes_first);
        assert!(vm.set_local(id, WEAR_IT, Value::Int(1)));
        assert_eq!(crate::prompt::up_or_hat(&vm, &world), None);
    }

    /// openspec AS.2105: the portal's respawn after a yes is the TV's, its
    /// minion noted for the spawn's equip; any other macro is left to run,
    /// and a respawn naming no minion notes nothing.
    #[test]
    fn a_yes_asking_the_portal_to_respawn_him_is_answered_and_noted() {
        let handles = HashMap::new();
        let mut world = ScriptWorld::new(&Files::default(), &handles, headless_objects(&handles));
        let him = Value::Entity(0x70);
        assert!(!answer_respawn(
            &mut world,
            "Portal - Exit Object",
            &[("respawn minion", him)]
        ));
        assert!(world.hat_respawns.is_empty());
        assert!(answer_respawn(
            &mut world,
            RESPAWN,
            &[("respawn minion", him)]
        ));
        assert!(answer_respawn(
            &mut world,
            &RESPAWN.to_ascii_lowercase(),
            &[("respawn minion", Value::Null)]
        ));
        assert_eq!(world.hat_respawns, vec![him]);
        assert!(
            crate::scripts::smash_config(Mode::Play)
                .answered
                .iter()
                .any(|m| m == RESPAWN),
            "the TV's run answers it"
        );
    }

    /// A chest's and hat box's script wait for the save, by their file; any
    /// other, a script merely ending alike among them, and a clone don't.
    #[test]
    fn the_chests_and_hat_boxes_wait_for_the_save() {
        let placed = |script: &str| Placed::named(FILE, "it", Some(script), 4);
        let actor = || {
            let mut a = Actor::blank();
            a.obj = Some(FILE);
            a
        };
        for (script, waits) in [
            (CHEST, true),
            (HAT, true),
            ("C:/l/Not_A_Chest.ai", false),
            ("C:/l/Chest_Lock.ai", false),
            ("C:/l/Scale.ai", false),
        ] {
            let templates = HashMap::from([(FILE, placed(script))]);
            assert_eq!(waits_for_the_save(&templates, &actor()), waits, "{script}");
        }
        let templates = HashMap::from([(FILE, placed(CHEST))]);
        assert!(!waits_for_the_save(&templates, &Actor::blank()), "a clone");
    }

    /// A chest draws as the hub's people do; a hat box is a static prop and
    /// its locks are clones.
    #[test]
    fn a_chest_alone_is_treasure_the_tv_draws_unwalked() {
        assert!(is_treasure(CHEST));
        assert!(!is_treasure(HAT));
        assert!(!is_treasure("C:/l/Chest_Lock.ai"));
        assert!(!is_treasure("C:/l/Not_A_Chest.ai"));
    }

    /// Every level's listing runs them, past the TV's own listing's other
    /// scripts: what's asked here stays on the run however it's built.
    #[test]
    fn the_listing_runs_them_on_every_level() {
        let c = crate::scripts::smash_config(Mode::Play);
        for s in CHEST_SCRIPTS
            .iter()
            .chain(&HAT_SCRIPTS)
            .chain(&LEGENDARY_SCRIPTS)
            .chain(&crate::scripts::ELEMENTAL_SCRIPTS)
        {
            let path = format!("C:/tfb/Content/Levels/Includes/x{s}");
            assert!(c.whitelist.lists("a placement", &path), "{s}");
        }
    }

    /// openspec AS.151: a legendary treasure waits for the save as a chest
    /// does, its STARTUP taking a collected one off.
    #[test]
    fn a_legendary_treasure_waits_for_the_save() {
        const TREASURE: &str = "C:/tfb/Content/Levels/Includes/Loot_Specials/Loot_Specials.ai";
        let placed = Placed::named(FILE, "it", Some(TREASURE), 4);
        let mut actor = Actor::blank();
        actor.obj = Some(FILE);
        let templates = HashMap::from([(FILE, placed)]);
        assert!(waits_for_the_save(&templates, &actor));
    }
}
