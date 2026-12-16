//! Level 206 (openspec AS.3191-3195), as [`crate::level_210`] lists 210's:
//! what of the level's own scripts it needs, by placement name.
//!
//! The level is a troll-held castle town over the clouds. Each part runs by
//! its own script:
//! - **The opening** (`206_IGC_Intro`, on [`crate::scripts::INTROS`] and held
//!   for the hero like every intro). It lands the pod with clones of `Flynn`
//!   and `Adv_Girl`, runs the girl off along `Cali Running WP` and sets the
//!   first player down at
//!   `p1_Giant WP`'s first waypoint whatever his size
//!   ([`crate::level_scene::INTRO_P1_ADDED`]); its end sets `IGC_State` 1.
//! - **The balloonist at the start** (`1_Flynn_at_Start_of_Level`,
//!   [`OPENING`]). His first-time set-up marks the locks inactive; once
//!   `IGC_State` reads 1 he walks to the end of `Flynn WP` by the first wall
//!   and stands there a talker. The first-wall scene (`206_IGC_First_Wall`)
//!   waits on a player in its range with him at his last waypoint, plays
//!   once and removes itself.
//! - **The troll house** ([`SETUP_1`], [`WAY`]). Its door by the start takes
//!   a kid into its rooms by the interior rule; `Setup_001_Controller`
//!   there, a player in its range, brings its two trolls on and, both
//!   beaten, takes its set off, the house's spike gate to the bombs with it.
//! - **The castle wall and the pit** ([`SETUP_2`], [`WAY_2`]). A bomb from
//!   behind that gate, carried out of the house and thrown at the castle wall
//!   north of the start (`Breakable_Stone_Wall_Castle_206(1)`), or a Giant's
//!   blow, opens it; its fall is Setup_002's first trigger. The controller
//!   sends two trolls and the Chompies out of the fire at the gap while the
//!   lobbers shell it from the ledge above the pit; a player who drops into
//!   the pit brings every foe down after him (`Setup_002_Trigger(2)` starts it
//!   from there too). Their end wakes the pit's jump pad, the pit's only way
//!   up (`Special_Jumpad_Activator_Cleanup Flynn`).
//! - **The dynamite wall** ([`DYNAMITE_WALL`], [`own_scripts`]). The pad
//!   throws him onto the ledge over the pit, its own pad onto the chimney's
//!   roof, and from there he walks down to Cali, who as he comes within 50 ft
//!   clears the first stretch's sets (the castle wall, Setup_001, 002 and 004,
//!   the pod, the balloonist), resets Setup_003's and plays her scene; the
//!   plunger by her, talked to, blows the wall east open.
//! - **The third fight** ([`SETUP_3`], [`WAY_3`]). A player in
//!   `Setup_003_Trigger(1)` past the dynamite wall brings the riveter Troll
//!   on the tower round to him and plays his reveal (`206_IGC_Troll_BFG`);
//!   three trolls run at him while three more take their places, then with
//!   the first three gone the riveter jumps down and the rest come with the
//!   yard's six fire Chompies. All of `Setup_003_Enemies` gone, the Chompy
//!   machine jumps up onto the island (`206_IGC_Chompy_Bot`, its reveal),
//!   and once it's beaten the controller takes itself off.
//! - **The first lock** (`Lock_Template_first`, on
//!   [`crate::lock_puzzle::LISTED`]). The balloonist's first-time set-up
//!   marks the locks inactive; once the Chompy machine is beaten Cali by the
//!   dynamite wall marks them live, resets Setup_004 and, while the lock
//!   stands, pans to it.

use crate::scripts::Encounter;

/// The archive the story reaches after 210 (openspec AS.3190).
pub const LEVEL: &str = "level_206";

/// The opening's two followers: the scene by the first wall reads the
/// balloonist's place, so neither plays without the other.
pub const OPENING: [&str; 2] = ["1_Flynn_at_Start_of_Level", "206_IGC_First_Wall"];

/// [`OPENING`] on 206 alone.
pub fn opening(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    OPENING.iter().copied().filter(move |_| on)
}

