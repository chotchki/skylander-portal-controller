//! Level 208's way out of its start plaza (openspec AS.344), as
//! [`crate::level_205`] lists 205's: what of the level's own scripts it
//! needs, by placement name.
//!
//! The plaza's south exit looks open but two scripted solids close it, and
//! the original gets a hero through each by its own script:
//! - **The reveal's trigger** (`Ice_Chompy_IGC_Trigger`, a box 40 by 20 by
//!   8 ft across the exit, solid to actors and the level). Woken, it makes
//!   the first room's Ice Chompies (the level's `Setup_001_Enemies`)
//!   invulnerable, then waits for a player to come into it; one does as he
//!   walks into the box, and it plays the reveal (`IGC_Ice_Chompy_Reveal`:
//!   the camera on one Ice Chompy past the exit, its freeze attack and the
//!   enemy intro's card the first time), waits for the cutscene's end,
//!   makes them vulnerable again and takes itself off, its solid with it.
//!   Its first step reads each of those Chompies' creature info and goes
//!   no further on one that has none, so it waits on all five standing.
//! - **The brick wall** (`Wall_Spawner_Template(5)`, `Brick_Wall_Spawner`,
//!   past the trigger). At its start it lays its bricks (clones of `brick`
//!   and `brick2`) along its box, which it keeps invisible, and makes
//!   itself a 40-hp destructible the hero's attacks hurt; a heavy hit or
//!   its health run out blows the bricks apart (their own script flies
//!   them off and they go), turns its box off for actors and takes itself
//!   off a few seconds on. Nothing else spends it: a hero who doesn't
//!   attack it stays behind it.
//!
//! Past both lies the yard by Setup_002's controller, and its fights
//! (openspec AS.345, [`WAY`]):
//! - **The five Ice Chompies.** Out of the reveal they stand idle until the
//!   combat manager's alert check (every 0.25 s) finds a player within
//!   their 40 ft notice radius with a clear line to him; then they chase,
//!   and within their 6 ft attack range breathe ice on him between
//!   cooldowns, until beaten.
//! - **Setup_002**, down on the frozen river west of the yard: once a
//!   player is in its trigger (`Setup_002_Trigger(1)`) it runs its two
//!   spinning Cyclopes' queues (208's intro turned them and the three adds
//!   off; the queue's `control` wakes them, ledger `control-wakes`); with
//!   both beaten and a player within 60 ft of the snowman by the first gate
//!   it wakes Noodles' scene there (`IGC_Noodles_FirstGate`, a pan), then
//!   runs its heavy Biclops and walks the three adds in along their paths;
//!   with its six (`Setup_002_Enemies`) gone it takes its set off (itself,
//!   its trigger, its paths), Noodles plays his post-fight part and the
//!   spike gate by the spinners (`Spike_Gate_Metal_Template(1)`, on the
//!   generic listing) lowers, opening the river west.

use crate::scripts::Encounter;

/// The archive the story reaches after 205 (openspec AS.340).
pub const LEVEL: &str = "level_208_ice";

/// The exit's two solids and the wall's brick templates (a clone runs under
/// its template's name), by name, listed and never walked: without the
/// bricks' script a beaten wall's bricks stand where they were laid until
/// the wall takes itself off.
pub const EXIT: [&str; 4] = [
    "Ice_Chompy_IGC_Trigger",
    "Wall_Spawner_Template(5)",
    "brick",
    "brick2",
];

/// The five Ice Chompies of the first room's set (`Setup_001_Enemies`),
/// which the reveal's trigger waits on, by name: listed with the exit and
/// walked as [`WAY`]'s (openspec AS.345). The reveal turns its Chompy to
/// its mark and plays its freeze attack; then all five wake to the hero,
/// chase him and breathe ice on him.
pub const REVEAL_FOES: [&str; 5] = [
    "Enemy_Chompy_Ice(2)",
    "Enemy_Chompy_Ice(3)",
    "Enemy_Chompy_Ice(20)",
    "Enemy_Chompy_Ice(21)",
    "Enemy_Chompy_Ice(40)",
];

/// The Ice Chompy's freeze crystal (openspec AS.432), listed and never
/// walked: the freeze hangs a `Chompy_Ice_Prison` clone on its victim, and
/// its own script takes it off him once he's no longer frozen (off his
/// node, faded out, a burst, gone). Unlisted it ran nothing, so the crystal
/// stayed hung on the hero long after the Chompies were gone.
pub const FREEZE: [&str; 1] = ["Chompy_Ice_Prison"];

/// [`FREEZE`] on 208 alone.
pub fn freeze(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    FREEZE.iter().copied().filter(move |_| on)
}

/// [`EXIT`] and [`REVEAL_FOES`] on 208 alone: another level's `brick`
/// templates are its own.
pub fn exit(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    EXIT.iter().chain(&REVEAL_FOES).copied().filter(move |_| on)
}

/// The way from Setup_002's yard down to its trigger on the frozen river
/// (openspec AS.406), by name, each run by its own script:
/// - **The AI's hint** (`IGC_AI_Intro`, `208_IGC_AI.ai`; the follower it
///   drives, `NPC_AI`, needs no script of its own for the way down, so it
///   stays unlisted). Once the reveal's five Chompies are gone and a
///   player comes within 30 ft of it, the AI talks to him, plays its pan
///   and its two lines, draws its hint into him and takes the hint's
///   blocker (`Pandoran_Hint_Template(1)`, a 90 by 6 by 16 ft box solid to
///   actors across the yard's east side) off the level, opening the way
///   east and down to the lower terrace.
pub const DOWN: [&str; 1] = ["IGC_AI_Intro"];

/// [`DOWN`] on 208 alone.
pub fn down(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    DOWN.iter().copied().filter(move |_| on)
}

