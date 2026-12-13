//! Level 209 (openspec AS.1801, AS.1802, AS.1842, AS.1803), as [`crate::level_208`] lists
//! 208's: what of the level's own scripts it needs, by placement name.
//!
//! The level opens in a war machine and rides it up a dry canyon to its
//! first area; on foot the canyon floor is closed. Each part runs by its
//! own script:
//! - **The level's controller** (`Level_Controller`, Level_025's
//!   `LavaWalk_Controller.ai`). At its start it picks the restart point; on
//!   a fresh start it wakes the opening's controller. Every tick it drives
//!   the war machine's HUD for whichever machine is `Active_Robot`: its
//!   power meter, its loot counter, the hint lines.
//! - **The opening** (`OpeningIGC_Controller`, on [`crate::scripts::INTROS`]
//!   and held for the hero like every intro, and `IGC_Robot`). The scene
//!   flies a war machine in on its rockets, lands it in the canyon, sets
//!   both players at `_Init_Temp`'s two waypoints and hangs them on its
//!   nodes 1 and 2, pans to the far end of the level and to the first area
//!   and hands back; its controller then resets the flying machine and
//!   takes itself off. Its start had already woken the first war machine.
//! - **The first ride** (`PandoranWarMachine_Base(1)`,
//!   `Pandoran_War_Machine_Script.ai`). It builds its torso, arms, fist box,
//!   aim mark and firing point on itself and takes the players in as a
//!   turret of the war machine's type: they ride hidden on its torso, under
//!   designer control and unhurt. Its turret's calibration waits for the
//!   pointer on the circle (the left stick, as level 214's turrets'); then
//!   it walks its 13 waypoints by itself, the right stick turning (x) and
//!   tilting (y) its torso and the camera behind it, the bottom face
//!   firing the common turret's shots, the left face or R2 punching, the
//!   right face, L2 or R1 its shockwave once its power is 50 or more.
//!   Losing its
//!   health resets it to its own start with the players still in it. At
//!   its path's end it takes itself off and its shutdown sets each player
//!   down on foot at the exit point
//!   nearest, `_Init_Temp(1)` in the first area.
//! - **Its foes** ([`RIDE_1_FOES`]): the copters over the canyon, two that
//!   hover and shoot at the machine until shot down and two that fly past.
//! - **Its ledges** ([`RIDE_1_LEDGES`], openspec AS.1842). The platforms
//!   on the canyon's ledges (`PWM_Platform.ai`) each carry a turret that
//!   shoots at the machine (800 hp) or a runner (`209_RunAround.ai`, 6 hp,
//!   on the machine's targets); one the machine walks within 50 ft of, or
//!   its fist or shockwave meets, collapses in pieces, shelling what stood
//!   on it, and some launch small copters as it nears. The two generators
//!   (`209_RobotGenerator.ai`) stand among them as platforms; one
//!   collapsing dies in an electric burst and fills the machine's power to
//!   100. The arches and tunnels (`209_Arch.ai`, `209_tunnel.ai`) break
//!   where the fist meets them, throwing their pieces. Each kill, collapse
//!   and break adds to the ride's loot count. The shockwave
//!   (`SmartBombActor`, 50 power) is a sphere grown out of the torso that
//!   kills the small copters, breaks the platforms, arches and tunnels,
//!   destroys the copters' shots and shells the runners it meets.

//! - **The first area on foot** ([`AREA_1`], [`WAY`], openspec AS.1803).
//!   The area's controller (`AreaSetup_1_First`, `209_AreaSetup_1.ai`) stands
//!   at the set-down and wakes as he lands: seeing the first machine gone it
//!   sets the area's gates asleep, sets his restart spot there and plays the
//!   arrival (`209_FirstDamArrival`: a war machine prop lands by the dam,
//!   both players ride it and jump down to `_Init_Temp(1)`'s waypoints),
//!   then lets the gates be and opens Setup_001. Setup_001's controller,
//!   with a player within 125 ft of its lobber, plays the lobber's intro,
//!   walks it along its path and sets it and five Chompies on him; with
//!   all six beaten it takes itself off. Past it the way south stands
//!   behind a timer door ([`DOOR_1`], openspec AS.1890, AS.1964): its two
//!   eyes shut to his attacks, both within one 6 s countdown sink it for
//!   another, a kid's run from the ledge to the floor (each eye shot from
//!   8-12 m) takes 160-265 steps of its 360. Past it the waggle coil
//!   ([`COIL`], AS.1962) starts the first fence hopping. The controller
//!   also waits on the area's lock
//!   (`Lock_Template_2`): won, it opens the dam and wakes the second
//!   machine.

use crate::scripts::Encounter;

/// The archive the story reaches after 208 (openspec AS.1800).
pub const LEVEL: &str = "level_209_giantrobot";

/// The level's controller and the opening's flying machine, by name; the
/// opening's controller is the level's intro ([`crate::scripts::INTROS`]).
pub const OPENING: [&str; 2] = ["Level_Controller", "IGC_Robot"];

/// [`OPENING`] on 209 alone: `Level_Controller` names another level's own.
pub fn opening(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    OPENING.iter().copied().filter(move |_| on)
}

/// The first war machine, and the templates it and its foes clone (a clone
/// runs under its template's name): the copters' shot (`Projectile_Automaton`),
/// the small copters one launches (`Pandoran_Copter_Spawn`) and their
/// rotors (`Enemy_CopterRotor`), and the AI's prop the level's controller
/// spawns at its start (`AI_Prop`).
pub const RIDE_1: [&str; 5] = [
    "PandoranWarMachine_Base(1)",
    "Projectile_Automaton",
    "Pandoran_Copter_Spawn",
    "Enemy_CopterRotor",
    "AI_Prop",
];

/// The first ride's copters: (13) and (15) hover and shoot at the machine
/// within 450 ft until shot down; (14) and (1) take off as it passes and
/// fly their paths off.
pub const RIDE_1_FOES: [&str; 4] = [
    "Enemy_Copter(13)",
    "Enemy_Copter(14)",
    "Enemy_Copter(15)",
    "Enemy_Copter(1)",
];

/// The first ride's ledges along the canyon (openspec AS.1842), by name:
/// the platforms, the runners on them, the two generators, the arches and
/// tunnels, and the copter launchers some platforms wake; then the
/// templates they clone (a clone runs under its template's name): the
/// shockwave, the platforms' turrets and the parts a beaten one throws,
/// the platforms' collapsing pieces, the arches' and tunnels' pieces and
/// supports, and the generators' parts.
pub const RIDE_1_LEDGES: [&str; 60] = [
    "Platform_Bridge(1)",
    "Platform_Bridge(2)",
    "Platform_Round(1)",
    "Platform_Round(20)",
    "Platform_Automaton03",
    "Platform_Automaton03(1)",
    "Platform_Automaton03(2)",
    "Platform_Automaton04",
    "PandoranGrunt_PWM",
    "PandoranGrunt_PWM(1)",
    "PandoranGruntSimple_PWM",
    "Energizer(1)",
    "Energizer(2)",
    "Arch_template(1)",
    "Arch_template(2)",
    "Arch_template(3)",
    "Arch_template(4)",
    "Tunnel_01",
    "Tunnel_01(1)",
    "Tunnel_01(2)",
    "CopterSetup_01",
    "CopterSetup_02",
    "CopterSetup_02a",
    "CopterSetup_03",
    "SmartBombActor",
    "Automaton_Turret",
    "Automaton_Head",
    "Automaton_Foot",
    "Automaton_Hand",
    "Automaton_Shingle",
    "Gear",
    "Nut",
    "Spring",
    "Platform_Piece01",
    "Platform_Piece02",
    "Platform_Piece03",
    "Platform_Piece04",
    "Platform_Piece05",
    "Platform_Piece06",
    "Platform_Piece07",
    "Platform_Piece08",
    "Platform_Piece09",
    "Platform_Piece10",
    "Platform_Piece11",
    "Platform_Piece12",
    "Platform_Round_Piece01",
    "Platform_Round_Piece02",
    "Platform_Round_Piece03",
    "Platform_Round_Piece04",
    "Arch_gem",
    "Arch_gemholder",
    "Arch_shelf",
    "Arch_top",
    "Support_Template",
    "Support_brace",
    "Support_shard",
    "Tunnel_shard",
    "Generator_Debris",
    "Generator_Top",
    "Cave_Damage_Controller",
];