/// The troll house's fight (openspec AS.3202): its controller.
pub const SETUP_1: [&str; 1] = ["Setup_001_Controller"];

/// Setup_001's two trolls, walked.
pub const WAY: Encounter = Encounter {
    level: LEVEL,
    placements: &["Enemy_Troll_Near(1)", "Enemy_Troll_Near(3)"],
    clones: &[],
    steered: &[],
};

/// [`SETUP_1`] on 206 alone.
pub fn first_stretch(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    SETUP_1.iter().copied().filter(move |_| on)
}

/// The fight the castle wall's fall or the pit wakes (openspec AS.3195): its
/// controller and the activator that wakes the pit's jump pad once every foe
/// of `Setup_002_Enemies` is gone. Left off, a kid in the pit had no way up.
pub const SETUP_2: [&str; 2] = [
    "Setup_002_Controller",
    "Special_Jumpad_Activator_Cleanup Flynn",
];

/// Setup_002's foes, walked: three lobbers on the ledge over the pit, four
/// trolls and four fire Chompies.
pub const WAY_2: Encounter = Encounter {
    level: LEVEL,
    placements: &[
        "Enemy_TrollExp_Lobber_S2(1)",
        "Enemy_TrollExp_Lobber_S2(2)",
        "Enemy_TrollExp_Lobber_S2(9)",
        "Enemy_Troll_Near(4)",
        "Enemy_Troll_Near(23)",
        "Enemy_Troll_Near(24)",
        "Enemy_Troll_Near(30)",
        "ChompyBot_Chompy_SpawnedBullet(37)",
        "ChompyBot_Chompy_SpawnedBullet(38)",
        "ChompyBot_Chompy_SpawnedBullet(39)",
        "ChompyBot_Chompy_SpawnedBullet(40)",
    ],
    clones: &[],
    steered: &[],
};

/// The dynamite wall (openspec AS.3196): Cali by it, the plunger that blows
/// it, the scene she plays, the balloonist the scene brings up late and the
/// box that brings the second player along.
pub const DYNAMITE_WALL: [&str; 5] = [
    "1_Kaili_first_wall",
    "Dyna_Plunger",
    "206_IGC_Exploding_Wall",
    "1.5_Flynn_Shows_up_late_to_Shell",
    "Detect_Box_Front",
];

/// What the dynamite wall's scene clones: the balloonist's stand-in.
pub const DYNAMITE_SCRIPTS: [&str; 1] = ["Level_206/Scripts/Dummy_Flynn.ai"];

/// [`DYNAMITE_SCRIPTS`] on 206 alone.
pub fn own_scripts(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    DYNAMITE_SCRIPTS.iter().copied().filter(move |_| on)
}

/// The furnace under the chimney's smoke stack, whose exit sets a kid in the
/// pit (openspec AS.3195): its Chompy emitter, which wakes its fire Chompies
/// as he lands there.
pub const FURNACE: [&str; 1] = ["Chompy Emitter(1)"];

/// The furnace's five fire Chompies and the ones its emitter clones after,
/// walked.
pub const FURNACE_FOES: Encounter = Encounter {
    level: LEVEL,
    placements: &[
        "Enemy_Chompy_Fire(1)",
        "Enemy_Chompy_Fire(2)",
        "Enemy_Chompy_Fire(3)",
        "Enemy_Chompy_Fire(4)",
        "Enemy_Chompy_Fire(5)",
    ],
    clones: &["Enemy_Chompy_Fire"],
    steered: &[],
};