/// The first beam puzzle, the terrace's way west to the river (openspec
/// AS.431), by name; the clones' templates listed so their scripts run:
/// - **The first ice block's scene** (`IGC_FirstIceBlock`,
///   `208_FirstIceBlockIGC.ai`). It holds the start's beam off while it
///   pans to the block and the AI speaks, then lets it on.
/// - **The start** (`Reflect_Start(1)`, `Reflect_Start.ai`) hangs an
///   emitter on itself, facing the pivot.
/// - **The pivot** (`Reflect_Pivot_Round(1)`, `Reflect_Round.ai`) makes its
///   switch (a `Reflect_Switchbase_ICE` clone at its first waypoint) and
///   hangs a target, an emitter and a crystal on its three nodes. Each press
///   of the talk button at the switch turns it 45°. Its target lit, it
///   powers its own emitter along its facing.
/// - **An emitter** (`Reflect_Emitter.ai`) casts its ray along its facing and
///   powers the first crystal or ice block in its 6° cone within reach. The
///   pivot's at its fourth facing (264°) reaches the ice block
///   (`Melting_Ice_blocks_reflect_1`, `Ice_Cube.ai`), which melts while it's
///   powered and takes itself off.
pub const BEAM: [&str; 7] = [
    "IGC_FirstIceBlock",
    "Reflect_Start(1)",
    "Reflect_Pivot_Round(1)",
    "Melting_Ice_blocks_reflect_1",
    "Reflect_Switchbase_ICE",
    "Reflect_Target",
    "Reflect_Emitter",
];

/// [`BEAM`] on 208 alone: the other levels' reflect puzzles are their own.
pub fn beam(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    BEAM.iter().copied().filter(move |_| on)
}

/// The way on west from Setup_002's spike gate (openspec AS.346): the
/// brick wall across the river past it (`Wall_Spawner_Template(9)`,
/// `Brick_Wall_Spawner`, the exit's [`EXIT`] wall's family). Unlisted its
/// box stands solid and lays no bricks, an invisible wall no attack beats;
/// listed it lays its bricks once a player comes in range and a few hits
/// blow them apart and take its box off, as the plaza's.
pub const RIVER: [&str; 1] = ["Wall_Spawner_Template(9)"];

/// [`RIVER`] on 208 alone.
pub fn river(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    RIVER.iter().copied().filter(move |_| on)
}

/// Under the river's north edge (openspec AS.757): the level mesh's wall
/// there leaves a 4 m gap (x -30.5, z -31 to -27) where the river's floor
/// runs out to a 20 m drop onto the ground below, which holds loot and the
/// heavy Biclops' start. The level's way back up is the jump pad at the
/// drop's foot (`PvP_JumpPad_NORMAL(3)`, `PR_PvP_jumpPad.ai`, 201's and
/// chapter 1's): unlisted, a hero who went over stayed down there.
pub const UNDER_RIVER: [&str; 1] = ["PvP_JumpPad_NORMAL(3)"];

/// [`UNDER_RIVER`] on 208 alone (201 and chapter 1 name pads of the same
/// name of their own).
pub fn under_river(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    UNDER_RIVER.iter().copied().filter(move |_| on)
}

/// The second beam puzzle (openspec AS.701's set 2), past the river wall,
/// listed by name as [`BEAM`] lists the first (the reflect scripts are
/// shared, and listed by path they'd wake every set on every level that
/// places one, read or not):
/// - **The start** (`Reflect_Start(2)`) powers at once and beams to the
///   pivot (`Reflect_Pivot_Round(2)`), whose switch turns it 45° a press.
/// - **The push block's crystal** (`Snow_Push_Block_Art_Crystal`,
///   `Reflect_Square.ai`): the art `Push_Block_Template(1)` (on the generic
///   listing) spawns on itself, hanging a target, an emitter and a crystal
///   on its three nodes. Pushed twice west to its track's end it stands in
///   the pivot's beam at its second facing, and its emitter beams west at
///   the ice block (`Melting_Ice_blocks_reflect_2`).
pub const BEAM_2: [&str; 4] = [
    "Reflect_Start(2)",
    "Reflect_Pivot_Round(2)",
    "Melting_Ice_blocks_reflect_2",
    "Snow_Push_Block_Art_Crystal",
];

/// [`BEAM_2`] on 208 alone.
pub fn beam_2(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    BEAM_2.iter().copied().filter(move |_| on)
}

/// West of the second ice block, by name (openspec AS.776): each solid to
/// actors and unlisted was an invisible wall, a box standing that no
/// attack beat.
/// - **Two brick walls** (`Wall_Spawner_Template(6)` and `(7)`,
///   `Brick_Wall_Spawner`) across the way west: listed, each lays its
///   bricks as he comes in range and a few hits take it off, as the
///   plaza's and the river's.
/// - **The third beam set** (`Reflect_Start(3)`, `Reflect_Start.ai`, and
///   `Melting_Ice_blocks_reflect_3`, `Ice_Cube.ai`): its start beams east
///   across the push block's track (`Push_Block_Template(9)`, on the
///   generic listing, its crystal art [`BEAM_2`]'s template); pushed south
///   twice into the beam, the crystal relays it south and the block melts.
pub const WEST: [&str; 4] = [
    "Wall_Spawner_Template(6)",
    "Wall_Spawner_Template(7)",
    "Reflect_Start(3)",
    "Melting_Ice_blocks_reflect_3",
];

/// [`WEST`] on 208 alone.
pub fn west(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    WEST.iter().copied().filter(move |_| on)
}

/// The fourth beam set, by name (openspec AS.776, AS.796): its ice block
/// (`Melting_Ice_blocks_reflect_4`, `Ice_Cube.ai`) stands across the way
/// to Setup_003's first trigger, unlisted an invisible wall. Listed it
/// stands as an ice block, its start (`Reflect_Start(4)`) beams to the
/// pivot (`Reflect_Pivot_Round(3)`), whose switch turns it 45° a press, and
/// the post (`Reflect_Post(1)`) faces the block. The post is fed by
/// [`WEST`]'s push block taken back: its script snaps its track to 15 ft
/// steps from its own placed spot and starts it two steps west, so after
/// the third block melts it goes back north and east to that spot, where
/// the pivot's first turn lights its crystal and the crystal beams south
/// to the post.
pub const SET_4: [&str; 4] = [
    "Reflect_Start(4)",
    "Reflect_Pivot_Round(3)",
    "Reflect_Post(1)",
    "Melting_Ice_blocks_reflect_4",
];

/// [`SET_4`] on 208 alone.
pub fn set_4(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    SET_4.iter().copied().filter(move |_| on)
}

