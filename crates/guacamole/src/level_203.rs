//! Level 203's start (openspec AS.704 to AS.706), as [`crate::level_208`]
//! lists 208's: what of the level's own scripts its way needs, by placement
//! name. Its intro (on `scripts::INTROS`, AS.703) lands him by pod on the
//! start platform; from there:
//! - **The Molekin** (`molekin_at_start`) puts on its hat (a `miner_hat`
//!   clone on its node), idles and talks to a player in reach on the talk
//!   button; unkillable, never in the way.
//! - **The crushers** (`203_Crusher_begining_a`, `_b`) over the way down:
//!   their control (`_TRIGGER_crushers_begining`, woken at the start)
//!   flags each to start every 7 s; each drops and lifts on its own timings,
//!   lays its damage zone (a `DamageZone` clone) while a player is within
//!   70 ft, and a player in it is hurt, knocked back and put back at the
//!   level's reset point. The control's start also takes off the later
//!   stretches' crushers, blocks and props by set (`crushers_ALPHA` and the
//!   rest), as the original does at the level's start; their own triggers,
//!   off the listing, would bring them back.
//! - **The conveyors** (`new_conveyor` to `new_conveyor(3)`) give the
//!   mover update a directional force over their box while a player is on
//!   one, carrying him down toward the yard.
//! - **The reset points**: `set_reset_point_to_1` sets the level's current
//!   reset point at the start, `reset_point_ON_1` and `_2` move it as he
//!   passes, the `OFF` pair clear it.
//! - **The introduction teleporter** (`TeleporterStart_introduction` to
//!   `TeleporterEnd_introduction`, 201's `Teleporter.ai` family with its
//!   helper): past Setup_001's gate the next two conveyors lead onto it,
//!   and it carries him to the lower walkway, the only way on.
//!
//! Setup_001's fight before the gate is [`WAY`]; the lower walkway past the
//! teleporter to its gate is [`WALKWAY`] and Setup_002's fight there
//! [`WAY_2`] (openspec AS.765); past that gate to the second conveyor
//! block's button is [`LOWER`], with Setup_003's fight [`WAY_3`] at the
//! second gate and Setup_004's [`WAY_4`] on the lower floor (AS.992); past
//! the second block to Setup_008's gate is [`MID`], with Setup_006's fight
//! [`WAY_6`] on the floor under the middle deck, Setup_007's [`WAY_7`] on the
//! deck and Setup_008's [`WAY_8`] past the middle crushers (AS.1233); past
//! Setup_008's gate over the top crushers, the stairs pad and the snake
//! blocks to the top-mid trigger is [`TOP`], with Setup_009's Chompies
//! [`WAY_9`] at the stairs (AS.1540); past it by the ledge's pad and the
//! middle moving blocks up to the top-high trigger and down to the control
//! room's door is [`TOP_MID`] (AS.1660); behind the control room's lock (a
//! lock puzzle the TV doesn't have, AS.1661) the room's button, Setup_010's
//! fight [`WAY_10`] with [`TOP_FIGHT_PARTS`], the final moving blocks up to
//! the apex and the boss floor's trigger are [`TOP_HIGH`] (AS.1662); the
//! drill boss that trigger starts is [`BOSS`] (AS.1663), its first phase's
//! parts [`BOSS_FIRST`] (AS.1664), its second's [`BOSS_SECOND`] (AS.1665),
//! its third's and its end [`BOSS_THIRD`] (AS.1666).

/// The archive the story reaches after 202.
pub const LEVEL: &str = "level_203_the_machine";

/// The start area's placements and the introduction teleporter, by name,
/// listed and never walked (openspec AS.704, AS.706): only what runs a
/// script, since a listing picks whose scripts run (the hat, chains and
/// damage zones they clone are templates with none).
pub const START: [&str; 16] = [
    "molekin_at_start",
    "_TRIGGER_crushers_begining",
    "203_Crusher_begining_a",
    "203_Crusher_begining_b",
    "new_conveyor",
    "new_conveyor(1)",
    "new_conveyor(2)",
    "new_conveyor(3)",
    "set_reset_point_to_1",
    "reset_point_ON_1",
    "reset_point_ON_2",
    "reset_point_OFF_1",
    "reset_point_OFF_2",
    "TeleporterStart_introduction",
    "TeleporterEnd_introduction",
    "TeleporterHelper",
];

/// [`START`] on 203 alone, with [`FIRST_FIGHT_PARTS`], [`WALKWAY`],
/// [`SECOND_FIGHT_PARTS`], [`LOWER`], [`THIRD_FIGHT_PARTS`], [`MID`],
/// [`MID_FIGHT_PARTS`], [`TOP`], [`TOP_MID`], [`TOP_HIGH`],
/// [`TOP_FIGHT_PARTS`], [`BOSS`], [`BOSS_FIRST`], [`BOSS_SECOND`] and
/// [`BOSS_THIRD`].
pub fn start(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    START
        .iter()
        .chain(&FIRST_FIGHT_PARTS)
        .chain(&WALKWAY)
        .chain(&SECOND_FIGHT_PARTS)
        .chain(&LOWER)
        .chain(&THIRD_FIGHT_PARTS)
        .chain(&MID)
        .chain(&MID_FIGHT_PARTS)
        .chain(&TOP)
        .chain(&TOP_MID)
        .chain(&TOP_HIGH)
        .chain(&TOP_FIGHT_PARTS)
        .chain(&BOSS)
        .chain(&BOSS_FIRST)
        .chain(&BOSS_SECOND)
        .chain(&BOSS_THIRD)
        .copied()
        .filter(move |_| on)
}