/// The first area's controller, Setup_001's controller and the arrival's
/// props by name (openspec AS.1803), listed and never walked: the dam's
/// war machine prop (`209_DamRobot.ai`) and the templates the arrival
/// clones, its flying machine and the machine's body props.
pub const AREA_1: [&str; 6] = [
    "AreaSetup_1_First",
    "Setup_001_Controller",
    "Prop_CS_WarMachine_FirstDam",
    "PandoranWarMachine_DamArrivalIGC",
    "PandoranWarMachine_BodyProp",
    "PandoranWarMachine_BodyProp2",
];

/// [`AREA_1`] on 209 alone.
pub fn area_1(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    AREA_1.iter().copied().filter(move |_| on)
}

/// The first area's timer door on its way south (openspec AS.1890): the
/// door, its two eyes and the template its countdown clones. Hurt, an eye
/// shuts; both shut within the door's time (6 s, 0.05 s more a miss) open
/// it; the countdown run out, the shut eye opens again.
pub const DOOR_1: [&str; 4] = [
    "Timer_Door_Template(3)",
    "Timer_Eyeball_Template(10)",
    "Timer_Eyeball_Template(11)",
    "Timer_Object",
];

/// [`DOOR_1`] on 209 alone: `Timer_Object` names other levels' own.
pub fn door_1(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    DOOR_1.iter().copied().filter(move |_| on)
}

/// The waggle coil past the first timer door and the fence it starts
/// (openspec AS.1962): the coil (`Shake_Coil_Template(1)`,
/// `Shake_Coil_Activator_209.ai`) with the parts it clones, its camera hot
/// spot and its bolt; `FirstFenceStartup` (`209_ElectricFence_1.ai`), which
/// waits on the coil's `done`, pans to the generator and sets the first
/// fence's `go`; the fence (`ElectricFence`, `ElectricFence_Bouncy.ai`)
/// with its balls, electrode bases and wall blockers; the activation
/// controller by the coil. The coil's prompt (`UI_Controller_Prompt.ai`)
/// is every level's already ([`crate::scripts::BOMB_SCRIPTS`]): a kid
/// standing at the coil mashes the tap gesture (△) and it turns. Till then
/// the fence stands as one still wall across the corridor's east end
/// (x 129.4) that hurts on a touch; with `go` its three balls hop node to
/// node along the corridor and its two walls follow them as a V.
pub const COIL: [&str; 18] = [
    "Shake_Coil_Template(1)",
    "Ring_Template",
    "Coil_Top",
    "Coil_Template",
    "Coil_Target",
    "Coil_Top_Sphere",
    "Coil_Top_Sphere_CloseToCamera",
    "Lightning_Staff(2)",
    "GeneratorStarterBolt",
    "Hot_Spot_Camera_Waggle_1",
    "FirstFenceStartup",
    "ElectricFence",
    "ElectricFence_Ball",
    "ElectricFence_ElectrodeBase",
    "ElectricFence_WallActor",
    "FenceActivationController1(1)",
    "AI_FirstGenerator",
    "Cam_Rings",
];

/// [`COIL`] on 209 alone: the coil's parts name other levels' own.
pub fn coil(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    COIL.iter().copied().filter(move |_| on)
}

/// The way west past the coil to Setup_003 (openspec AS.1891), by name:
/// the scene's trigger by the spike gate (`IGC_Arkeyan_Near2_Trigger`,
/// `209_IGC_Arkeyan_Near_2`), the second fence (`ElectricFence(1)`, which
/// starts hopping by itself once a hero is within 40 ft of its first node),
/// the activation controllers that move the fences' and the gate's ranges
/// as he passes, and Setup_003's controller and trigger. The gate itself
/// (`Gate_Spikes.ai`) is every level's ([`crate::scripts::ROUTE_SCRIPTS`]):
/// it stands until its fight ([`WAY_2`]) is won.
pub const WAY_ON: [&str; 8] = [
    "IGC_Arkeyan_Near2_Trigger",
    "FenceActivationController1",
    "ElectricFence(1)",
    "FenceActivationController2",
    "FenceActivationController3",
    "FenceActivationController3(1)",
    "Setup_003_Controller",
    "Setup_003_Trigger(1)",
];

/// [`WAY_ON`] on 209 alone: the controllers' names are other levels' too.
pub fn way_on(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    WAY_ON.iter().copied().filter(move |_| on)
}

/// The spike gate's fight (openspec AS.1891), walked: the grunt the scene
/// wakes at the gate. Beaten, the gate lowers its spikes. (The runner by
/// the gate, `PandoranGrunt_PWM(7)`, isn't the fight's, AS.1987: the
/// opening's controller keeps it asleep with the scene's other props and
/// gives it back its own range, 0, after; nothing else wakes it.)
pub const WAY_2: Encounter = Encounter {
    level: LEVEL,
    placements: &["PandoranGrunt(1)"],
    clones: &[],
    steered: &[],
};

/// Setup_003's fight (openspec AS.1891), walked: its lobber, run along its
/// path once a hero is at the trigger, and two grunts. All beaten, the
/// controller takes its set off and wakes the jump pad by the yard.
pub const WAY_3: Encounter = Encounter {
    level: LEVEL,
    placements: &[
        "Enemy_PandoranLobber(2)",
        "PandoranGrunt(2)",
        "PandoranGrunt(3)",
    ],
    clones: &[],
    steered: &[],
};

/// The way to the key door's second key (openspec AS.1981), by name: the
/// jump pad Setup_003's end wakes by the yard (`PvP_JumpPad_Activator`,
/// `JumpPad_Activator.ai`, and `PvP_JumpPad_NORMAL(4)`, `PR_PvP_jumpPad.ai`:
/// id 3 throws 70° up at 100 along the way the hero faces, and he steers
/// onto the shelf north-west of it), and the second timer door on the
/// ledge the shelf's slope climbs to (`Timer_Door_Template(1)`) with its
/// four eyes: (1) on the yard floor by the pad, (2) on the shelf, (3) on
/// the slope, (4) on the ledge. Each eye shut restarts the door's 6 s
/// countdown, so a kid has 6 s a leg; all four shut sink it, and behind it
/// stand `Key Spawner(1)` and `Chest(2)` (listed on every level already).
/// The ledge's lip drops back to the yard floor beside the key door.
pub const KEY_LEDGE: [&str; 7] = [
    "PvP_JumpPad_Activator",
    "PvP_JumpPad_NORMAL(4)",
    "Timer_Door_Template(1)",
    "Timer_Eyeball_Template(1)",
    "Timer_Eyeball_Template(2)",
    "Timer_Eyeball_Template(3)",
    "Timer_Eyeball_Template(4)",
];

/// [`KEY_LEDGE`] on 209 alone: the pad's and the eyes' names are other
/// levels' own placements too.
pub fn key_ledge(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    KEY_LEDGE.iter().copied().filter(move |_| on)
}