/// The way down to Setup_004's second trigger, by name (openspec AS.798):
/// the `Blocker` (`Blocker_minions.ai`, a box 35 by 35 ft on the slope
/// below Setup_004's first trigger). Each step its script asks whether a
/// player stands within its 70 ft on its facing side: none, its box is
/// solid to actors; one, it's off. Unlisted its box stood solid always, an
/// invisible wall that held him at (-170.7, 5.9, 39.3) and with him
/// Setup_004's circling Chompies, which wait on that trigger.
pub const WAY_DOWN: [&str; 1] = ["Blocker"];

/// [`WAY_DOWN`] on 208 alone.
pub fn way_down(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    WAY_DOWN.iter().copied().filter(move |_| on)
}

/// Setup_004's jump pads and their activator, by name (openspec AS.1010,
/// AS.1014). The yard's two bomb throwers walk their paths onto ledges 3.8 m
/// and 5.4 m over its floor, out of a walk's reach; a kid beats them with
/// their own bombs (each grenade lands as a `Bomb_Rocket_Template.ai` bomb
/// he walks into and throws with △). `_JumpPad_Activator(1)`
/// (`JumpPad_Activator.ai`) puts both bombers in `Bomb_Targets` at its
/// start, the set a thrown bomb flies to, and waits on the yard's whole set
/// (`Setup_004_Enemies`); then it pans to pad (4) on the floor and pad (5)
/// on bomber (2)'s ledge, turns each on with its appear effect, wakes the
/// post-fight push block and takes itself off. Pad (4) lands a hero on the
/// ledge, pad (5) on the upper level west of it, the way on. The pads are
/// `PR_PvP_jumpPad.ai`'s, as [`UNDER_RIVER`]'s. Unlisted, the pads never
/// came on and a bomb had to be aimed (headless 1,122 steps to beat both
/// against 390 with it, as-208-battle).
pub const YARD_PADS: [&str; 3] = [
    "_JumpPad_Activator(1)",
    "PvP_JumpPad_NORMAL(4)",
    "PvP_JumpPad_NORMAL(5)",
];

/// [`YARD_PADS`] on 208 alone (201 and chapter 1 name pads of the same
/// name of their own).
pub fn yard_pads(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    YARD_PADS.iter().copied().filter(move |_| on)
}

/// The way on from the upper level to the big battle, by name (openspec
/// AS.1014): pad (5) lands a hero on the upper level north of Setup_004's
/// yard, which runs west round an ice bowl to the plateau over the big
/// battle's arena only at its north end, where the brick wall
/// `Wall_Spawner_Template(4)` (`Brick_Wall_Spawner`, as [`EXIT`]'s) stands
/// across it; broken, the plateau, and a drop of 9 m into the arena. The
/// arena's other sides are a pit (its kill plane 24 m down) and the shelf
/// over Setup_004's yard, whose edge holds him. Unlisted the wall's box
/// stood solid, never drawn, and held him at (-168.6, 0.2, 102.7).
pub const WAY_ON: [&str; 1] = ["Wall_Spawner_Template(4)"];

/// [`WAY_ON`] on 208 alone.
pub fn way_on(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    WAY_ON.iter().copied().filter(move |_| on)
}

/// The big battle's way out, by name (openspec AS.404): the arena's walls
/// stand 9 m under the plateau, and `_JumpPad_Activator(2)_Door_Key`
/// (`Jump_Pad_Activator_Door_key.ai`) waits on the battle's set
/// (`Setup_005_Enemies`), then pans to pad (15) by the arena's north wall
/// and turns it on; the pad (`PR_PvP_jumpPad.ai`) throws him back up onto
/// the plateau. After that it waits on the level's three key spawners
/// (one in the arena, two far off) and, all taken, wakes the robot's
/// reveal by the door (openspec AS.1015). Unlisted, a kid who beat the
/// battle stood in the arena for good.
pub const ARENA_EXIT: [&str; 2] = ["_JumpPad_Activator(2)_Door_Key", "PvP_JumpPad_NORMAL(15)"];

/// [`ARENA_EXIT`] on 208 alone.
pub fn arena_exit(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    ARENA_EXIT.iter().copied().filter(move |_| on)
}

/// The way to the three keys and the keyed door before the robot's reveal,
/// by name (openspec AS.1070). The door (`Door_Template_Skylanders_2(1)`,
/// [`crate::scripts::DOOR_SCRIPTS`]' family, on the generic listing) wants
/// three keys at once, its id; one is the big battle's, the other two lie
/// east and north-east of the plateau, past what's listed here:
/// - **Three brick walls** (`Wall_Spawner_Template(1)`, `(2)`, `(3)`,
///   [`EXIT`]'s family): unlisted, each an invisible box no attack beat.
///   Listed, each lays its bricks as he comes in range and a few hits take
///   it off: (1) on the way north, (3) before `Key Spawner(2)`, (2) by the
///   long-range key.
/// - **Two pushers** (`Pusher`, `Pusher(1)`, `Velocity_pusher.ai`) by the
///   long-range key: a player in one, facing within 45° of its own facing,
///   is pushed along it.
/// - **Three ice traps** (`Ice_Trap_Small(17)`, `(18)`, `Ice_Trap_Large(12)`,
///   `Ice_Trap.ai`) round the bomber's ledge: an unkillable bumper that
///   throws back and hurts what touches it; unlisted, a box that did nothing.
/// - **The ice crypt** (`Ice_House(1)`, `Ice_Crypt_Explode.ai`) by the
///   bomber: a bomb bursting on it blows it open over its loot.
/// - **The keys' pan** (`Pan_Show_Keys_2`, by the door): as a key goes in
///   with others still out it pans to each; with all three spawners off it
///   wakes the robot's reveal ([`REVEAL`]) and goes.
///
/// The keys follow the hero who walks into them, all three at once; at the
/// door each tap of △ puts one in its lock, and the third opens it.
pub const KEYS: [&str; 10] = [
    "Wall_Spawner_Template(1)",
    "Wall_Spawner_Template(2)",
    "Wall_Spawner_Template(3)",
    "Pusher",
    "Pusher(1)",
    "Ice_Trap_Small(17)",
    "Ice_Trap_Small(18)",
    "Ice_Trap_Large(12)",
    "Ice_House(1)",
    "Pan_Show_Keys_2",
];

/// [`KEYS`] on 208 alone.
pub fn keys(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    KEYS.iter().copied().filter(move |_| on)
}