/// What Setup_001's fight runs that isn't a creature (openspec AS.766,
/// AS.787): the Chompy pipe by the first gate, whose trigger and launch
/// both run inside its `wait for trigger` as the controller hands it each
/// Chompy (so the behaviour's name never changes) and which makes its two
/// flame clones at its node at each launch; and the riveter Troll's
/// bullet, a clone that runs under its template's name, whose STARTUP
/// spins it and hangs its glow clone on it (off the listing it flew,
/// hit and was taken off by the scripts' projectile manager all the same,
/// undrawn of either).
pub const FIRST_FIGHT_PARTS: [&str; 2] = ["GasJet_Pipe(13)", "Troll_BFG_Bullet"];

/// The lower walkway from the introduction teleporter's end to its gate
/// (openspec AS.765), what runs a script, in the order he meets it: the
/// teleporter's start pad brings the lower crushers back
/// (`trigger_lower_crushers`, a reset of the set the start area's control
/// took off); by the end pad the start area's sets are taken off
/// (`_KILL_start_stuff`); the Molekin by the first crusher talks on the
/// talk button; the reset point before the gate (`reset_point_ON_3`) and
/// past it (`reset_point_OFF_3`); Setup_002's Chompy pipe ([`WAY_2`]'s
/// fight); the two crushers over the conveyor past the gate and that
/// conveyor. The gate (`enemy_gate_lower_conveyor_01`) is on the generic
/// listing.
pub const WALKWAY: [&str; 9] = [
    "trigger_lower_crushers",
    "_KILL_start_stuff",
    "molekin_first_crusher",
    "reset_point_ON_3",
    "GasJet_Pipe(14)",
    "203_Crusher_lower_a",
    "203_Crusher_lower_b",
    "new_conveyor(4)",
    "reset_point_OFF_3",
];

/// What [`WAY_2`]'s lobber makes that runs a script (openspec AS.1001): its
/// sticky bomb, a clone that runs under its template's name. A bomb that
/// meets a hero spawns one stuck to him (the projectile manager's
/// `PandoranLobber - Proj - Stick to something`), which blows up on its
/// timer, hurting him and whoever stands within 10 ft by the lobber's own
/// damage, unless he shakes it off by the gesture its manager prompts, when
/// it's thrown back at a foe in front of him. Off the listing it stayed
/// inert: every bomb that met him stuck, and none ever hurt him.
pub const SECOND_FIGHT_PARTS: [&str; 1] = ["PandoranLobber_BombSticky"];

/// Past the lower gate to the second conveyor block's button (openspec
/// AS.992), what runs a script, in the order he meets it. Up the conveyor
/// under the lower crushers to a platform whose way on the first conveyor
/// block and its handrail hold; west of it he drops onto the lobber's ledge
/// and its floor button (`button_first_conveyor_block`), which pans to the
/// block and slides both down; back up by the trench and the walkway, down
/// the ramp west (its trigger starts crushers c and d, a hero one comes down
/// on hurt and put back at the reset point he last passed), under crusher c,
/// up the next conveyor and under crusher d, into Setup_003's yard
/// ([`WAY_3`]) and through its gate; down the conveyor to the lower floor,
/// where the flamethrower's reveal plays (`IGC_Flamethrower`) and Setup_004
/// ([`WAY_4`]) sends its Chompies out of pipes (8) and (9); with all gone
/// the jump pad's activator shows and wakes the pad up to the shelf of the
/// second conveyor block's button. The tethers set the co-op camera's
/// reach; the backup pad by the teleporter's end leads back up to the shelf
/// once the yard's trigger wakes it.
pub const LOWER: [&str; 35] = [
    "tether_new_values_ON",
    "new_conveyor(5)",
    "button_first_conveyor_block",
    "drill_block_conveyor_blocker_a",
    "drill_block_small_handrail_a",
    "new_conveyor(6)",
    "new_conveyor(7)",
    "trigger_lower_crushers_no_reset_00",
    "reset_point_ON_4",
    "tether_defaut_values(1)",
    "203_Crusher_lower_c",
    "new_conveyor(9)",
    "reset_point_OFF_4",
    "reset_point_ON_5",
    "trigger_lower_crushers_no_reset_01",
    "new_conveyor(10)",
    "203_Crusher_lower_d",
    "reset_point_OFF_5",
    "reset_point_OFF_4(1)",
    "spawn_jumppad_button_backup",
    "PvP_JumpPad_button_backup",
    "trigger_enemy_gate_second_blocker_b_BACK",
    "new_conveyor(14)",
    "IGC_Flamethrower",
    "GasJet_Pipe(8)",
    "GasJet_Pipe(9)",
    "_Jumpad_Activator_lower_transition",
    "PvP_JumpPad_start_moving_stairs",
    "tether_defaut_values",
    "set_reset_point_to_2",
    "remove_backtrack_buttonskip",
    "trigger_lower_crushers_no_reset_02",
    "button_second_conveyor_block",
    "drill_block_conveyor_blocker_b",
    "drill_block_small_handrail_b",
];