/// The fight past the dynamite wall (openspec AS.3295): its controller, and
/// what its foes make that runs a script, clones under their templates'
/// names. The riveter Troll's shot and mine, as 203's. The Chompy machine's
/// two shots (a plain one and one carrying a live Chompy), the effect each
/// leaves where it lands, the Chompy a live one lets out and the ones its
/// barrel drops, and at its end its streamers and the three parts it
/// throws (barrel, foot, head).
pub const SETUP_3: [&str; 12] = [
    "Setup_003_Controller",
    "Troll_BFG_Bullet",
    "Troll_BFG_Mine",
    "ChompyBot_Bullet",
    "ChompyBot_Bullet_LiveChompy",
    "ChompyBot_ProjectileSpawnedActor",
    "ChompyBot_Chompy_SpawnedBullet",
    "Enemy_Chompy",
    "ChompyBot_Streamer",
    "ChompyBot_Part_Barrel",
    "ChompyBot_Part_Foot",
    "ChompyBot_Part_Head",
];

/// Setup_003's foes, walked: the three trolls its trigger sends first, the
/// three it brings up behind them, the riveter on the tower, the six fire
/// Chompies in the yard and the Chompy machine its last scene reveals.
pub const WAY_3: Encounter = Encounter {
    level: LEVEL,
    placements: &[
        "Enemy_Troll_Near(20)",
        "Enemy_Troll_Near(35)",
        "Enemy_Troll_Near(40)",
        "Enemy_Troll_Near(50)",
        "Enemy_Troll_Near(60)",
        "Enemy_Troll_Near(70)",
        "Enemy_Troll_BFG(1)",
        "ChompyBot_Chompy_SpawnedBullet(43)",
        "ChompyBot_Chompy_SpawnedBullet(44)",
        "ChompyBot_Chompy_SpawnedBullet(45)",
        "ChompyBot_Chompy_SpawnedBullet(46)",
        "ChompyBot_Chompy_SpawnedBullet(47)",
        "ChompyBot_Chompy_SpawnedBullet(48)",
        "Enemy_ChompyBot9000(1)",
    ],
    clones: &["ChompyBot_Chompy_SpawnedBullet", "Enemy_Chompy"],
    steered: &[],
};

/// What Cali by the dynamite wall wakes once the Chompy machine is beaten
/// (openspec AS.3295): her scene over the fields past the wall, and the
/// camera that frames the first lock while a player is within 30 ft of it
/// (it takes itself off once the lock is gone).
pub const FIELDS: [&str; 2] = ["206_IGC_Artillery_Fields", "HotSpot_13-46"];

/// [`SETUP_3`] and [`FIELDS`] on 206 alone.
pub fn third_fight(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    SETUP_3
        .iter()
        .chain(FIELDS.iter())
        .copied()
        .filter(move |_| on)
}

/// [`SETUP_2`] and [`FURNACE`] on 206 alone.
pub fn pit_fight(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    SETUP_2
        .iter()
        .chain(FURNACE.iter())
        .copied()
        .filter(move |_| on)
}

/// [`DYNAMITE_WALL`] on 206 alone.
pub fn dynamite_wall(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    DYNAMITE_WALL.iter().copied().filter(move |_| on)
}