/// The level's other two ice crypts (openspec AS.1212), `Ice_Crypt_Explode.ai`
/// as [`KEYS`]' `Ice_House(1)`: each joins the bomb targets and, a picked-up
/// bomb bursting within 20 ft, opens and wakes what its id names. `Ice_House(2)`
/// (id 1), by bomber (3)'s ledge north of Setup_003, holds the level's ship
/// part, the Dragon Paint (`Legendary_Treasure_Dragon_Paint(1)`); `Ice_House`
/// (id 0), by the frozen river, an XP wheel (`UpgradeWheelPickup_XP(1)`).
/// Unlisted, neither ever opened, so 208's ship part could never be had.
pub const CRYPTS: [&str; 2] = ["Ice_House", "Ice_House(2)"];

/// [`CRYPTS`] on 208 alone.
pub fn crypts(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    CRYPTS.iter().copied().filter(move |_| on)
}

/// The level's teleporters (openspec AS.1214, `Teleporter.ai`) and the
/// helper each spawns on the player it sends (`Teleporter_Helper.ai`): a
/// start finds its end among the registered teleporters by id. The crypt
/// holding the ship part (`Ice_House(2)`) and the paint stand on a ledge the
/// headless flood finds no walk up to (a 3 m step) and `TeleporterStart(1)`
/// reaches, on the TV as on the bench; unlisted, no teleporter ran.
pub const TELEPORTERS: [&str; 8] = [
    "TeleporterStart(1)",
    "TeleporterStart(2)",
    "TeleporterStart(3)",
    "TeleporterEnd(1)",
    "TeleporterEnd(2)",
    "TeleporterEnd(3)",
    "TeleporterEnd(4)",
    "TeleporterHelper",
];

/// [`TELEPORTERS`] on 208 alone.
pub fn teleporters(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    TELEPORTERS.iter().copied().filter(move |_| on)
}

/// The robot's reveal behind the door (openspec AS.1015,
/// `208_IGC_RobotReveal.ai`): a player in its box stops, its two pans play
/// with the AI's lines (△ skips), and it wakes the fifth set's start
/// ([`SET_5`]) and goes.
pub const REVEAL: [&str; 1] = ["IGC_AI_RobotReveal"];

/// [`REVEAL`] on 208 alone.
pub fn reveal(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    REVEAL.iter().copied().filter(move |_| on)
}

/// The fifth beam set and the level's end, by name (openspec AS.348). The
/// set's start (`Reflect_Start(5)`) beams at pivot (4), whose switch (a
/// `Reflect_Switchbase` clone: the set's switches are the plain template,
/// not [`BEAM`]'s `_ICE` one) turns it 45° a press. A kid:
/// - turns pivot (4) round to 341° (seven presses): its beam melts ice
///   block `5(2)`, which stands across the way to jump pad (7);
/// - pushes the snow block (14) west off its spot and the crystal block (8)
///   (its art `15_Push_Block_Art_Crystal`, `Reflect_Square.ai`) south-east
///   onto it, then turns pivot (4) on to 206° (five presses): the crystal
///   relays its beam north-west along 330° into ice block `5`, which melts,
///   opening the way west;
/// - pushes the snow block (7) north-west off the same line into the drop
///   at its track's end: the beam goes on through ice block `5(3)` to the
///   special crystal (`Reflect_Special_Crystal1`, `208_Special_Crystal.ai`),
///   which beams up to the ledge above and wakes the special start there,
///   aimed at pivot (5) (a pan shows it);
/// - rides pad (7) up onto the ledge and turns pivot (5) twice: at a facing
///   between 5° and 90° the crystal wakes `_Temp_Level_End`, which wakes the
///   closing scene (`IGC_Closing_Controller`, with its ice wall `IceWall`
///   and landing pod), whose `Game - Level End` names the hub.
pub const SET_5: [&str; 15] = [
    "15_Push_Block_Art_Crystal",
    "Reflect_Switchbase",
    "PvP_JumpPad_NORMAL(7)",
    "Reflect_Start(5)",
    "Reflect_Pivot_Round(4)",
    "Reflect_Pivot_Round(5)",
    "Melting_Ice_blocks_reflect_5",
    "Melting_Ice_blocks_reflect_5(2)",
    "Melting_Ice_blocks_reflect_5(3)",
    "Reflect_Special_Crystal1",
    "Reflect_Special_Start",
    "_Temp_Level_End",
    "IceWall",
    "IGC_Closing_Controller",
    "208_Outro_Landing_Pod(1)",
];

/// [`SET_5`] on 208 alone.
pub fn set_5(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    SET_5.iter().copied().filter(move |_| on)
}

/// Level 208's snowmen, by name (openspec AS.1021): the nine placed
/// `Snowman_Whole.ai`s, each a capsule 8 ft wide and 12 ft high solid to
/// actors. Its script waits until a player's minion runs into it or hurts
/// it by more than 5, then bursts into its parts and loot and takes itself
/// off. Unlisted each stood for good: `Snowman(7)` beside Setup_004's
/// second trigger walled the yard off from a Giant at the 14 ft his own
/// scripts set his solid to, and `Snowman(9)` stands in Setup_002's fight.
pub const SNOWMEN: [&str; 9] = [
    "Snowman(1)",
    "Snowman(2)",
    "Snowman(3)",
    "Snowman(4)",
    "Snowman(5)",
    "Snowman(6)",
    "Snowman(7)",
    "Snowman(8)",
    "Snowman(9)",
];

/// [`SNOWMEN`] on 208 alone.
pub fn snowmen(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    SNOWMEN.iter().copied().filter(move |_| on)
}

/// The scripts a burst snowman's parts run (openspec AS.1021): its carrot
/// and pipe, its arms and its hat bounce off and go.
pub const SNOWMAN_PARTS: [&str; 3] = [
    "/Level_208/Scripts/Snowman_carrot_bounce.ai",
    "/Level_208/Scripts/Snowman_arm_bounce.ai",
    "/Level_208/Scripts/Snowman_hat.ai",
];

/// [`SNOWMAN_PARTS`] on 208 alone.
pub fn snowman_parts(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    SNOWMAN_PARTS.iter().copied().filter(move |_| on)
}