/// What [`WAY_3`]'s shield swarmers make that runs a script (openspec
/// AS.992): each one's shield, a clone that runs under its template's name
/// and keeps a cover point 12 ft behind its shielder. While it's up a hit
/// from within the swarmer's front half (`Shield Block`) does nothing and a
/// projectile from there is turned back (`Shield Deflect Projectile`); the
/// swarmer plants it to attack (`shield down`), when a hit lands.
pub const THIRD_FIGHT_PARTS: [&str; 1] = ["shield_swarmer_shield"];

/// Setup_003's fight at the second gate (openspec AS.992): its first
/// trigger, at the yard's south end, wakes the four shield swarmers, and the
/// two lobbers walk their intro paths in; with all six gone the gate
/// `enemy_gate_second_blocker_b` (on the generic listing) lowers its spikes.
pub const WAY_3: crate::scripts::Encounter = crate::scripts::Encounter {
    level: LEVEL,
    placements: &[
        "Setup_003_Controller",
        "Enemy_PandoranLobber(2)",
        "Enemy_PandoranLobber(3)",
        "Enemy_Shield_Swarmer(1)",
        "Enemy_Shield_Swarmer(2)",
        "Enemy_Shield_Swarmer(3)",
        "Enemy_Shield_Swarmer(4)",
    ],
    clones: &[],
    steered: &[],
};

/// Setup_004's fight on the lower floor (openspec AS.992): the reveal scene
/// walks the flamethrower down from the teleporter's end and hands it the
/// fight; the controller sends 14 Fire Chompies out of pipes (8) and (9) in
/// three sets, each pipe throwing along its own facing into the floor; with
/// the flamethrower and all 14 gone the jump pad's activator wakes.
pub const WAY_4: crate::scripts::Encounter = crate::scripts::Encounter {
    level: LEVEL,
    placements: &[
        "Setup_004_Controller",
        "_Enemy_Flamethrower(1)",
        "Enemy_Chompy_Fire(62)",
        "Enemy_Chompy_Fire(63)",
        "Enemy_Chompy_Fire(64)",
        "Enemy_Chompy_Fire(65)",
        "Enemy_Chompy_Fire(24)",
        "Enemy_Chompy_Fire(25)",
        "Enemy_Chompy_Fire(26)",
        "Enemy_Chompy_Fire(27)",
        "Enemy_Chompy_Fire(28)",
        "Enemy_Chompy_Fire(29)",
        "Enemy_Chompy_Fire(58)",
        "Enemy_Chompy_Fire(59)",
        "Enemy_Chompy_Fire(60)",
        "Enemy_Chompy_Fire(61)",
    ],
    clones: &[],
    steered: &[],
};

/// Past the second conveyor block to Setup_008's gate (openspec AS.1233),
/// what runs a script, in the order he meets it. South of crusher d's corner
/// through the lowered block, `Trigger_03_middle` brings back the middle
/// area's sets the level's start took off (the pad, the middle conveyors and
/// crushers' triggers); a conveyor under the fifth crusher (one coming down
/// on him hurts and puts him back at the reset point he last passed) and the
/// next down onto Setup_006's floor ([`WAY_6`]). By the pad the lower area's
/// clean-up (`Trigger_kill_02_lower_PLUS`, or its twin west) takes the
/// lower sets off. With Setup_006's foes gone the mid pad's activator pans to
/// it and wakes it, and it throws him up to the deck of Setup_007
/// ([`WAY_7`]), whose end lowers `enemy_gate_mid_01` (on the generic
/// listing). Past it the first trigger brings the five middle crushers back
/// and the second starts them; the conveyors carry him south under them to
/// Setup_008 ([`WAY_8`]), whose end lowers `enemy_gate_mid_02`; past that
/// gate the back-track trigger takes the first gate off for its back one.
pub const MID: [&str; 28] = [
    "reset_point_OFF_5",
    "Trigger_03_middle",
    "reset_point_ON_6",
    "new_conveyor(11)",
    "203_Crusher_lower_e",
    "reset_point_OFF_6",
    "new_conveyor(12)",
    "GasJet_Pipe(7)",
    "GasJet_Pipe(10)",
    "Trigger_kill_02_lower_PLUS",
    "Trigger_kill_02_lower_PLUS(1)",
    "_Jumpad_Activator_mid_transition",
    "PvP_JumpPad_mid_transition",
    "Trigger_crushers_once",
    "Trigger_crushers_middle",
    "new_conveyor(15)",
    "new_conveyor(16)",
    "reset_point_ON_7",
    "203_Crusher_middle_a",
    "203_Crusher_middle_b",
    "reset_point_OFF_7",
    "reset_point_ON_8",
    "new_conveyor(17)",
    "203_Crusher_middle_c",
    "203_Crusher_middle_d",
    "203_Crusher_middle_e",
    "reset_point_OFF_8",
    "Trigger_back_track_gate",
];

