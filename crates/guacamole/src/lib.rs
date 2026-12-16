//! guacamole's library half: the 3D pieces the binary, its examples and its
//! GPU lanes share (openspec AE.8, AG.19), the census of what they draw
//! Giants with (AE.25), the level's script part linked at its load (AH.22),
//! its props (AG.25), who walks it (AG.21) and a hero's attach nodes posed by
//! his clips (AH.50), where the dev entry and the headless fight take him
//! (AH.25), and on macOS the pads from GameController (AG.53). The
//! binary's own modules (the TV, the driver, the extraction) stay in
//! `main.rs`.

pub mod aim;
pub mod anchors;
pub mod announcements;
pub mod atmospherics;
pub mod card_game;
pub mod census;
pub mod chapter_1;
pub mod character;
pub mod collected;
pub mod creature_models;
pub mod figure;
pub mod frame;
pub mod game_controller;
pub mod hands;
pub mod hats;
pub mod hud_messages;
pub mod interface_host;
pub mod interiors;
pub mod knock;
pub mod level_201;
pub mod level_203;
pub mod level_205;
pub mod level_206;
pub mod level_208;
pub mod level_209;
pub mod level_210;
pub mod level_end;
pub mod level_scene;
pub mod level_scripts;
pub mod level_switch;
pub mod lightning;
pub mod lock_puzzle;
pub mod lock_rules;
pub mod mouths;
pub mod off_list;
pub mod on_screen;
pub mod particles;
pub mod picks;
pub mod placement_states;
pub mod played_levels;
pub mod player_loop;
pub mod prompt;
pub mod props;
pub mod screen_fade;
pub mod script_engine;
mod script_members;
pub mod scripts;
pub mod ship_parts;
mod sound_members;
pub mod sounds;
pub mod staging;
pub mod story_save;
pub mod treasure;
pub mod turret;
#[cfg(feature = "unmodel")]
pub mod unmodel;
pub mod viewport;
pub mod voice;
pub mod walkers;