/// What fights on level 208 (openspec AS.345), walked as creatures: the
/// reveal's five Ice Chompies, then Setup_002's controller, its six foes
/// (`Setup_002_Enemies`) and Noodles' scene at its first gate; then
/// Setup_003's controller (openspec AS.402), the nine foes its script
/// names (`enemy a` to `enemy i`: the bomb thrower and eight Cyclopes) and
/// the bomber's reveal by the fourth ice block; then Setup_004's
/// controller (openspec AS.403, AS.798), the fifteen its script names
/// (`enemy a` to `enemy o`: seven Ice Chompies, two heavy Biclopes, two
/// bomb throwers, four Cyclopes) and the two Ice Chompies it doesn't name,
/// (8) and (9): the level's `Setup_004_Enemies` holds all seventeen, its
/// `First Chompies` holds (8) and (9) with (11) to (13) (the count its
/// circling Chompies wait on), and the controller's group comes off only
/// once every one of `Setup_004_Enemies` is (openspec AS.1020). Woken on its first trigger, it circles
/// four of the Chompies round `Setup_004_Anchor` until a player reaches
/// its second trigger down the slope ([`WAY_DOWN`]), then sends them, the
/// Cyclopes, the Biclopes and the bombers in. Then the big battle (openspec
/// AS.404): `Setup_005_Controller` (its file `Setup_006_Controller.ai`)
/// and the 28 its script names (`enemy a` to `enemy ab`: nine spinning
/// Cyclopes, four heavy Biclopes, fifteen Ice Chompies), which stand in
/// Setup_004's yard and on the plateau until a player comes within 7 of its
/// height in range, then walk in along its paths, wave by wave, until its
/// clean-up takes its set off. Its kill plane under the pit stays unlisted:
/// a foe set down in the pit is removed as it falls with it listed or not.
pub const WAY: Encounter = Encounter {
    level: LEVEL,
    placements: &[
        "Enemy_Chompy_Ice(2)",
        "Enemy_Chompy_Ice(3)",
        "Enemy_Chompy_Ice(20)",
        "Enemy_Chompy_Ice(21)",
        "Enemy_Chompy_Ice(40)",
        "Setup_002_Controller",
        "Enemy_Cyclops_Near(20)",
        "Enemy_Cyclops_Near(21)",
        "Enemy_Cyclops_Near(22)",
        "Enemy_Cyclops_Near(23)",
        "Enemy_Cyclops_Near(24)",
        "Enemy_Biclops_Heavy_S2(1)",
        "IGC_Noodles_FirstGate",
        "Setup_003_Controller",
        "Enemy_BombThrower(3)",
        "Enemy_Cyclops_Near(4)",
        "Enemy_Cyclops_Near(5)",
        "Enemy_Cyclops_Near(16)",
        "Enemy_Cyclops_Near(17)",
        "Enemy_Cyclops_Near(18)",
        "Enemy_Cyclops_Near(19)",
        "Enemy_Cyclops_Near(25)",
        "Enemy_Cyclops_Near(26)",
        "Cyclops_Bomber_IGC_Trigger",
        "Setup_004_Controller",
        "Enemy_Chompy_Ice(1)",
        "Enemy_Chompy_Ice(11)",
        "Enemy_Chompy_Ice(12)",
        "Enemy_Chompy_Ice(13)",
        "Enemy_Chompy_Ice(14)",
        "Enemy_Chompy_Ice(15)",
        "Enemy_Chompy_Ice(16)",
        "Enemy_Biclops_Heavy_S2(3)",
        "Enemy_Biclops_Heavy_S2(4)",
        "Enemy_BombThrower(1)",
        "Enemy_BombThrower(2)",
        "Enemy_Cyclops_Near(1)",
        "Enemy_Cyclops_Near(2)",
        "Enemy_Cyclops_Near(3)",
        "Enemy_Cyclops_Near(6)",
        "Enemy_Chompy_Ice(8)",
        "Enemy_Chompy_Ice(9)",
        "Setup_005_Controller",
        "Enemy_Cyclops_Near(7)",
        "Enemy_Cyclops_Near(8)",
        "Enemy_Cyclops_Near(9)",
        "Enemy_Cyclops_Near(10)",
        "Enemy_Cyclops_Near(11)",
        "Enemy_Cyclops_Near(12)",
        "Enemy_Cyclops_Near(13)",
        "Enemy_Cyclops_Near(14)",
        "Enemy_Cyclops_Near(15)",
        "Enemy_Biclops_Heavy_S2(2)",
        "Enemy_Biclops_Heavy_S2(5)",
        "Enemy_Biclops_Heavy_S2(6)",
        "Enemy_Biclops_Heavy_S2(7)",
        "Enemy_Chompy_Ice(10)",
        "Enemy_Chompy_Ice(25)",
        "Enemy_Chompy_Ice(26)",
        "Enemy_Chompy_Ice(27)",
        "Enemy_Chompy_Ice(28)",
        "Enemy_Chompy_Ice(29)",
        "Enemy_Chompy_Ice(30)",
        "Enemy_Chompy_Ice(31)",
        "Enemy_Chompy_Ice(32)",
        "Enemy_Chompy_Ice(33)",
        "Enemy_Chompy_Ice(34)",
        "Enemy_Chompy_Ice(35)",
        "Enemy_Chompy_Ice(36)",
        "Enemy_Chompy_Ice(37)",
        "Enemy_Chompy_Ice(38)",
        "Enemy_BombThrower(4)",
    ],
    clones: &[],
    steered: &[],
};