/// Past Setup_008's gate to the top-mid trigger (openspec AS.1540), what
/// runs a script, in the order he meets it. All of it but the crushers comes
/// back with the middle area's sets (`Trigger_03_middle`, on [`MID`]); the
/// rest by its own triggers. Up the conveyor east, the first trigger brings
/// the seven top crushers back (`crushers_BETA`) and the second starts them
/// every 4.5 s; the back-track trigger wakes Setup_008's back gate. North
/// under crushers a-c, up the next conveyor and under d-g (one coming down on
/// him hurts and puts him back at the reset point he last passed); past them
/// `Trigger_reset_05_top_lower_b` brings back the top's lower sets (the
/// stairs pad, the snake blocks, the back-track triggers). At the stairs'
/// foot Setup_009 ([`WAY_9`]) sends its Chompies out of pipe (15) far west;
/// the stairs pad throws him along his facing up onto the alcove, where the
/// back-track trigger raises the last crushers' back gate behind him. West
/// off the alcove's lip the snake blocks slide in and out of the pit's edge,
/// one a second, and block d's pad (spawned on it) throws him over the gap;
/// past the last block `Trigger_06_top_mid` brings back the top-mid area's
/// sets. The alcove's own spike gate (`enemy_gate_aux_alcove`, on the
/// generic listing) holds him off `TeleporterStart(1)`, whose pair ends on
/// the boss floor by `enemy_gate_BOSS`: no script on this stretch opens it
/// (no `open_set`, no name, no gate registry), so the way on is the snake
/// (openspec AS.1542).
pub const TOP: [&str; 32] = [
    "new_conveyor(18)",
    "Trigger_crushers_beta_once",
    "Trigger_crushers_04",
    "reset_point_ON_9",
    "Trigger_mid_backtrack_PLUS",
    "203_Crusher_top_a",
    "203_Crusher_top_b",
    "203_Crusher_top_c",
    "new_conveyor(19)",
    "reset_point_OFF_9",
    "Trigger_reset_05_top_lower_a",
    "reset_point_ON_10",
    "203_Crusher_top_d",
    "203_Crusher_top_e",
    "203_Crusher_top_f",
    "203_Crusher_top_g",
    "Trigger_reset_05_top_lower_b",
    "reset_point_OFF_10",
    "GasJet_Pipe(15)",
    "PvP_JumpPad_top_stairs",
    "Trigger_enemy_gate_top_backtrack_PLUS",
    "Trigger_enemy_gate_top_backtrack_PLUS(1)",
    "drill_block_snake_block_a",
    "drill_block_snake_block_b",
    "drill_block_snake_block_c",
    "drill_block_snake_block_d",
    "PvP_JumpPad_snake_jump",
    "drill_block_snake_block_e",
    "drill_block_snake_block_f",
    "drill_block_snake_block_g",
    "drill_block_snake_block_h",
    "Trigger_06_top_mid",
];

/// Past the top-mid trigger to the control room's door (openspec AS.1660),
/// what runs a script, in the order he meets it. All of it comes back with
/// the top-mid sets (`Trigger_06_top_mid`, on [`TOP`]) or by its own trigger.
/// West along the ledge and north onto its pad, which throws him onto the
/// first middle moving block; each block slides out of the wall and holds,
/// a pad on its top (`PvP_JumpPad_two_a`, both blocks' clone) throwing him
/// on, the second onto the plateau, where `Trigger_07_top_high` brings back
/// the top-high sets (the control room's lock and door, the activator and
/// the final blocks' dummies, the boss floor's gate). North off the plateau
/// down the ramp (its conveyor carries a hero back up toward it) and east
/// down to Setup_010's floor, by the control room's door, which stays up
/// until the room's lock is solved (AS.1661).
pub const TOP_MID: [&str; 6] = [
    "PvP_JumpPad_on_to_middle_moving_blocks",
    "drill_block_middle_block_a",
    "drill_block_middle_block_b",
    "PvP_JumpPad_two_a",
    "Trigger_07_top_high",
    "new_conveyor(22)",
];

/// Behind the control room's lock to the boss floor (openspec AS.1662),
/// what runs a script, in the order he meets it. In the room's interior the
/// button pans to the final moving blocks, slides them out and lets
/// Setup_010 ([`WAY_10`]) start; coming back out he meets its trigger.
/// With its foes gone the activator on the plateau pans to the battle's
/// gate and wakes the pad to the final blocks, each block's pad
/// (`PvP_JumpPad_trip_1` to `_3`, clones) throwing him on up to the apex,
/// where the back trigger raises the back gates behind him and takes the
/// middle blocks off; down its ramp onto the boss floor (camera pop 11),
/// `TEMP_trigger_boss` wakes within 30 ft and calls the boss's start, then
/// waits on the boss being done to end the level. The boss
/// (`boss_drill_master`) is off the listing: its fight is AS.1663-1666.
/// The lock (`Lock_Template_control_room`) is off it too: its talk starts a
/// lock puzzle the TV doesn't have and leaves the hero stuck (AS.1661).
pub const TOP_HIGH: [&str; 17] = [
    "button_control_room",
    "pop_to_10_delay_1_(1)",
    "_manage_blocks_mid_02",
    "_Jumpad_Activator_top_moving_blocks",
    "PvP_JumpPad_ON_to_final_moving_blocks",
    "drill_block_final_block_a",
    "drill_block_final_block_b",
    "drill_block_final_block_c",
    "drill_block_final_block_a_dummy",
    "drill_block_final_block_b_dummy",
    "drill_block_final_block_c_dummy",
    "PvP_JumpPad_trip_1",
    "PvP_JumpPad_trip_2",
    "PvP_JumpPad_trip_3",
    "manage_control_area_BACK",
    "pop_to_11",
    "TEMP_trigger_boss",
];