/// The second key's ledge's Chompies (openspec AS.1981), walked: they stand
/// on the ledge before the second timer door and set on him as he climbs.
pub const KEY_LEDGE_FOES: Encounter = Encounter {
    level: LEVEL,
    placements: &["Enemy_Chompy(17)", "Enemy_Chompy(18)", "Enemy_Chompy(19)"],
    clones: &[],
    steered: &[],
};

/// The first area's foes, walked (openspec AS.1803): Setup_001's lobber and
/// its five Chompies (`Setup_001_Enemies`).
pub const WAY: Encounter = Encounter {
    level: LEVEL,
    placements: &[
        "Enemy_PandoranLobber(1)",
        "Enemy_Chompy(1)",
        "Enemy_Chompy(2)",
        "Enemy_Chompy(3)",
        "Enemy_Chompy(4)",
        "Enemy_Chompy(5)",
    ],
    clones: &[],
    steered: &[],
};

/// [`RIDE_1`], [`RIDE_1_FOES`] and [`RIDE_1_LEDGES`] on 209 alone.
pub fn ride_1(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    RIDE_1
        .iter()
        .chain(&RIDE_1_FOES)
        .chain(&RIDE_1_LEDGES)
        .copied()
        .filter(move |_| on)
}

/// The second war machine (openspec AS.1844), woken by the first lock's
/// win: the dam's scene (`209_FirstDamOpened`) ends hanging him on it, and
/// it runs the first ride's script, its own name picking its canyon set
/// (`Segment_2`). Calibrated by the left stick, it walks its 20 points from
/// the first dam east, south and west to the second area, where its
/// shutdown sets him down at the exit point nearest, `_Init_Temp(2)`. Lost,
/// it rides again from its own start with him in it and its set reset.
pub const RIDE_2: [&str; 1] = ["PandoranWarMachine_Base(2)"];

/// The second ride's copters (`209_EnemyCopter.ai`), in `Segment_2`: four
/// hover or fly past and shoot at the machine. (`Enemy_Copter(4)` is in the
/// set too but never placed, its activity state 5.)
pub const RIDE_2_FOES: [&str; 4] = [
    "Enemy_Copter(3)",
    "Enemy_Copter(5)",
    "Enemy_Copter(6)",
    "Enemy_Copter(7)",
];

/// The second ride's ledges, the rest of `Segment_2` with a script: the
/// platforms with their turrets or runners, the runners, the two
/// generators, the arches and the tunnels (`Timer_Door_Template(5)` is a
/// tunnel by its script). The templates they clone are [`RIDE_1_LEDGES`]'.
pub const RIDE_2_LEDGES: [&str; 38] = [
    "Platform_Bridge",
    "Platform_Bridge(3)",
    "Platform_Bridge(4)",
    "Platform_Round",
    "Platform_Round(2)",
    "Platform_Round(3)",
    "Platform_Round(4)",
    "Platform_Round(5)",
    "Platform_Round(8)",
    "Platform_Round(9)",
    "Platform_Round(21)",
    "Platform_Automaton01(1)",
    "Platform_Automaton01(2)",
    "Platform_Automaton01(3)",
    "Platform_Automaton01(4)",
    "Platform_Automaton01(5)",
    "Platform_Automaton01(6)",
    "Platform_Automaton01(7)",
    "Platform_Automaton01(8)",
    "PandoranGrunt_PWM(2)",
    "PandoranGrunt_PWM(3)",
    "PandoranGrunt_PWM(4)",
    "PandoranGrunt_PWM(5)",
    "Energizer(3)",
    "Energizer(6)",
    "Arch_template(5)",
    "Arch_template(6)",
    "Arch_template(7)",
    "Arch_template(8)",
    "Arch_template(9)",
    "Arch_template(10)",
    "Arch_template(11)",
    "Arch_template(12)",
    "Tunnel_01(3)",
    "Tunnel_01(4)",
    "Tunnel_01(5)",
    "Tunnel_01(6)",
    "Timer_Door_Template(5)",
];

/// The second ride's boss (openspec AS.1845), an enemy war machine
/// (`PWM_Boss.ai`) in `Segment_2`: it wakes as the riding machine comes within
/// 1075 ft, walks out and waits; the level's controller names it `EnemyRobot`
/// once the second machine is within 425 ft (with the punch lesson), and only
/// then it fights. Unlisted, ride 2 rode past it.
pub const RIDE_2_BOSS: [&str; 1] = ["EndWarMachine(4)"];

/// [`RIDE_2`], [`RIDE_2_FOES`], [`RIDE_2_LEDGES`] and [`RIDE_2_BOSS`] on 209
/// alone.
pub fn ride_2(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    RIDE_2
        .iter()
        .chain(&RIDE_2_FOES)
        .chain(&RIDE_2_LEDGES)
        .chain(&RIDE_2_BOSS)
        .copied()
        .filter(move |_| on)
}

/// The templates an enemy war machine clones (openspec AS.1845): the mark
/// over it while its wind-up is open (`Attack_Indicator`,
/// `209_AttackIndicatorScript.ai`) and the automaton its death throws out
/// (`Automaton_Template`, `Automaton.ai`).
pub const BOSS_PARTS: [&str; 2] = ["Attack_Indicator", "Automaton_Template"];

/// The third war machine (openspec AS.1845), woken by the second area's
/// controller once the second lock is won and the second dam's scene is
/// over; its STARTUP takes him in. It runs the first ride's script, its own
/// name picking its canyon set (`Segment_3`), and walks its 15 points from
/// the second dam west to the vault, where its shutdown sets him down at the
/// exit point nearest, `_Init_Temp(3)`. On the way the level's controller
/// names its two bosses `EnemyRobot` in turn, (3) then (2), each once it has
/// woken; while one is named the torso turns to it, and it fights: each
/// punch it winds up opens it to his fist for a moment (3,500 a punch that
/// lands then, three a boss), a wind-up he leaves lands on the machine for
/// the same. Lost, it rides again from its own start with its set reset, the
/// bosses whole again.
pub const RIDE_3: [&str; 1] = ["PandoranWarMachine_Base(3)"];

/// The third ride's foes in `Segment_3`: its copters (`209_EnemyCopter.ai`)
/// and its two bosses (`PWM_Boss.ai`).
pub const RIDE_3_FOES: [&str; 9] = [
    "Enemy_Copter(2)",
    "Enemy_Copter(8)",
    "Enemy_Copter(9)",
    "Enemy_Copter(10)",
    "Enemy_Copter(11)",
    "Enemy_Copter(12)",
    "Enemy_Copter(16)",
    "EndWarMachine(3)",
    "EndWarMachine(2)",
];

/// The third ride's ledges, the rest of `Segment_3` with a script: the
/// platforms, the generators, the arches and the tunnel (`Energizer(9)` and
/// `Platform_Round(15)` are in the set but never placed). The templates they
/// clone are [`RIDE_1_LEDGES`]'.
pub const RIDE_3_LEDGES: [&str; 17] = [
    "Platform_Bridge(5)",
    "Platform_Round(6)",
    "Platform_Round(11)",
    "Platform_Round(12)",
    "Platform_Round(13)",
    "Platform_Round(14)",
    "Platform_Round(15)",
    "Platform_Round(16)",
    "Platform_Round(17)",
    "Platform_Round(18)",
    "Platform_Round(19)",
    "Energizer(7)",
    "Energizer(9)",
    "Energizer(10)",
    "Arch_template(13)",
    "Arch_template(14)",
    "Tunnel_01(7)",
];

/// [`BOSS_PARTS`], [`RIDE_3`], [`RIDE_3_FOES`] and [`RIDE_3_LEDGES`] on 209
/// alone.
pub fn ride_3(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    BOSS_PARTS
        .iter()
        .chain(&RIDE_3)
        .chain(&RIDE_3_FOES)
        .chain(&RIDE_3_LEDGES)
        .copied()
        .filter(move |_| on)
}