/// What Level 208 leaves off the list on purpose, each with its box
/// ([`crate::off_list`], openspec AV.1).
pub const OFF_LIST: &[crate::off_list::Excused] = &[
    crate::off_list::Excused {
        what: "Phase Director Initializer 208",
        why: "the minion boss's director, unread",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "208_Intro_Cali_NPC",
        why: "the intro's Cali",
        owner: "AS.347",
    },
    crate::off_list::Excused {
        what: "208_Intro_Chompy_002.5",
        why: "the intro's Chompy",
        owner: "AS.347",
    },
    crate::off_list::Excused {
        what: "208_Intro_Ermit_NPC",
        why: "the intro's hermit",
        owner: "AS.347",
    },
    crate::off_list::Excused {
        what: "6_Goblet",
        why: "a snowman's goblet, unread",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Activate_Ambiience",
        why: "ambience",
        owner: "AS.350",
    },
    crate::off_list::Excused {
        what: "Auric(Template)(2)",
        why: "the shop template, read not run",
        owner: "AS.2411",
    },
    crate::off_list::Excused {
        what: "Biclops_smoke_dummy",
        why: "a heavy foe's smoke, unread",
        owner: "AS.2391",
    },
    crate::off_list::Excused {
        what: "CardGame_Template(1)",
        why: "the card game template, read not run",
        owner: "AS.364",
    },
    crate::off_list::Excused {
        what: "Collectable_Fairy_Template(1)",
        why: "a fairy, unbuilt collectible",
        owner: "AS.2405",
    },
    crate::off_list::Excused {
        what: "Enemy_Biclops_Heavy_01",
        why: "scene double",
        owner: "AS.2212",
    },
    crate::off_list::Excused {
        what: "Enemy_Biclops_Heavy_02",
        why: "scene double",
        owner: "AS.2212",
    },
    crate::off_list::Excused {
        what: "Enemy_Bomb_Chucker_01",
        why: "scene double",
        owner: "AS.2212",
    },
    crate::off_list::Excused {
        what: "Enemy_Bomb_Chucker_02",
        why: "scene double",
        owner: "AS.2212",
    },
    crate::off_list::Excused {
        what: "Enemy_Chompy_Fire(1)",
        why: "a fire Chompy, the fire area",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Enemy_Chompy_Fire(10)",
        why: "a fire Chompy, the fire area",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Enemy_Chompy_Fire(11)",
        why: "a fire Chompy, the fire area",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Enemy_Chompy_Fire(12)",
        why: "a fire Chompy, the fire area",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Enemy_Chompy_Fire(13)",
        why: "a fire Chompy, the fire area",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Enemy_Chompy_Fire(14)",
        why: "a fire Chompy, the fire area",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Enemy_Chompy_Fire(2)",
        why: "a fire Chompy, the fire area",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Enemy_Chompy_Fire(3)",
        why: "a fire Chompy, the fire area",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Enemy_Chompy_Fire(4)",
        why: "a fire Chompy, the fire area",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Enemy_Chompy_Fire(5)",
        why: "a fire Chompy, the fire area",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Enemy_Chompy_Fire(6)",
        why: "a fire Chompy, the fire area",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Enemy_Chompy_Fire(7)",
        why: "a fire Chompy, the fire area",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Enemy_Chompy_Fire(8)",
        why: "a fire Chompy, the fire area",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Enemy_Chompy_Fire(9)",
        why: "a fire Chompy, the fire area",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Enemy_Cyclops_Near_01",
        why: "scene double",
        owner: "AS.2212",
    },
    crate::off_list::Excused {
        what: "Enemy_Cyclops_Near_02",
        why: "scene double",
        owner: "AS.2212",
    },
    crate::off_list::Excused {
        what: "Fire_Ghost_Card_guy",
        why: "held by the intro",
        owner: "AS.347",
    },
    crate::off_list::Excused {
        what: "Flying_Centipede_Blue(Template)(1)",
        why: "held by the intro",
        owner: "AS.347",
    },
    crate::off_list::Excused {
        what: "Flying_Centipede_Blue(Template)(2)",
        why: "held by the intro",
        owner: "AS.347",
    },
    crate::off_list::Excused {
        what: "Flying_Centipede_Blue(Template)(3)",
        why: "held by the intro",
        owner: "AS.347",
    },
    crate::off_list::Excused {
        what: "Flying_Centipede_Blue_ClosingIGC",
        why: "held by the intro",
        owner: "AS.347",
    },
    crate::off_list::Excused {
        what: "Flying_Centipede_Orange(Template)(1)",
        why: "held by the intro",
        owner: "AS.347",
    },
    crate::off_list::Excused {
        what: "IGC_Fire_Chompy",
        why: "held by the intro",
        owner: "AS.347",
    },
    crate::off_list::Excused {
        what: "IceWall_ClosingIGC",
        why: "the closing scene's wall",
        owner: "AS.347",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Large(1)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Large(10)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Large(11)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Large(13)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Large(14)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Large(15)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Large(2)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Large(4)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Large(5)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Small(10)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Small(11)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Small(19)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Small(20)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Small(21)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Small(3)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Small(4)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Small(6)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Small(7)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Ice_Trap_Small(8)",
        why: "an ice trap the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Island_Chain_Blocker",
        why: "the Titan chain's blocker",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "NPC_AI",
        why: "a follower the AI scene tells, unread",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "PvP_JumpPad_NORMAL(1)",
        why: "a jump pad the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "PvP_JumpPad_NORMAL(16)",
        why: "a jump pad the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "PvP_JumpPad_NORMAL(2)_dont tilt",
        why: "a jump pad the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "PvP_JumpPad_NORMAL(6)",
        why: "a jump pad the intro holds, off",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Setup_005_killPlane",
        why: "held by the intro, unread",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "Setup_Fire_001_Controller",
        why: "the fire area's setup",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "Setup_Fire_002_Controller",
        why: "the fire area's setup",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "ShakeSpriteMaster",
        why: "the hero's shake prompt, unread",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "SnowmanBottom",
        why: "a burst snowman's rollers, unread",
        owner: "AS.2391",
    },
    crate::off_list::Excused {
        what: "SnowmanTop",
        why: "a burst snowman's rollers, unread",
        owner: "AS.2391",
    },
    crate::off_list::Excused {
        what: "Spyro_LevelInitializer",
        why: "the level initializer, unread",
        owner: "AS.2411",
    },
    crate::off_list::Excused {
        what: "Store_Counter",
        why: "shop furniture",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "StoryTabletPickup(1)",
        why: "a story tablet, unbuilt collectible",
        owner: "AS.2405",
    },
    crate::off_list::Excused {
        what: "TitanChainPeg(1)",
        why: "the Titan chain, read by the level",
        owner: "AS.349",
    },
    crate::off_list::Excused {
        what: "UpgradeWheelPickup_XP(1)",
        why: "an upgrade wheel, unbuilt collectible",
        owner: "AS.2405",
    },
    crate::off_list::Excused {
        what: "Wall_Spawner_Template(8)",
        why: "held by the intro, unread",
        owner: "AV.31",
    },
    crate::off_list::Excused {
        what: "_SG_Def_107_Whale(1)",
        why: "a soul gem, unbuilt collectible",
        owner: "AS.2405",
    },
    crate::off_list::Excused {
        what: "combat watcher 1",
        why: "a sound watcher",
        owner: "AS.350",
    },
    crate::off_list::Excused {
        what: "combat watcher 1.5 backtrack",
        why: "music utilities",
        owner: "AS.350",
    },
    crate::off_list::Excused {
        what: "combat watcher 4",
        why: "a sound watcher",
        owner: "AS.350",
    },
];