/// The drill boss's start (openspec AS.1663), what runs a script: the
/// master (`203_drill_boss_master.ai`, a template `TEMP_trigger_boss`'s
/// start clones), its intro scene and the intro's effects controller.
/// The trigger's start puts both players on the arena's centre as it clones
/// the master, whose first tick brings up the intro, so the move lands
/// under the scene; the master raises its own gate behind him, takes the
/// top's sets off (the alcove's gate and teleporters with them, AS.1542)
/// and, the scene over, starts its first phase. Its health is the save's
/// difficulty's; each phase ends at a share of it.
pub const BOSS: [&str; 3] = [
    "boss_drill_master",
    "203_cs_p1_deffrom",
    "203_IntroFXs_Controller",
];

/// The drill boss's first phase and its change (openspec AS.1664), what
/// runs a script, each a clone the master makes. Each slam lands where its
/// reticle followed the nearer hero, 23.7 m out from the master, and the
/// drill sticks there: its damage dummy (with the attack-here icons over
/// it) hurts every foe within 20 ft as it lands, then passes a hero's hits
/// on it to the boss. While it's stuck the master's spawners let three Fire
/// Chompies out of the closets (`Enemy_Chompy_Fire`, the template's clones)
/// and a laser crosses the arena. Under 70% of its health the change's
/// scene, then the jump pads where the two covers stood. The throwable
/// dummy waits for a Giant's throw.
pub const BOSS_FIRST: [&str; 11] = [
    "203_phase1_damage_dummy",
    "203_attack_here_icon",
    "203_damage_dummy_throwable",
    "203_boss_enemy_spawner",
    "Enemy_Chompy_Fire",
    "boss_monster_closet_L",
    "boss_monster_closet_R",
    "203_laser_controller",
    "203_cs_p2_deffrom",
    "203_boss_jumppad_L",
    "203_boss_jumppad_R",
];

/// The drill boss's second phase (openspec AS.1665), what runs a script,
/// each a clone the master makes: the drill sweeps across the arena
/// (hurting a hero within 21 ft of it) and lies along one side, its three
/// damage dummies hung on its nodes 3-6 m up with the attack-here icons
/// over them, while the lasers cross and the closets let foes out; then the
/// other side. The fire receptacles along the arena's edge the master
/// lights and puts out. Under 40% of its health the third phase's scene.
/// The drill stays down through each window: its hit flinch is a random
/// network of additive clips, which leaves the loop laying it on the floor
/// playing (AS.1742).
pub const BOSS_SECOND: [&str; 19] = [
    "203_phase2_damage_dummyA",
    "203_phase2_damage_dummyB",
    "203_phase2_damage_dummyC",
    "203_fire_edge(0)",
    "203_fire_edge(1)",
    "203_fire_edge(2)",
    "203_fire_edge(3)",
    "203_fire_edge(4)",
    "203_fire_edge(5)",
    "203_fire_edge(6)",
    "203_fire_edge(7)",
    "203_fire_edge(8)",
    "203_fire_edge(9)",
    "203_fire_edge(10)",
    "203_fire_edge(11)",
    "203_fire_edge(12)",
    "203_fire_edge(13)",
    "203_fire_edge(14)",
    "203_cs_p3_deffrom",
];

/// The drill boss's third phase, its death and the level's end (openspec
/// AS.1666), what runs a script, each a clone the master makes: the whip
/// slams three places at once, each leaving a damage dummy on the floor
/// whose hits go to the boss, and the closets let Fire Chompies and a
/// shield swarmer out (`Enemy_Shield_Swarmer`, the template's clone). At
/// none of its health the death: its scene and the final fall's effects.
/// The boss's voice player (`203_karaoke_machine`) plays each phase's lines;
/// the master takes itself off only once the player's clones are gone, and
/// its going is what `TEMP_trigger_boss` waits on to end the level (to the
/// hub). Unlisted, the player stood and the level never ended.
pub const BOSS_THIRD: [&str; 7] = [
    "203_phase3_damage_dummyA",
    "203_phase3_damage_dummyB",
    "203_phase3_damage_dummyC",
    "Enemy_Shield_Swarmer",
    "203_cs_p4_deffrom",
    "203_FinalFallFXs_Controller",
    "203_karaoke_machine",
];

/// What [`WAY_10`] runs that isn't a creature (openspec AS.1662): the
/// Chompy pipes (11) and (12) its controller launches through, and the
/// crystal golem's shield crystals, a clone with a script of its own.
pub const TOP_FIGHT_PARTS: [&str; 3] = [
    "GasJet_Pipe(11)",
    "GasJet_Pipe(12)",
    "Crystal_Golem_shield_crystals",
];

/// Setup_010's fight on the control room's floor (openspec AS.1662): it
/// waits for the control room's button (its `stage`), then at its trigger
/// plays the crystal golem's reveal, raises the gate behind him and hands
/// the golem the fight; three sets of three Fire Chompies come out of pipes
/// (11), (12) and (11) by the golem's crystals; with all gone it cracks the
/// Giant's floor plate, lowers the gate and takes itself off, and the
/// activator wakes the final blocks' pad.
pub const WAY_10: crate::scripts::Encounter = crate::scripts::Encounter {
    level: LEVEL,
    placements: &[
        "Setup_010_Controller",
        "Enemy_Crystal_Golem(1)",
        "Enemy_Chompy_Fire(46)",
        "Enemy_Chompy_Fire(47)",
        "Enemy_Chompy_Fire(48)",
        "Enemy_Chompy_Fire(49)",
        "Enemy_Chompy_Fire(50)",
        "Enemy_Chompy_Fire(51)",
        "Enemy_Chompy_Fire(52)",
        "Enemy_Chompy_Fire(53)",
        "Enemy_Chompy_Fire(54)",
    ],
    clones: &[],
    steered: &[],
};