/// The second area's controller and its arrival's war machine prop
/// (openspec AS.1844), listed and never walked. The controller
/// (`AreaSetup_2_Dam`, `209_AreaSetup_2.ai`) stands at the set-down and wakes
/// as he lands: seeing the second machine gone it plays the arrival
/// (`209_SecondDamArrival`: the prop, `209_DamRobot.ai`, carries both
/// players to the second dam and back), then sets the area's lock, key door
/// and a fence asleep and waits on the area's lock (`Lock_Template_4`); won,
/// it opens the second dam, takes the fences off and wakes the third machine.
pub const AREA_2: [&str; 2] = ["AreaSetup_2_Dam", "Prop_CS_WarMachine_SecondDam"];

/// [`AREA_2`] on 209 alone.
pub fn area_2(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    AREA_2.iter().copied().filter(move |_| on)
}

/// The second area's first fight's controller and its trigger (openspec
/// AS.2021), listed and never walked. The controller
/// (`Setup_005_Controller.ai`) wakes its five, has the enemy Giant shove its
/// grunts about, waits for a hero at its trigger (12 m north of the set-down),
/// sends them up their paths onto the ledges alerted, walks the lobber down
/// off its ledge once three or fewer of its eight stand, and takes its set off
/// once all eight are beaten. (Its intro camera's behaviours are never
/// reached by its order.)
pub const SETUP_5: [&str; 2] = ["Setup_005_Controller", "Setup_005_Trigger(1)"];

/// [`SETUP_5`] on 209 alone: the names are other levels' own too.
pub fn setup_5(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    SETUP_5.iter().copied().filter(move |_| on)
}

/// The timer door south off Setup_005's floor (openspec AS.2022), the way on
/// from the second area's first fight, and its three eyes: (12) on the west
/// ledge, (13) on the ledge north of it, (14) on the fight's floor. Its
/// countdown's template is [`DOOR_1`]'s (`Timer_Object`).
pub const DOOR_4: [&str; 4] = [
    "Timer_Door_Template(4)",
    "Timer_Eyeball_Template(12)",
    "Timer_Eyeball_Template(13)",
    "Timer_Eyeball_Template(14)",
];

/// [`DOOR_4`] on 209 alone.
pub fn door_4(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    DOOR_4.iter().copied().filter(move |_| on)
}

/// The template a full grunt's swing clones as its blow (openspec AS.2315),
/// listed and never walked: `S2_PandoranGrunt.ai` with `useaoe` set (every
/// grunt of 209's not `simple` nor tagged `no aoe`) spawns it on its sword and
/// skips the sword's own hurt, so the shock (`PandoranGrunt_AOE.ai`) is the
/// whole of the blow: it waits for the sword to meet the ground, grows a ring
/// to 15 ft and hurts each foe inside it in sight. Unlisted, its clones ran
/// nothing and no grunt on 209 hurt anyone, so a hero standing within a
/// grunt's swing but off its floor held Setup_005 for ever.
pub const GRUNT_BLOW: [&str; 1] = ["PandoranGrunt_AOE"];

/// [`GRUNT_BLOW`] on 209 alone: the landed levels' other grunts are simple
/// (chapter 1's), whose sword hurts by itself.
pub fn grunt_blow(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    GRUNT_BLOW.iter().copied().filter(move |_| on)
}

/// The second coil and the fence it starts (openspec AS.2022), the way west
/// out of Setup_005's floor past its timer door: `ElectricFence(2)` stands
/// still across the way's mouth (x 142.8) and hurts on a touch till
/// `SecondFenceStartup` (the first startup's script, which picks the second
/// coil and fence by its own name) sees `Shake_Coil_Template(2)` done in the
/// round yard south of the door, pans and sets it going; then it hops along
/// the corridor's east end as the first one does. Their parts are
/// [`COIL`]'s templates. The area's controller removes the fence once the
/// area's lock is won.
pub const COIL_2: [&str; 3] = [
    "Shake_Coil_Template(2)",
    "SecondFenceStartup",
    "ElectricFence(2)",
];

/// [`COIL_2`] on 209 alone.
pub fn coil_2(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    COIL_2.iter().copied().filter(move |_| on)
}

/// The second area's second fight's controller and its trigger (openspec
/// AS.2022), listed and never walked: on the plateau the corridor's west end
/// climbs to. The controller (`Setup_006_Controller.ai`) wakes its six, has
/// the heavy and the Giants play forced animations, waits for a hero at its
/// trigger (60 ft), alerts them and walks the lobbers along their paths; once
/// both Giants are beaten it plays the heavy's intro and sends it in; with all
/// six beaten it takes its set off, which opens the spike gate north of the
/// plateau (`Spike_Gate_Metal_Template(1)`, whose open set is the six).
pub const SETUP_6: [&str; 2] = ["Setup_006_Controller", "Setup_006_Trigger(1)"];

/// [`SETUP_6`] on 209 alone: the names are other levels' own too.
pub fn setup_6(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    SETUP_6.iter().copied().filter(move |_| on)
}

/// The timer door on the climb past Setup_006's spike gate (openspec AS.2376),
/// the way on to Setup_007, and its five eyes (`Timed_Set_Dam2`) on the slope
/// north and east of it between the gate and the door. Its countdown's
/// template is [`DOOR_1`]'s (`Timer_Object`). The area's controller takes the
/// eyes' set off at the lock's win.
pub const DOOR_2: [&str; 6] = [
    "Timer_Door_Template(2)",
    "Timer_Eyeball_Template(5)",
    "Timer_Eyeball_Template(6)",
    "Timer_Eyeball_Template(7)",
    "Timer_Eyeball_Template(8)",
    "Timer_Eyeball_Template(9)",
];

/// [`DOOR_2`] on 209 alone.
pub fn door_2(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    DOOR_2.iter().copied().filter(move |_| on)
}

/// The second area's third fight's controller and its two triggers (openspec
/// AS.2376), listed and never walked, past the timer door ([`DOOR_2`]). The
/// controller (`Setup_007_Controller.ai`) wakes its three grunts; with a hero
/// at its first trigger (south of the door) it walks one down its path to him;
/// with one at its second (by spike gate (2)) the other two follow theirs; with
/// all three beaten it takes its set off, which opens spike gate (2), whose
/// open set is the three.
pub const SETUP_7: [&str; 3] = [
    "Setup_007_Controller",
    "Setup_007_Trigger(1)",
    "Setup_007_Trigger(2)",
];

/// [`SETUP_7`] on 209 alone: the names are other levels' own too.
pub fn setup_7(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    SETUP_7.iter().copied().filter(move |_| on)
}

/// Setup_007's foes, walked (openspec AS.2376): its three full grunts
/// (`Setup_007_Enemies`), whose blow is [`GRUNT_BLOW`]'s shock.
pub const WAY_7: Encounter = Encounter {
    level: LEVEL,
    placements: &["PandoranGrunt(11)", "PandoranGrunt(8)", "PandoranGrunt(9)"],
    clones: &[],
    steered: &[],
};

/// The lobbers' sticky bomb (openspec AS.2390), as [`crate::level_203`] lists
/// it: `S2_Enemy_PandoranLobber.ai` spawns it in its bomb's place when the bomb
/// meets a hero or lands within 4 ft of one, stuck on him with the shake-off
/// gesture its manager asks (action 3); left on, it blows up on its timer for
/// the lobber's own damage, him and those near; shaken off, it's thrown at a
/// foe in front of him. Unlisted, every bomb that met him stood inert on him.
pub const STICKY: [&str; 1] = ["PandoranLobber_BombSticky"];