#[cfg(test)]
mod tests {
    use guac_script::Mode;

    use super::*;
    use crate::scripts::{Files, encounters, level_config};

    /// openspec AS.344: the exit's solids, the wall's bricks and the
    /// reveal's five Chompies are on 208's listing and on no other level's
    /// (205 holds walls and Chompies of its own, 202 none); since AS.345
    /// the Chompies are walked as [`WAY`]'s, no longer drawn as people.
    #[test]
    fn level_208s_exit_is_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(exit(LEVEL).count(), 9);
        for other in ["level_202", "level_205_piratecards"] {
            let off = level_config(Mode::Play, &files, 5, other);
            for name in EXIT.iter().chain(&REVEAL_FOES) {
                assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
            assert_eq!(exit(other).count(), 0);
        }
        // Walked, not drawn as its people (openspec AS.345).
        for name in REVEAL_FOES {
            assert!(WAY.placements.contains(&name), "{name}");
            assert!(!crate::scripts::is_level_person(LEVEL, name), "{name}");
        }
        // The Ice Chompies are walked by name, never listed by their
        // script's path (AS.345's): Setup_004's (AS.403, AS.1020) and the
        // big battle's (AS.404) among them.
        let ice = "C:/tfb/Content/Levels/_Enemies/Chompy_Ice/scripts/S2_Enemy_IceChompy.ai";
        assert!(!on.whitelist.lists("Enemy_Chompy_Ice(99)", ice));
        for n in [
            "Enemy_Chompy_Ice(25)",
            "Enemy_Chompy_Ice(1)",
            "Enemy_Chompy_Ice(8)",
            "Enemy_Chompy_Ice(9)",
        ] {
            assert!(WAY.placements.contains(&n), "{n}");
        }
    }

    /// openspec AS.1070, AS.1015, AS.348: the way to the keys, the reveal
    /// and the fifth set with the level's end are on 208's listing and on
    /// no other level's; the door and the key spawners stay the generic
    /// listing's, by script.
    #[test]
    fn level_208s_keys_reveal_and_fifth_set_are_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(keys(LEVEL).collect::<Vec<_>>(), KEYS);
        assert_eq!(reveal(LEVEL).collect::<Vec<_>>(), REVEAL);
        assert_eq!(set_5(LEVEL).collect::<Vec<_>>(), SET_5);
        assert_eq!(crypts(LEVEL).collect::<Vec<_>>(), CRYPTS);
        assert_eq!(teleporters(LEVEL).collect::<Vec<_>>(), TELEPORTERS);
        for other in ["level_202", "level_205_piratecards", "level_201"] {
            let off = level_config(Mode::Play, &files, 5, other);
            // Level 201 lists teleporters of the same names as its own
            // (`level_201`'s way), so 208's are checked off on the others.
            let teleporters_too = other != "level_201";
            for name in KEYS
                .iter()
                .chain(&REVEAL)
                .chain(&SET_5)
                .chain(&CRYPTS)
                .chain(TELEPORTERS.iter().filter(|_| teleporters_too))
            {
                assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
                // 205 lists its undead area's teleporter by these names
                // (openspec AS.1337).
                if crate::level_205::past_setup_003(other).any(|n| n == *name) {
                    continue;
                }
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
            assert_eq!(
                keys(other).count()
                    + reveal(other).count()
                    + set_5(other).count()
                    + crypts(other).count()
                    + teleporters(other).count(),
                0
            );
        }
        // Bomber (4), by the third key, is walked as the level's foes are.
        assert!(WAY.placements.contains(&"Enemy_BombThrower(4)"));
        // The fifth set's other pieces aren't listed by name: the door is
        // the generic listing's.
        assert!(
            !on.whitelist
                .lists("Door_Template_Skylanders_2(9)", "C:/l/Unlisted.ai")
        );
    }

    /// openspec AS.404: the arena's jump pad and its activator are on
    /// 208's listing and on no other level's.
    #[test]
    fn level_208s_arena_exit_is_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(arena_exit(LEVEL).collect::<Vec<_>>(), ARENA_EXIT);
        for other in ["level_202", "level_205_piratecards"] {
            let off = level_config(Mode::Play, &files, 5, other);
            for name in ARENA_EXIT {
                assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
            assert_eq!(arena_exit(other).count(), 0);
        }
    }

    /// openspec AS.1014: the wall on the way to the big battle is on
    /// 208's listing and on no other level's.
    #[test]
    fn level_208s_way_on_is_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(way_on(LEVEL).collect::<Vec<_>>(), WAY_ON);
        for other in ["level_202", "level_205_piratecards"] {
            let off = level_config(Mode::Play, &files, 5, other);
            for name in WAY_ON {
                assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
            assert_eq!(way_on(other).count(), 0);
        }
    }

    /// openspec AS.1010: the yard's jump pads and their activator are on
    /// 208's listing and on no other level's that doesn't name pads of its
    /// own (202 and 205 have no `PvP_JumpPad_NORMAL`).
    #[test]
    fn level_208s_yard_pads_are_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(yard_pads(LEVEL).collect::<Vec<_>>(), YARD_PADS);
        for other in ["level_202", "level_205_piratecards"] {
            let off = level_config(Mode::Play, &files, 5, other);
            for name in YARD_PADS {
                assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
            assert_eq!(yard_pads(other).count(), 0);
        }
    }

    /// openspec AS.406: the AI's hint is on 208's listing and on no other
    /// level's.
    #[test]
    fn level_208s_way_down_is_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(down(LEVEL).collect::<Vec<_>>(), DOWN);
        for other in ["level_202", "level_205_piratecards"] {
            let off = level_config(Mode::Play, &files, 5, other);
            for name in DOWN {
                assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
            assert_eq!(down(other).count(), 0);
        }
    }