/// What [`WAY_7`]'s riveters make that runs a script (openspec AS.1233):
/// the mine a riveter drops when a foe comes within 17 ft and none of his is
/// out, a clone that runs under its template's name. Its fuse is 2 s; then
/// it hurts every creature within 22 ft not blocked from it and takes itself
/// off, giving its Troll his next. Off the listing it never blew, and its
/// Troll, his mine never handed back, dropped no other.
pub const MID_FIGHT_PARTS: [&str; 1] = ["Troll_BFG_Mine"];

/// Setup_006's fight on the floor under the middle deck (openspec AS.1233):
/// its first trigger, past the second block, wakes the two riveter Trolls;
/// its second, at the conveyor's foot, sends four sets of three Fire
/// Chompies out of pipes (7) and (10), each set once two or fewer of the last
/// stand; with all 14 gone the mid pad's activator wakes the pad.
pub const WAY_6: crate::scripts::Encounter = crate::scripts::Encounter {
    level: LEVEL,
    placements: &[
        "Setup_006_Controller",
        "Enemy_Troll_BFG(2)",
        "Enemy_Troll_BFG(3)",
        "Enemy_Chompy_Fire(30)",
        "Enemy_Chompy_Fire(31)",
        "Enemy_Chompy_Fire(32)",
        "Enemy_Chompy_Fire(33)",
        "Enemy_Chompy_Fire(34)",
        "Enemy_Chompy_Fire(35)",
        "Enemy_Chompy_Fire(36)",
        "Enemy_Chompy_Fire(37)",
        "Enemy_Chompy_Fire(38)",
        "Enemy_Chompy_Fire(39)",
        "Enemy_Chompy_Fire(44)",
        "Enemy_Chompy_Fire(45)",
    ],
    clones: &[],
    steered: &[],
};

/// Setup_007's fight on the middle deck (openspec AS.1233): its two lobbers
/// wake at once; its trigger sends the four riveter Trolls up onto the deck
/// one at a time along their intro paths, the next once one or none of them
/// stands; with all six gone `enemy_gate_mid_01` lowers its spikes.
pub const WAY_7: crate::scripts::Encounter = crate::scripts::Encounter {
    level: LEVEL,
    placements: &[
        "Setup_007_Controller",
        "Enemy_Troll_BFG(4)",
        "Enemy_Troll_BFG(5)",
        "Enemy_Troll_BFG(6)",
        "Enemy_Troll_BFG(7)",
        "Enemy_PandoranLobber(4)",
        "Enemy_PandoranLobber(5)",
    ],
    clones: &[],
    steered: &[],
};

/// Setup_008's fight past the middle crushers (openspec AS.1233): the
/// controller wakes the second flamethrower and three shield swarmers by its
/// own range and takes itself off; with all four gone `enemy_gate_mid_02`
/// lowers its spikes.
pub const WAY_8: crate::scripts::Encounter = crate::scripts::Encounter {
    level: LEVEL,
    placements: &[
        "Setup_008_Controller",
        "_Enemy_Flamethrower(2)",
        "Enemy_Shield_Swarmer(5)",
        "Enemy_Shield_Swarmer(6)",
        "Enemy_Shield_Swarmer(7)",
    ],
    clones: &[],
    steered: &[],
};

/// Setup_009's Chompies at the top stairs' foot (openspec AS.1540): at its
/// trigger the controller sends seven Fire Chompies out of pipe (15), far
/// west by the snake's end, one at a time ((11) twice: its seventh launch
/// names (11) again, so (69) of its set is never sent), wakes the four by the
/// snake's far end and takes itself off. Each lands on the y 27.3 floor and
/// runs east to him. No gate waits on it.
pub const WAY_9: crate::scripts::Encounter = crate::scripts::Encounter {
    level: LEVEL,
    placements: &[
        "Setup_009_Controller",
        "Enemy_Chompy_Fire(6)",
        "Enemy_Chompy_Fire(7)",
        "Enemy_Chompy_Fire(8)",
        "Enemy_Chompy_Fire(9)",
        "Enemy_Chompy_Fire(10)",
        "Enemy_Chompy_Fire(11)",
        "Enemy_Chompy_Fire(40)",
        "Enemy_Chompy_Fire(41)",
        "Enemy_Chompy_Fire(42)",
        "Enemy_Chompy_Fire(43)",
    ],
    clones: &[],
    steered: &[],
};