/// [`STICKY`] on 209 alone (203 lists its own).
pub fn sticky(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    STICKY.iter().copied().filter(move |_| on)
}

/// Setup_006's foes, walked (openspec AS.2022), the six of
/// `Setup_006_Enemies`: the heavy, two lobbers, the Chompy spawner on legs
/// and two enemy Giants; the spawner's Chompies (`Enemy_Chompy`, its `chompy
/// type`) walked as clones and the enemy Giants' homing charge
/// (`TreeRex_special_homing_actor`, their ranged attack's clone) steered, as
/// level 214's third fight steers its own. Unlisted, a Giant's charge ran
/// nothing and a spawned Chompy stood still.
pub const WAY_6: Encounter = Encounter {
    level: LEVEL,
    placements: &[
        "Enemy_Arkeyan_Heavy(1)",
        "Enemy_PandoranLobber(4)",
        "Enemy_PandoranLobber(5)",
        "Enemy_ChompySpawner_Legs(2)",
        "Enemy_TreeRex(2)",
        "Enemy_TreeRex(4)",
    ],
    clones: &["Enemy_Chompy"],
    steered: &["TreeRex_special_homing_actor"],
};

/// Setup_005's foes, walked (openspec AS.2021): the enemy Giant, the lobber
/// on its ledge, three grunts and three Chompies by the timer door, the
/// eight of `Setup_005_Enemies`. The controller wakes and moves only the
/// first five, but counts all eight: unlisted, the Chompies stood asleep and
/// the lobber never came down nor the set came off.
pub const WAY_5: Encounter = Encounter {
    level: LEVEL,
    placements: &[
        "Enemy_TreeRex(1)",
        "Enemy_PandoranLobber(3)",
        "PandoranGrunt(4)",
        "PandoranGrunt(5)",
        "PandoranGrunt(6)",
        "Enemy_Chompy(9)",
        "Enemy_Chompy(10)",
        "Enemy_Chompy(11)",
    ],
    clones: &[],
    // The enemy Giant's homing charge (its ranged attack's clone), as 214's.
    steered: &["TreeRex_special_homing_actor"],
};

/// The third area's controller, its vault and its arrival (openspec AS.2661),
/// listed and never walked. The controller (`AreaSetup_3_Vault`,
/// `209_AreaSetup_3.ai`) stands by the third machine's set-down and wakes as he
/// lands: it wakes the vault's doors and ring, plays the arrival
/// (`209_VaultArrival`: the vault's war machine prop, `209_DamRobot.ai`, carries
/// both players to the vault floor), sets them on `_Init_Temp(3)`'s waypoints
/// and waits on the area's lock (`Lock_Template_7`); won, it turns the ring
/// again, takes the vault's fences off and spawns the outro ([`END`]). The ring's
/// controller (`209_VaultRingController.ai`) clones its ring platforms and turns
/// the next pair each time it's told to, first when the fence lock's startup is
/// done ([`AREA_3_WAY`]), then at the area's lock.
pub const AREA_3: [&str; 5] = [
    "AreaSetup_3_Vault",
    "VaultDoor_Left",
    "VaultDoor_Right",
    "Vault_Ring_Controller",
    "Prop_CS_WarMachine_Vault",
];

/// The third area's way to its lock (openspec AS.2661), listed and never
/// walked: the third coil and its fence's startup (`209_ElectricFence_1.ai`,
/// which picks coil (3) and fence (4) by its own name, as the first two), the
/// fourth startup (the same script: it waits on the fence lock,
/// `Lock_Template_6`, then pans to the rings and sets fence (7) going), the
/// vault's five fences, the runner the arrival wakes, the teleporter's starter,
/// its pads and the helper a start clones to carry him (`Teleporter_Helper.ai`,
/// as 201's, 203's and 205's teleporters list it; without it a start stood
/// ready and never carried him, AS.2795), and Setup_008's controller and
/// trigger (its fight wakes Setup_009's twelve too: [`WAY_8`], [`WAY_9`]).
pub const AREA_3_WAY: [&str; 17] = [
    "Shake_Coil_Template(3)",
    "ThirdFenceStartup",
    "FourthFenceStartup",
    "ElectricFence(4)",
    "ElectricFence(5)",
    "ElectricFence(7)",
    "ElectricFence(8)",
    "ElectricFence(9)",
    "PandoranGrunt_PWM(6)",
    "Teleporterchecker_209",
    "TeleporterStart(1)",
    "TeleporterStart(2)",
    "TeleporterEnd(1)",
    "TeleporterEnd(2)",
    "TeleporterHelper",
    "Setup_008_Controller",
    "Setup_008_Trigger(1)",
];

/// The level's end (openspec AS.1805): the outro the area's controller spawns
/// at the lock's win (`209_Outro_IGC.ai`: its scene, then the vault opened, the
/// avalanche it clones, and its death scene, whose last step is the level change
/// to the village with `Game - Level End`), the two its scene wakes
/// (`Kaos_Robot2`, `209_KaosRobotClosingIGC.ai`; `ClosingIGC_Boulders`,
/// `209_ClosingIGC_Controller.ai`) and the boulders the death scene throws
/// (`209_Boulder.ai`).
pub const END: [&str; 8] = [
    "209_Outro_IGC",
    "Avalanche_Controller",
    "Kaos_Robot2",
    "ClosingIGC_Boulders",
    "BoulderProp01",
    "BoulderProp02",
    "BoulderProp03",
    "BoulderProp04",
];

/// [`AREA_3`], [`AREA_3_WAY`] and [`END`] on 209 alone.
pub fn area_3(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    AREA_3
        .iter()
        .chain(&AREA_3_WAY)
        .chain(&END)
        .copied()
        .filter(move |_| on)
}

/// Setup_008's foes, walked (openspec AS.2661): the enemy Giant, a grunt and
/// two lobbers (`Setup_008_Enemies`), west of the vault by the fence lock.
pub const WAY_8: Encounter = Encounter {
    level: LEVEL,
    placements: &[
        "Enemy_TreeRex(3)",
        "PandoranGrunt(10)",
        "Enemy_PandoranLobber(7)",
        "Enemy_PandoranLobber(8)",
    ],
    clones: &[],
    steered: &["TreeRex_special_homing_actor"],
};

/// Setup_009's foes, walked (openspec AS.2661): the twelve Setup_008's
/// controller wakes at range 200, the heavy, five Chompies and two lobbers on
/// the ledges east of the vault and four lobbers by the area's lock.
pub const WAY_9: Encounter = Encounter {
    level: LEVEL,
    placements: &[
        "Enemy_Arkeyan_Heavy(2)",
        "Enemy_Chompy(12)",
        "Enemy_Chompy(13)",
        "Enemy_Chompy(14)",
        "Enemy_Chompy(15)",
        "Enemy_Chompy(16)",
        "Enemy_PandoranLobber(6)",
        "Enemy_PandoranLobber(9)",
        "Enemy_PandoranLobber(10)",
        "Enemy_PandoranLobber(11)",
        "Enemy_PandoranLobber(12)",
        "Enemy_PandoranLobber(13)",
    ],
    clones: &[],
    steered: &[],
};