    /// openspec AS.432: the freeze crystal's template is on 208's listing
    /// and on no other level's.
    #[test]
    fn level_208s_freeze_crystal_is_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(freeze(LEVEL).collect::<Vec<_>>(), FREEZE);
        for other in ["level_202", "level_205_piratecards"] {
            let off = level_config(Mode::Play, &files, 5, other);
            for name in FREEZE {
                assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
            assert_eq!(freeze(other).count(), 0);
        }
    }

    /// openspec AS.431: the first beam puzzle's placements and clone
    /// templates are on 208's listing and on no other level's.
    #[test]
    fn level_208s_beam_puzzle_is_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(beam(LEVEL).collect::<Vec<_>>(), BEAM);
        for other in ["level_202", "level_205_piratecards"] {
            let off = level_config(Mode::Play, &files, 5, other);
            for name in BEAM {
                assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
            assert_eq!(beam(other).count(), 0);
        }
    }

    /// openspec AS.346, AS.701: the river wall and the second beam puzzle
    /// are on 208's listing and on no other level's.
    #[test]
    fn level_208s_river_wall_and_second_beam_are_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(river(LEVEL).collect::<Vec<_>>(), RIVER);
        assert_eq!(beam_2(LEVEL).collect::<Vec<_>>(), BEAM_2);
        for other in ["level_202", "level_205_piratecards"] {
            let off = level_config(Mode::Play, &files, 5, other);
            for name in RIVER.iter().chain(&BEAM_2) {
                assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
            assert_eq!(river(other).count() + beam_2(other).count(), 0);
        }
        // The river's wall and the push block's crystal by their own names.
        for name in ["Wall_Spawner_Template(9)", "Snow_Push_Block_Art_Crystal"] {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        // 208's other walls stay off until a kid's way reaches them (the
        // fifth set is on since AS.348).
        assert!(
            !on.whitelist
                .lists("Wall_Spawner_Template(8)", "C:/l/Unlisted.ai")
        );
    }

    /// openspec AS.776: the way west of the second ice block is on 208's
    /// listing and on no other level's; the fourth set, the wall past it
    /// and the ice traps stay off.
    #[test]
    fn level_208s_way_west_and_its_traps_are_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(west(LEVEL).collect::<Vec<_>>(), WEST);
        for other in ["level_202", "level_205_piratecards"] {
            let off = level_config(Mode::Play, &files, 5, other);
            for name in WEST {
                assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
            assert_eq!(west(other).count(), 0);
        }
        for name in [
            "Wall_Spawner_Template(6)",
            "Wall_Spawner_Template(7)",
            "Melting_Ice_blocks_reflect_3",
            "Reflect_Start(3)",
        ] {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        for name in ["Wall_Spawner_Template(8)", "Ice_Trap_Large(1)"] {
            assert!(!on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
    }

    /// openspec AS.757: the jump pad under the river's north edge is on
    /// 208's listing and on no other level's (201 and chapter 1 name their
    /// own pads by the same name).
    #[test]
    fn level_208s_pad_under_the_river_is_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(under_river(LEVEL).collect::<Vec<_>>(), UNDER_RIVER);
        for name in UNDER_RIVER {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        for other in ["level_202", "level_205_piratecards"] {
            let off = level_config(Mode::Play, &files, 5, other);
            for name in UNDER_RIVER {
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
            assert_eq!(under_river(other).count(), 0);
        }
    }

    /// openspec AS.776: the fourth beam set is on 208's listing and on no
    /// other level's.
    #[test]
    fn level_208s_fourth_set_is_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(set_4(LEVEL).collect::<Vec<_>>(), SET_4);
        for name in SET_4 {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        for other in ["level_202", "level_205_piratecards"] {
            let off = level_config(Mode::Play, &files, 5, other);
            for name in SET_4 {
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
            assert_eq!(set_4(other).count(), 0);
        }
    }

    /// openspec AS.798: the way down to Setup_004's second trigger is on
    /// 208's listing and on no other level's.
    #[test]
    fn level_208s_way_down_to_setup_004_is_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(way_down(LEVEL).collect::<Vec<_>>(), WAY_DOWN);
        assert!(on.whitelist.lists("Blocker", "C:/l/Unlisted.ai"));
        for other in ["level_202", "level_205_piratecards"] {
            let off = level_config(Mode::Play, &files, 5, other);
            assert!(
                !off.whitelist.lists("Blocker", "C:/l/Unlisted.ai"),
                "{other}"
            );
            assert_eq!(way_down(other).count(), 0);
        }
    }

    /// openspec AS.1021: 208's snowmen and their parts' scripts are on its
    /// listing and on no other level's.
    #[test]
    fn level_208s_snowmen_are_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        let whole = "C:/tfb/Content/Levels/Level_208/Scripts/Snowman_Whole.ai";
        for n in SNOWMEN {
            assert!(on.whitelist.lists(n, whole), "{n}");
        }
        assert!(!on.whitelist.lists("Snowman", whole), "the template");
        for part in ["Snowman_carrot_bounce", "Snowman_arm_bounce", "Snowman_hat"] {
            let path = format!("C:/tfb/Content/Levels/Level_208/Scripts/{part}.ai");
            assert!(on.whitelist.lists("Snowman_Carrot", &path), "{part}");
        }
        for other in ["level_202", "level_205_piratecards"] {
            let off = level_config(Mode::Play, &files, 5, other);
            assert!(!off.whitelist.lists("Snowman(7)", whole), "{other}");
            assert_eq!(snowmen(other).count() + snowman_parts(other).count(), 0);
        }
    }

    /// openspec AS.345: 208's fights are its one encounter, walked there
    /// alone: every placement of [`WAY`] on its listing and on no other
    /// level's but where that level names its own (205's Setup_002 shares
    /// names with 208's).
    #[test]
    fn level_208s_fights_are_on_its_listing_alone() {
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert_eq!(encounters(LEVEL).collect::<Vec<_>>(), vec![&WAY]);
        for other in ["level_202", "level_205_piratecards"] {
            assert!(encounters(other).all(|e| *e != WAY), "{other}");
            let off = level_config(Mode::Play, &files, 5, other);
            for name in WAY.placements {
                assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
                if crate::level_205::WAY.placements.contains(name) && other != "level_202" {
                    continue;
                }
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
        }
        for name in ["Setup_002_Controller", "Enemy_Biclops_Heavy_S2(1)"] {
            assert!(WAY.placements.contains(&name), "{name}");
        }
    }
}