/// Setup_002's fight at the lower walkway's gate (openspec AS.765): its
/// controller wakes by its own range as he lands, sends three Fire
/// Chompies out of `GasJet_Pipe(14)`, wakes its lobber on the ledge past
/// the gate's side ramp and sends six more; with all ten gone it pans to
/// the gate and takes its opener off, which lowers the gate's spikes. The
/// lobber sees him only where its sight ray clears its ledge's lip
/// (`lifted-reference` on 203), and bombs him from there.
pub const WAY_2: crate::scripts::Encounter = crate::scripts::Encounter {
    level: LEVEL,
    placements: &[
        "Setup_002_Controller",
        "Enemy_PandoranLobber(1)",
        "Enemy_Chompy_Fire(70)",
        "Enemy_Chompy_Fire(71)",
        "Enemy_Chompy_Fire(72)",
        "Enemy_Chompy_Fire(18)",
        "Enemy_Chompy_Fire(19)",
        "Enemy_Chompy_Fire(20)",
        "Enemy_Chompy_Fire(21)",
        "Enemy_Chompy_Fire(22)",
        "Enemy_Chompy_Fire(23)",
    ],
    clones: &[],
    steered: &[],
};

/// The first fight, before the start area's gate (openspec AS.705), each
/// placement that runs a script (its trigger volume and the Troll's path are
/// data its controller reads). The riveter Troll (`S2_Enemy_TrollBFG.ai`:
/// his gun a `Troll_BF_Gun` clone, his shots `Troll_BFG_Bullet` clones on
/// the projectile system, AS.766) wakes by his own 250 ft range and stands
/// by the gate from the hand-over (his controller's taunts lost, AS.785);
/// once a player is in Setup_001's trigger (at the second conveyor's foot)
/// the controller moves him along his path and the three Fire Chompies in
/// the yard wake to the hero (each attaches to him and explodes); with all
/// three gone it launches five more one at a time by the Chompy pipe
/// (`GasJet_Pipe(13)`, listed in [`FIRST_FIGHT_PARTS`]), then takes itself
/// off. The gate
/// (`enemy_gate_start_area`, on the generic listing) lowers its spikes once
/// the yard's foes are gone.
pub const WAY: crate::scripts::Encounter = crate::scripts::Encounter {
    level: LEVEL,
    placements: &[
        "Setup_001_Controller",
        "Enemy_Troll_BFG(1)",
        "Enemy_Chompy_Fire(1)",
        "Enemy_Chompy_Fire(2)",
        "Enemy_Chompy_Fire(3)",
        "Enemy_Chompy_Fire(4)",
        "Enemy_Chompy_Fire(5)",
        "Enemy_Chompy_Fire(66)",
        "Enemy_Chompy_Fire(67)",
        "Enemy_Chompy_Fire(68)",
    ],
    clones: &[],
    steered: &[],
};