/// What Level 206 leaves off the list on purpose, each with its box
/// ([`crate::off_list`], openspec AV.1). The opening wakes its zone's whole
/// set level-wide as it starts: the birds and drifting islands, the shells,
/// lobbers, locks and scenes of the stretches past the dynamite wall; the
/// level's definition finds the side ways' card players, shop and the
/// Giant's chain peg; a beaten troll's death reaches the trolls and the
/// boss of the stretches past the wall.
pub const OFF_LIST: &[crate::off_list::Excused] = &[
    crate::off_list::Excused {
        what: "UpgradeWheelPickup_Damage(2)",
        why: "an upgrade wheel in the furnace, unbuilt collectible",
        owner: "AS.2405",
    },
    crate::off_list::Excused {
        what: "combat_watcher_2 (furnace area)",
        why: "a sound watcher the castle wall's fall wakes",
        owner: "AS.2409",
    },
    crate::off_list::Excused {
        what: "Activate_Final_area_Flags",
        why: "the last stretch, unread",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "Auric(Template)(1)",
        why: "the shop's keeper, a side way",
        owner: "AS.3199",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(1)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(10)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(11)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(12)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(13)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(14)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(15)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(16)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(17)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(18)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(2)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(3)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(4)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(5)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(6)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(7)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(8)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Black(9)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Blue(1)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Blue(2)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Blue(3)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Blue(4)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Blue(5)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Blue(6)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Blue(7)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Blue(8)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Blue(9)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Brown(1)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Brown(2)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Brown(3)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Brown(4)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Brown(5)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Grey(2)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Grey(3)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Red(1)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Red(2)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Red(3)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bird_template_Red(4)",
        why: "an ambient bird the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Bridge",
        why: "the last stretch, unread",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "CardGame_Template(1)",
        why: "a card player, a side way",
        owner: "AS.3199",
    },
    crate::off_list::Excused {
        what: "CardGame_Template(2)",
        why: "a card player, a side way",
        owner: "AS.3199",
    },
    crate::off_list::Excused {
        what: "Chain_Peg",
        why: "the last stretch, unread",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(1)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(11)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(12)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(13)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(14)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(15)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(16)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(2)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(3)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(4)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(5)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(6)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(7)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(8)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Cratered_Shell(9)",
        why: "a shell past the dynamite wall, unread",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Seal_up_Final_Fight_Area",
        why: "the seal on the boss's fight area, reached only by a put or a stand past the built way",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "B_Enemy_Troll_Near(1)",
        why: "the boss's fight at the level's end, reached only by a put or a stand past the built way",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "B_Enemy_Troll_Near(7)",
        why: "the boss's fight at the level's end, reached only by a put or a stand past the built way",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "B_Enemy_Troll_Near(8)",
        why: "the boss's fight at the level's end, reached only by a put or a stand past the built way",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "B_Enemy_Troll_Near(12)",
        why: "the boss's fight at the level's end, reached only by a put or a stand past the built way",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "B_Enemy_TrollExp_Lobber_S2(1)",
        why: "the boss's fight at the level's end, reached only by a put or a stand past the built way",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "B_Enemy_TrollExp_Lobber_S2(2)",
        why: "the boss's fight at the level's end, reached only by a put or a stand past the built way",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "B_Enemy_Shield_Swarmer(1)",
        why: "the boss's fight at the level's end, reached only by a put or a stand past the built way",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "B_Enemy_Shield_Swarmer(2)",
        why: "the boss's fight at the level's end, reached only by a put or a stand past the built way",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "B_Enemy_Shield_Swarmer(3)",
        why: "the boss's fight at the level's end, reached only by a put or a stand past the built way",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "B_Enemy_Shield_Swarmer(4)",
        why: "the boss's fight at the level's end, reached only by a put or a stand past the built way",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "B_Enemy_Shield_Swarmer(5)",
        why: "the boss's fight at the level's end, reached only by a put or a stand past the built way",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "Lock_Template_second",
        why: "the second lock past the dynamite wall, held by its gate",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "15_Push_Block_Art_Crystal",
        why: "the crystal art the push blocks past the dynamite wall clone",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Enemy_TrollExp_Lobber_S2(13)",
        why: "a lobber by the first chest and hat box, held by its gate, reached only by a put there",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Enemy_TrollExp_Lobber_S2(14)",
        why: "a lobber by the first chest and hat box, held by its gate, reached only by a put there",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "206 Phase Director Initializer",
        why: "the boss's director, reached only by a put at the first chest and hat box",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "Enemy_TrollExp_Lobber_S2(21)",
        why: "a lobber past the dynamite wall, held by its gate",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Enemy_TrollExp_Lobber_S2(22)",
        why: "a lobber past the dynamite wall, held by its gate",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Enemy_TrollExp_Lobber_S2(23)",
        why: "a lobber past the dynamite wall, held by its gate",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Enemy_TrollExp_Lobber_S2(24)",
        why: "a lobber past the dynamite wall, held by its gate",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Enemy_TrollExp_Lobber_S2(3)",
        why: "a lobber past the dynamite wall, held by its gate",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Enemy_TrollExp_Lobber_S2(5)",
        why: "a lobber past the dynamite wall, held by its gate",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Enemy_TrollExp_Lobber_S2(6)",
        why: "a lobber past the dynamite wall, held by its gate",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Enemy_TrollExp_Lobber_S2(7)",
        why: "a lobber past the dynamite wall, held by its gate",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Enemy_TrollExp_Lobber_S2(80)",
        why: "a lobber past the dynamite wall, held by its gate",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Floating_Island",
        why: "a drifting island the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Floating_Island(1)",
        why: "a drifting island the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Floating_Island(2)",
        why: "a drifting island the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Floating_Island(3)",
        why: "a drifting island the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Floating_Island(4)",
        why: "a drifting island the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "IGC_Cannon_Controller",
        why: "the cannon's scene, which the opening's end takes off",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Lock_Template_first",
        why: "played with the lock feature",
        owner: "AS.1690",
    },
    crate::off_list::Excused {
        what: "Lock_Template_third",
        why: "a lock, a side way",
        owner: "AS.3199",
    },
    crate::off_list::Excused {
        what: "Rotating_floor(2)",
        why: "the last stretch, unread",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "Smoke_Interior_Activator",
        why: "the smoke stack's smoke, which the opening wakes",
        owner: "AS.2410",
    },
    crate::off_list::Excused {
        what: "Spyro_LevelInitializer",
        why: "the level initializer, unread",
        owner: "AS.2411",
    },
    crate::off_list::Excused {
        what: "TrollNPC_Controller",
        why: "a scene past the dynamite wall",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "B_Enemy_ChompyBot9000(2)",
        why: "the boss, which a beaten troll's death reaches",
        owner: "AS.3198",
    },
    crate::off_list::Excused {
        what: "Enemy_Troll_BFG(2)",
        why: "a troll past the dynamite wall, which a beaten troll's death reaches",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Enemy_Troll_BFG(3)",
        why: "a troll past the dynamite wall, which a beaten troll's death reaches",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Enemy_Troll_BFG(5)",
        why: "a troll past the dynamite wall, which a beaten troll's death reaches",
        owner: "AS.3197",
    },
    crate::off_list::Excused {
        what: "Enemy_Troll_BFG(6)",
        why: "a troll past the dynamite wall, which a beaten troll's death reaches",
        owner: "AS.3197",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// No list reaches another level: 210's `Setup_001_Controller` shares
    /// its name with 206's.
    #[test]
    fn each_list_is_206s_alone() {
        assert_eq!(opening(LEVEL).collect::<Vec<_>>(), OPENING);
        assert_eq!(first_stretch(LEVEL).collect::<Vec<_>>(), SETUP_1);
        assert_eq!(
            pit_fight(LEVEL).collect::<Vec<_>>(),
            [SETUP_2.as_slice(), &FURNACE].concat()
        );
        assert_eq!(dynamite_wall(LEVEL).collect::<Vec<_>>(), DYNAMITE_WALL);
        assert_eq!(own_scripts(LEVEL).collect::<Vec<_>>(), DYNAMITE_SCRIPTS);
        assert_eq!(
            third_fight(LEVEL).collect::<Vec<_>>(),
            [SETUP_3.as_slice(), &FIELDS].concat()
        );
        // 203's riveter Trolls make the same shots and mines under the same
        // names: 206's list never reaches 203's.
        assert!(crate::scripts::encounters(LEVEL).any(|e| *e == WAY_3));
        for other in [crate::level_210::LEVEL, "level_214_tutotial_2", "level_201"] {
            assert_eq!(opening(other).count(), 0, "{other}");
            assert_eq!(first_stretch(other).count(), 0, "{other}");
            assert_eq!(pit_fight(other).count(), 0, "{other}");
            assert_eq!(dynamite_wall(other).count(), 0, "{other}");
            assert_eq!(own_scripts(other).count(), 0, "{other}");
            assert_eq!(third_fight(other).count(), 0, "{other}");
        }
        assert_eq!(third_fight(crate::level_203::LEVEL).count(), 0);
        assert!(!crate::scripts::encounters(crate::level_203::LEVEL).any(|e| *e == WAY_3));
    }
}