/// What Level 209 leaves off the list on purpose, each with its box
/// ([`crate::off_list`], openspec AV.1).
pub const OFF_LIST: &[crate::off_list::Excused] = &[
    crate::off_list::Excused {
        what: "Auric(Template)(1)",
        why: "the shop template, read not run",
        owner: "AS.2411",
    },
    crate::off_list::Excused {
        what: "CardGame_Template(1)",
        why: "the card game template, read not run",
        owner: "AS.364",
    },
    crate::off_list::Excused {
        what: "CutsceneHandler",
        why: "the cutscene manager, unread",
        owner: "AS.2411",
    },
    crate::off_list::Excused {
        what: "Door_Lock_Intact_Ruins",
        why: "a key door's lock",
        owner: "AS.2414",
    },
    crate::off_list::Excused {
        what: "ElectricFence(10)",
        why: "a fence left standing off",
        owner: "AS.2316",
    },
    crate::off_list::Excused {
        what: "ElectricFence(3)",
        why: "a fence left standing off",
        owner: "AS.2316",
    },
    crate::off_list::Excused {
        what: "IGCPandoranGrunt_PWM(1)",
        why: "scene double",
        owner: "AS.2212",
    },
    crate::off_list::Excused {
        what: "IGCPandoranGrunt_PWM(2)",
        why: "scene double",
        owner: "AS.2212",
    },
    crate::off_list::Excused {
        what: "IGCPandoranGrunt_PWM(3)",
        why: "scene double",
        owner: "AS.2212",
    },
    crate::off_list::Excused {
        what: "IGCPandoranGrunt_PWM(6)",
        why: "scene double",
        owner: "AS.2212",
    },
    crate::off_list::Excused {
        what: "Lock_Casing01",
        why: "played with the lock feature",
        owner: "AS.1690",
    },
    crate::off_list::Excused {
        what: "Lock_Casing04",
        why: "played with the lock feature",
        owner: "AS.2661",
    },
    crate::off_list::Excused {
        what: "Lock_Template_2",
        why: "played with the lock feature",
        owner: "AS.1690",
    },
    crate::off_list::Excused {
        what: "Lock_Template_6",
        why: "played with the lock feature",
        owner: "AS.2661",
    },
    crate::off_list::Excused {
        what: "Lock_Template_7",
        why: "played with the lock feature",
        owner: "AS.2661",
    },
    crate::off_list::Excused {
        what: "Lock_Template_LegTreasure",
        why: "a lock not played",
        owner: "AS.1804",
    },
    crate::off_list::Excused {
        what: "PandoranGrunt_PWM(7)",
        why: "a runner, not the gate fight's",
        owner: "AS.1987",
    },
    crate::off_list::Excused {
        what: "PandoranLobber_PWM(8)",
        why: "a runner beside the gate",
        owner: "AS.1987",
    },
    crate::off_list::Excused {
        what: "RockShrapnel",
        why: "rock shrapnel",
        owner: "AS.2391",
    },
    crate::off_list::Excused {
        what: "Spyro_LevelInitializer",
        why: "the level initializer, unread",
        owner: "AS.2411",
    },
    crate::off_list::Excused {
        what: "StoryTabletPickup(2)",
        why: "a story tablet, unbuilt collectible",
        owner: "AS.2405",
    },
    crate::off_list::Excused {
        what: "_Init_Temp(1)",
        why: "exit points, read only",
        owner: "AS.1801",
    },
    crate::off_list::Excused {
        what: "_Init_Temp(2)",
        why: "exit points, read only",
        owner: "AS.1801",
    },
    crate::off_list::Excused {
        what: "_Init_Temp(3)",
        why: "exit points, read only",
        owner: "AS.1801",
    },
    crate::off_list::Excused {
        what: "_Init_Temp(4)",
        why: "exit points, read only",
        owner: "AS.1801",
    },
    crate::off_list::Excused {
        what: "combat_watcher_one_robot",
        why: "a sound watcher",
        owner: "AS.2409",
    },
    crate::off_list::Excused {
        what: "combat_watcher_two_robots",
        why: "a sound watcher",
        owner: "AS.2409",
    },
    crate::off_list::Excused {
        what: "dynamic_sound_controller_209",
        why: "the sound controller",
        owner: "AS.2409",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// No list reaches another level: `Level_Controller` and `AI_Prop` name
    /// other levels' own placements.
    #[test]
    fn each_list_is_209s_alone() {
        assert_eq!(opening(LEVEL).collect::<Vec<_>>(), OPENING);
        assert_eq!(
            ride_1(LEVEL).count(),
            RIDE_1.len() + RIDE_1_FOES.len() + RIDE_1_LEDGES.len(),
            "every name"
        );
        assert_eq!(area_1(LEVEL).collect::<Vec<_>>(), AREA_1);
        assert_eq!(door_1(LEVEL).collect::<Vec<_>>(), DOOR_1);
        assert_eq!(coil(LEVEL).collect::<Vec<_>>(), COIL);
        assert_eq!(way_on(LEVEL).collect::<Vec<_>>(), WAY_ON);
        for other in ["level_208_ice", "level_203_the_machine", "level_201"] {
            assert_eq!(opening(other).count(), 0, "{other}");
            assert_eq!(ride_1(other).count(), 0, "{other}");
            assert_eq!(area_1(other).count(), 0, "{other}");
            assert_eq!(door_1(other).count(), 0, "{other}");
            assert_eq!(coil(other).count(), 0, "{other}");
            assert_eq!(way_on(other).count(), 0, "{other}");
        }
    }

    /// openspec AS.1962, AS.1891: the coil, the way west and its two fights
    /// are on 209's listing (the fights walked), and on no other's.
    #[test]
    fn the_coil_and_the_way_west_are_209s_alone() {
        use crate::scripts::{Files, encounters, level_config};
        use guac_script::Mode;
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        for e in [WAY_2, WAY_3] {
            assert!(encounters(LEVEL).any(|x| *x == e), "{:?}", e.placements);
        }
        // AS.1987: the runner by the gate is the opening's, not the fight's.
        assert!(
            !on.whitelist
                .lists("PandoranGrunt_PWM(7)", "C:/l/Unlisted.ai")
        );
        for name in COIL
            .iter()
            .chain(&WAY_ON)
            .chain(WAY_2.placements)
            .chain(WAY_3.placements)
        {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        for other in ["level_208_ice", "level_214_tutotial_2", "level_201"] {
            let off = level_config(Mode::Play, &files, 5, other);
            for e in [WAY_2, WAY_3] {
                assert!(encounters(other).all(|x| *x != e), "{other}");
            }
            // Other levels list a Setup_003_Controller of their own.
            for name in COIL
                .iter()
                .chain(&WAY_ON)
                .chain(WAY_2.placements)
                .chain(WAY_3.placements)
                .filter(|n| **n != "Setup_003_Controller")
            {
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
        }
    }

    /// openspec AS.1981: the pad, the second timer door and its eyes are on
    /// 209's listing and its ledge's Chompies walked as 209's encounter, on
    /// 209 alone.
    #[test]
    fn the_key_ledge_is_209s_alone() {
        use crate::scripts::{Files, encounters, level_config};
        use guac_script::Mode;
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(key_ledge(LEVEL).collect::<Vec<_>>(), KEY_LEDGE);
        // By name, so a placement dropped from either list fails here (the
        // ledge's Chompies aren't asserted by the disc test).
        for eye in 1..=4 {
            let name = format!("Timer_Eyeball_Template({eye})");
            assert!(KEY_LEDGE.contains(&name.as_str()), "{name}");
        }
        for name in [
            "PvP_JumpPad_Activator",
            "PvP_JumpPad_NORMAL(4)",
            "Timer_Door_Template(1)",
        ] {
            assert!(KEY_LEDGE.contains(&name), "{name}");
        }
        assert_eq!(
            KEY_LEDGE_FOES.placements,
            ["Enemy_Chompy(17)", "Enemy_Chompy(18)", "Enemy_Chompy(19)"]
        );
        assert!(encounters(LEVEL).any(|e| *e == KEY_LEDGE_FOES));
        for name in KEY_LEDGE.iter().chain(KEY_LEDGE_FOES.placements) {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        for other in ["level_208_ice", "level_214_tutotial_2", "level_201"] {
            let off = level_config(Mode::Play, &files, 5, other);
            assert_eq!(key_ledge(other).count(), 0, "{other}");
            assert!(encounters(other).all(|e| *e != KEY_LEDGE_FOES), "{other}");
            // The pad's, the eyes' and the Chompies' names are other
            // levels' own placements (208's pad (4), 201's eyes, 214's
            // Chompies); the door and the activator are 209's alone.
            for name in ["Timer_Door_Template(1)", "PvP_JumpPad_Activator"] {
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
        }
    }

    /// openspec AS.1803: the first area's controller and Setup_001's are on
    /// 209's listing and no other's, and its six foes are walked as 209's
    /// encounter, on 209 alone.
    #[test]
    fn the_first_areas_fight_is_209s_alone() {
        use crate::scripts::{Files, encounters, level_config};
        use guac_script::Mode;
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert!(encounters(LEVEL).any(|e| *e == WAY));
        for name in AREA_1.iter().chain(WAY.placements) {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        for other in ["level_208_ice", "level_214_tutotial_2"] {
            let off = level_config(Mode::Play, &files, 5, other);
            assert!(encounters(other).all(|e| *e != WAY), "{other}");
            assert_eq!(area_1(other).count(), 0, "{other}");
            // Level 214 lists a Setup_001_Controller of its own.
            for name in AREA_1.iter().filter(|n| **n != "Setup_001_Controller") {
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
        }
    }

    /// openspec AS.1844: the second machine, its copters and ledges and the
    /// second area's controller are on 209's listing and on no other's.
    #[test]
    fn the_second_ride_and_area_are_209s_alone() {
        use crate::scripts::{Files, level_config};
        use guac_script::Mode;
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(
            ride_2(LEVEL).count(),
            RIDE_2.len() + RIDE_2_FOES.len() + RIDE_2_LEDGES.len() + RIDE_2_BOSS.len()
        );
        assert_eq!(area_2(LEVEL).collect::<Vec<_>>(), AREA_2);
        // By name and kind, so a placement dropped from a list fails here:
        // `Segment_2`'s 52 less its eight copter paths and the never-placed
        // `Enemy_Copter(4)`; its boss `EndWarMachine(4)` is `RIDE_2_BOSS`.
        assert_eq!(RIDE_2, ["PandoranWarMachine_Base(2)"]);
        for n in [3, 5, 6, 7] {
            let name = format!("Enemy_Copter({n})");
            assert!(RIDE_2_FOES.contains(&name.as_str()), "{name}");
        }
        assert_eq!(AREA_2, ["AreaSetup_2_Dam", "Prop_CS_WarMachine_SecondDam"]);
        let kind = |p: &str| RIDE_2_LEDGES.iter().filter(|n| n.starts_with(p)).count();
        assert_eq!(kind("Platform_Bridge"), 3);
        assert_eq!(kind("Platform_Round"), 8);
        assert_eq!(kind("Platform_Automaton01("), 8);
        assert_eq!(kind("PandoranGrunt_PWM("), 4);
        assert_eq!(kind("Energizer("), 2);
        assert_eq!(kind("Arch_template("), 8);
        assert_eq!(kind("Tunnel_01("), 4);
        assert!(RIDE_2_LEDGES.contains(&"Timer_Door_Template(5)"));
        for name in ride_2(LEVEL).chain(area_2(LEVEL)) {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        for other in ["level_208_ice", "level_214_tutotial_2", "level_201"] {
            let off = level_config(Mode::Play, &files, 5, other);
            assert_eq!(ride_2(other).count(), 0, "{other}");
            assert_eq!(area_2(other).count(), 0, "{other}");
            for name in RIDE_2.iter().chain(&AREA_2) {
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
        }
    }

    /// openspec AS.1845: the second ride's boss and the third ride (its
    /// machine, `Segment_3`'s copters, bosses and ledges by name and kind, and
    /// the bosses' parts) on 209's listing, on no other's.
    #[test]
    fn the_third_ride_and_the_bosses_are_209s_alone() {
        use crate::scripts::{Files, level_config};
        use guac_script::Mode;
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(RIDE_2_BOSS, ["EndWarMachine(4)"]);
        assert!(ride_2(LEVEL).any(|n| n == "EndWarMachine(4)"));
        assert_eq!(RIDE_3, ["PandoranWarMachine_Base(3)"]);
        assert_eq!(BOSS_PARTS, ["Attack_Indicator", "Automaton_Template"]);
        assert_eq!(
            ride_3(LEVEL).count(),
            BOSS_PARTS.len() + RIDE_3.len() + RIDE_3_FOES.len() + RIDE_3_LEDGES.len()
        );
        // `Segment_3`'s 38 less its eight copter paths and four holders (no
        // script), by name and kind.
        for n in [2, 8, 9, 10, 11, 12, 16] {
            let name = format!("Enemy_Copter({n})");
            assert!(RIDE_3_FOES.contains(&name.as_str()), "{name}");
        }
        for b in ["EndWarMachine(3)", "EndWarMachine(2)"] {
            assert!(RIDE_3_FOES.contains(&b), "{b}");
        }
        let kind = |p: &str| RIDE_3_LEDGES.iter().filter(|n| n.starts_with(p)).count();
        assert_eq!(kind("Platform_Bridge("), 1);
        assert_eq!(kind("Platform_Round("), 10);
        assert_eq!(kind("Energizer("), 3);
        assert_eq!(kind("Arch_template("), 2);
        assert_eq!(kind("Tunnel_01("), 1);
        for name in ride_3(LEVEL).chain(RIDE_2_BOSS) {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        for other in ["level_208_ice", "level_214_tutotial_2", "level_201"] {
            let off = level_config(Mode::Play, &files, 5, other);
            assert_eq!(ride_3(other).count(), 0, "{other}");
            assert!(ride_2(other).all(|n| n != "EndWarMachine(4)"), "{other}");
            for name in RIDE_3.iter().chain(&RIDE_2_BOSS).chain(&BOSS_PARTS) {
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
        }
    }

    /// openspec AS.2661, AS.1805: the vault area's controller, its way to the
    /// vault's lock and the level's end are on 209's listing, Setup_008's and
    /// Setup_009's foes walked as 209's encounters, on 209 alone.
    #[test]
    fn the_vault_area_and_the_end_are_209s_alone() {
        use crate::scripts::{Files, encounters, level_config};
        use guac_script::Mode;
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(
            AREA_3,
            [
                "AreaSetup_3_Vault",
                "VaultDoor_Left",
                "VaultDoor_Right",
                "Vault_Ring_Controller",
                "Prop_CS_WarMachine_Vault",
            ]
        );
        for n in [
            "Shake_Coil_Template(3)",
            "ThirdFenceStartup",
            "FourthFenceStartup",
            "ElectricFence(4)",
            "ElectricFence(5)",
            "ElectricFence(7)",
            "ElectricFence(8)",
            "ElectricFence(9)",
            "Setup_008_Controller",
            "Setup_008_Trigger(1)",
        ] {
            assert!(AREA_3_WAY.contains(&n), "{n}");
        }
        for n in [
            "209_Outro_IGC",
            "Avalanche_Controller",
            "Kaos_Robot2",
            "ClosingIGC_Boulders",
        ] {
            assert!(END.contains(&n), "{n}");
        }
        assert_eq!(
            area_3(LEVEL).count(),
            AREA_3.len() + AREA_3_WAY.len() + END.len()
        );
        // AS.2795: the helper a teleporter start clones to carry him.
        let helper = "C:/tfb/Content/Levels/Includes/Teleporter/scripts/Teleporter_Helper.ai";
        assert!(on.whitelist.lists("TeleporterHelper", helper));
        assert_eq!(WAY_8.placements.len(), 4);
        assert_eq!(WAY_9.placements.len(), 12);
        assert!(encounters(LEVEL).any(|e| *e == WAY_8));
        assert!(encounters(LEVEL).any(|e| *e == WAY_9));
        for name in area_3(LEVEL)
            .chain(WAY_8.placements.iter().copied())
            .chain(WAY_9.placements.iter().copied())
        {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        for other in ["level_208_ice", "level_214_tutotial_2", "level_201"] {
            let off = level_config(Mode::Play, &files, 5, other);
            assert_eq!(area_3(other).count(), 0, "{other}");
            for name in AREA_3.iter().chain(&END) {
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
        }
    }

    /// openspec AS.2021, AS.2022: Setup_005's controller and trigger and the
    /// timer door past it are on 209's listing and its eight foes walked as
    /// 209's encounter, on 209 alone.
    #[test]
    fn the_second_areas_first_fight_is_209s_alone() {
        use crate::scripts::{Files, encounters, level_config};
        use guac_script::Mode;
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(setup_5(LEVEL).collect::<Vec<_>>(), SETUP_5);
        assert_eq!(SETUP_5, ["Setup_005_Controller", "Setup_005_Trigger(1)"]);
        assert_eq!(
            WAY_5.placements,
            [
                "Enemy_TreeRex(1)",
                "Enemy_PandoranLobber(3)",
                "PandoranGrunt(4)",
                "PandoranGrunt(5)",
                "PandoranGrunt(6)",
                "Enemy_Chompy(9)",
                "Enemy_Chompy(10)",
                "Enemy_Chompy(11)",
            ]
        );
        assert!(encounters(LEVEL).any(|e| *e == WAY_5));
        // AS.2022: the timer door south off its floor and its three eyes.
        assert_eq!(door_4(LEVEL).collect::<Vec<_>>(), DOOR_4);
        for name in SETUP_5.iter().chain(WAY_5.placements).chain(&DOOR_4) {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        // AS.2315: the shock a full grunt's swing clones as its blow.
        assert_eq!(GRUNT_BLOW, ["PandoranGrunt_AOE"]);
        assert!(
            on.whitelist
                .lists("PandoranGrunt_AOE", "C:/l/PandoranGrunt_AOE.ai")
        );
        // AS.2022: Setup_006's controller and trigger, its six walked, its
        // spawner's Chompies a walked clone, the Giants' charge steered (and
        // Setup_005's Giant's too).
        assert_eq!(setup_6(LEVEL).collect::<Vec<_>>(), SETUP_6);
        assert_eq!(SETUP_6, ["Setup_006_Controller", "Setup_006_Trigger(1)"]);
        assert_eq!(
            WAY_6.placements,
            [
                "Enemy_Arkeyan_Heavy(1)",
                "Enemy_PandoranLobber(4)",
                "Enemy_PandoranLobber(5)",
                "Enemy_ChompySpawner_Legs(2)",
                "Enemy_TreeRex(2)",
                "Enemy_TreeRex(4)",
            ]
        );
        assert_eq!(WAY_6.clones, ["Enemy_Chompy"]);
        assert_eq!(WAY_6.steered, ["TreeRex_special_homing_actor"]);
        assert_eq!(WAY_5.steered, ["TreeRex_special_homing_actor"]);
        assert!(encounters(LEVEL).any(|e| *e == WAY_6));
        assert!(
            on.whitelist
                .lists("TreeRex_special_homing_actor", "C:/l/Homing.ai")
        );
        for name in SETUP_6.iter().chain(WAY_6.placements) {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        // AS.2022: the second coil, its startup and the fence it starts.
        assert_eq!(coil_2(LEVEL).collect::<Vec<_>>(), COIL_2);
        assert_eq!(
            COIL_2,
            [
                "Shake_Coil_Template(2)",
                "SecondFenceStartup",
                "ElectricFence(2)"
            ]
        );
        for name in COIL_2 {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        for other in ["level_208_ice", "level_214_tutotial_2", "level_201"] {
            let off = level_config(Mode::Play, &files, 5, other);
            assert_eq!(grunt_blow(other).count(), 0, "{other}");
            assert_eq!(coil_2(other).count(), 0, "{other}");
            assert_eq!(setup_6(other).count(), 0, "{other}");
            assert!(encounters(other).all(|e| *e != WAY_6), "{other}");
            assert!(
                !off.whitelist
                    .lists("PandoranGrunt_AOE", "C:/l/PandoranGrunt_AOE.ai"),
                "{other}"
            );
            assert_eq!(setup_5(other).count(), 0, "{other}");
            assert_eq!(door_4(other).count(), 0, "{other}");
            assert!(encounters(other).all(|e| *e != WAY_5), "{other}");
        }
    }

    /// openspec AS.2376, AS.2390: the climb's door and its five eyes,
    /// Setup_007's controller and triggers, its three grunts walked and the
    /// lobbers' sticky bomb are on 209's listing by name, and on no other's.
    #[test]
    fn the_way_past_setup_006_is_209s_alone() {
        use crate::scripts::{Files, encounters, level_config};
        use guac_script::Mode;
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(door_2(LEVEL).collect::<Vec<_>>(), DOOR_2);
        assert_eq!(DOOR_2[0], "Timer_Door_Template(2)");
        for eye in 5..=9 {
            let name = format!("Timer_Eyeball_Template({eye})");
            assert!(DOOR_2.contains(&name.as_str()), "{name}");
        }
        assert_eq!(
            SETUP_7,
            [
                "Setup_007_Controller",
                "Setup_007_Trigger(1)",
                "Setup_007_Trigger(2)"
            ]
        );
        assert_eq!(setup_7(LEVEL).collect::<Vec<_>>(), SETUP_7);
        assert_eq!(
            WAY_7.placements,
            ["PandoranGrunt(11)", "PandoranGrunt(8)", "PandoranGrunt(9)"]
        );
        assert!(encounters(LEVEL).any(|e| *e == WAY_7));
        assert_eq!(STICKY, ["PandoranLobber_BombSticky"]);
        assert_eq!(sticky(LEVEL).collect::<Vec<_>>(), STICKY);
        for name in DOOR_2.iter().chain(&SETUP_7).chain(WAY_7.placements) {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        assert!(on.whitelist.lists(
            "PandoranLobber_BombSticky",
            "C:/l/Enemy_PandoranLobber_Sticky.ai"
        ));
        for other in ["level_208_ice", "level_214_tutotial_2", "level_201"] {
            let off = level_config(Mode::Play, &files, 5, other);
            assert_eq!(door_2(other).count(), 0, "{other}");
            assert_eq!(setup_7(other).count(), 0, "{other}");
            assert_eq!(sticky(other).count(), 0, "{other}");
            assert!(encounters(other).all(|e| *e != WAY_7), "{other}");
            assert!(
                !off.whitelist
                    .lists("Timer_Door_Template(2)", "C:/l/Unlisted.ai"),
                "{other}"
            );
            assert!(
                !off.whitelist.lists(
                    "PandoranLobber_BombSticky",
                    "C:/l/Enemy_PandoranLobber_Sticky.ai"
                ),
                "{other}"
            );
        }
        // The second area's lock plays in a build that plays locks.
        let locks: Vec<_> = crate::lock_puzzle::listed(LEVEL).collect();
        assert!(locks.contains(&"Lock_Template_4"), "{locks:?}");
        assert!(locks.contains(&"Lock_Casing02"), "{locks:?}");
    }
}