/// What Level 203 leaves off the list on purpose, each with its box
/// ([`crate::off_list`], openspec AV.1).
pub const OFF_LIST: &[crate::off_list::Excused] = &[
    crate::off_list::Excused {
        what: "Auric_203",
        why: "the shop template, read not run",
        owner: "AS.2411",
    },
    crate::off_list::Excused {
        what: "CardGame_Criggler",
        why: "the card game template, read not run",
        owner: "AS.364",
    },
    crate::off_list::Excused {
        what: "CutsceneHandler",
        why: "the cutscene manager, unread",
        owner: "AS.2411",
    },
    crate::off_list::Excused {
        what: "Lock_Template_control_room",
        why: "played with the lock feature",
        owner: "AS.1690",
    },
    crate::off_list::Excused {
        what: "Lock_Template_hidden_start",
        why: "a lock not played",
        owner: "AS.1695",
    },
    crate::off_list::Excused {
        what: "PvP_JumpPad_start_hidden",
        why: "a hidden jump pad the intro holds",
        owner: "AV.32",
    },
    crate::off_list::Excused {
        what: "Spyro_LevelInitializer",
        why: "the level initializer, unread",
        owner: "AS.2411",
    },
    crate::off_list::Excused {
        what: "Titan_Floor(Template)_203(1)",
        why: "a Titan floor a setup wakes",
        owner: "AV.32",
    },
    crate::off_list::Excused {
        what: "combat watcher 2 (setup 004)",
        why: "a sound watcher",
        owner: "AS.2409",
    },
    crate::off_list::Excused {
        what: "combat watcher 6 (setup 010)",
        why: "a sound watcher",
        owner: "AS.2409",
    },
    crate::off_list::Excused {
        what: "drill_block_big_block",
        why: "held by the intro, unread",
        owner: "AV.32",
    },
    crate::off_list::Excused {
        what: "gourd_01(10)",
        why: "a gourd",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "gourd_01(3)",
        why: "a gourd",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "gourd_01(5)",
        why: "a gourd",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "gourd_01(6)",
        why: "a gourd",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "gourd_01(9)",
        why: "a gourd",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "gourd_03(5)",
        why: "a gourd",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "molekin_inside_control_room_01",
        why: "a control room Mole",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "molekin_inside_control_room_02",
        why: "a control room Mole",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "molekin_outside_control_room_02",
        why: "a control room Mole",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "reset_point_ON_11",
        why: "a reset point off the listing, unread",
        owner: "AV.32",
    },
    crate::off_list::Excused {
        what: "reset_point_ON_12",
        why: "a reset point off the listing, unread",
        owner: "AV.32",
    },
    crate::off_list::Excused {
        what: "reset_point_ON_13",
        why: "a reset point off the listing, unread",
        owner: "AV.32",
    },
    crate::off_list::Excused {
        what: "reset_point_ON_15",
        why: "a reset point off the listing, unread",
        owner: "AV.32",
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripts::{Files, encounters, level_config};
    use guac_script::Mode;

    /// openspec AS.704, AS.706: the start area's placements and the
    /// introduction teleporter are on 203's listing and on no other level's.
    #[test]
    fn level_203s_start_area_is_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        let all: Vec<&str> = START
            .iter()
            .chain(&FIRST_FIGHT_PARTS)
            .chain(&WALKWAY)
            .chain(&SECOND_FIGHT_PARTS)
            .chain(&LOWER)
            .chain(&THIRD_FIGHT_PARTS)
            .chain(&MID)
            .chain(&MID_FIGHT_PARTS)
            .chain(&TOP)
            .chain(&TOP_MID)
            .chain(&TOP_HIGH)
            .chain(&TOP_FIGHT_PARTS)
            .chain(&BOSS)
            .chain(&BOSS_FIRST)
            .chain(&BOSS_SECOND)
            .chain(&BOSS_THIRD)
            .copied()
            .collect();
        assert_eq!(start(LEVEL).collect::<Vec<_>>(), all);
        for other in ["level_201", "level_205_piratecards", "level_208_ice"] {
            let off = level_config(Mode::Play, &files, 5, other);
            assert_eq!(start(other).count(), 0);
            for &name in &all {
                assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
                // 201, 205 and 208 place their own teleporter helpers by the
                // same name (208's since AS.1214, 205's since AS.1337).
                if name == "TeleporterHelper"
                    && ["level_201", "level_205_piratecards", "level_208_ice"].contains(&other)
                {
                    continue;
                }
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
        }
    }

    /// openspec AS.1001: the lobber's sticky bomb runs its own script on
    /// 203, by its template's name, and on no other level of these.
    #[test]
    fn level_203s_sticky_bomb_runs_its_script_there_alone() {
        let files = Files::default();
        const STICKY: &str = "C:/l/Enemy_PandoranLobber_Sticky.ai";
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert!(on.whitelist.lists("PandoranLobber_BombSticky", STICKY));
        for other in ["level_201", "level_205_piratecards", "level_208_ice"] {
            let off = level_config(Mode::Play, &files, 5, other);
            assert!(
                !off.whitelist.lists("PandoranLobber_BombSticky", STICKY),
                "{other}"
            );
        }
    }

    /// openspec AS.1233: the riveter's mine runs its own script on 203, by
    /// its template's name, and on no other level of these.
    #[test]
    fn level_203s_riveter_mine_runs_its_script_there_alone() {
        let files = Files::default();
        const MINE: &str = "C:/l/Enemy_Troll_BFG_Mine.ai";
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert!(on.whitelist.lists("Troll_BFG_Mine", MINE));
        for other in ["level_201", "level_205_piratecards", "level_208_ice"] {
            let off = level_config(Mode::Play, &files, 5, other);
            assert!(!off.whitelist.lists("Troll_BFG_Mine", MINE), "{other}");
        }
    }

    /// openspec AS.705: Setup_001's fight is 203's encounter, walked there
    /// alone.
    #[test]
    fn level_203s_first_fight_is_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(
            encounters(LEVEL).collect::<Vec<_>>(),
            vec![
                &WAY, &WAY_2, &WAY_3, &WAY_4, &WAY_6, &WAY_7, &WAY_8, &WAY_9, &WAY_10
            ]
        );
        for name in [WAY, WAY_2, WAY_3, WAY_4, WAY_6, WAY_7, WAY_8, WAY_9, WAY_10]
            .iter()
            .flat_map(|w| w.placements.iter().chain(w.clones))
        {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        for other in ["level_202", "level_208_ice"] {
            assert!(
                encounters(other).all(|e| {
                    ![WAY, WAY_2, WAY_3, WAY_4, WAY_6, WAY_7, WAY_8, WAY_9, WAY_10].contains(e)
                }),
                "{other}"
            );
            let off = level_config(Mode::Play, &files, 5, other);
            for name in [
                "Enemy_Troll_BFG(1)",
                "GasJet_Pipe(13)",
                "Enemy_PandoranLobber(1)",
                "Enemy_Shield_Swarmer(1)",
                "_Enemy_Flamethrower(1)",
                "Setup_006_Controller",
                "Enemy_Troll_BFG(4)",
                "_Enemy_Flamethrower(2)",
                "Setup_009_Controller",
                "203_Crusher_top_a",
                "drill_block_snake_block_a",
                "Trigger_07_top_high",
                "Setup_010_Controller",
                "Enemy_Crystal_Golem(1)",
                "TEMP_trigger_boss",
            ] {
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
        }
    }

    /// openspec AS.1661, AS.1663: the control room's lock stays off 203's
    /// listing (its talk starts a puzzle the TV doesn't have), and so does
    /// Auric's shop; the drill boss is on it, with the trigger that calls
    /// its start.
    #[test]
    fn level_203s_lock_stays_off_its_listing_and_the_boss_is_on() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert!(on.whitelist.lists("TEMP_trigger_boss", "C:/l/Unlisted.ai"));
        for name in ["Lock_Template_control_room", "Auric_203"] {
            assert!(!start(LEVEL).any(|n| n == name), "{name}");
            assert!(!on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        for name in BOSS
            .iter()
            .chain(&BOSS_FIRST)
            .chain(&BOSS_SECOND)
            .chain(&BOSS_THIRD)
        {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
    }
}
