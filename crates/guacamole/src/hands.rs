//! A hero's attach nodes posed by the clips playing (openspec AH.50): what
//! the scripts hang on `actorinfo.attach nodes [i]` sits where the model's
//! attach list puts node `i` on its bone, the bone posed by the clips on
//! him, the way the original's engine poses it.
//!
//! The oracle settled it (AH.50's recordings): Eruptor's throw hangs his
//! `009_LavaCollider` on `lHand` (node 7, `J_palm_L`) or `rHand` (node 8,
//! `J_palm_R`), and each frame the collider stands where that node is with
//! his locomotion's clips at their times (his idle) and the throw laid over
//! them at its time, his model's scale (1.5) taken, to 8.7 µm on every frame
//! a throw's clip or his idle alone poses it in 25 drives (the 11-13 frames
//! the engine blends a throw out after its clip has left are AH.49's); the
//! ball leaves from that node as its frame began, turned by the facing the
//! throw's aim gives him in it. The node moves up to 2.1 m a frame through
//! the throw, so the place it leaves from follows the clip's time then.
//! [`posed`] is that pose; the embedder sets it after each engine
//! frame ([`crate::scripts::ScriptWorld::set_nodes`], then
//! [`crate::scripts::ScriptWorld::place_hung`]).

use guac_ir::Model;
use guac_ir::clip::Clip;
use guac_ir::model::Skeleton;
use guac_ir::nodes::AttachNodes;
use guac_ir::palette::Palette;
use guac_motion::seam::{Quat, Vec3};
use guac_script::Handle;

use crate::script_engine::{NodePose, Sequence};
use crate::scripts::ScriptWorld;

/// Each of `nodes`' places and turns in the actor's own frame (metres, +Z
/// its facing, as [`ScriptWorld::set_nodes`] takes them): the model's joints
/// posed by `base` (each clip at its time in seconds and its weight: his
/// locomotion) with `over` laid on it (each clip at its time: what his
/// scripts play on him), every node on its joint at its offset, its place
/// at the actor's `scale`. A node on no joint sits at its offset from the
/// model's origin; one whose joint the skeleton lacks, at the pivot turned
/// as the actor.
pub fn posed(
    skeleton: &Skeleton,
    nodes: &AttachNodes,
    base: &[(&Clip, f64, f64)],
    over: &[(&Clip, f64)],
    scale: f32,
) -> Vec<NodePose> {
    let pose = skeleton.blend_over(base, over);
    (0..nodes.nodes.len())
        .map(|i| match nodes.transform(i, &pose) {
            Some(m) => NodePose {
                at: Vec3::from_array(m.translation) * scale,
                turn: Quat::from_array(m.rotation).normalize(),
            },
            None => NodePose::at(Vec3::ZERO),
        })
        .collect()
}

/// `nodes` posed by `idle`'s first frame alone ([`posed`]): where a skinned
/// model's nodes stand before anything has posed it (openspec AS.1150,
/// [`ScriptWorld::set_rest_nodes`]).
pub fn rest(skeleton: &Skeleton, nodes: &AttachNodes, idle: &Clip) -> Vec<NodePose> {
    posed(skeleton, nodes, &[(idle, 0.0, 1.0)], &[], 1.0)
}

/// The clips `actor`'s scripts play on him out of `palette`, each at its
/// time this step, oldest first (a later one lies over it): every sequence
/// on him that hasn't played out or been stopped, by its palette slot, but
/// his locomotion's, which it lays these over (openspec AH.49:
/// [`crate::script_engine::Sequence::laid_over`]). A clip past one Havok
/// block is the block playing at the time within it (openspec AS.78: an
/// animator camera's rig, whose node a shot's view hangs on).
pub fn playing<'p>(
    world: &ScriptWorld,
    actor: Handle,
    palette: &'p Palette,
) -> Vec<(&'p Clip, f64)> {
    world
        .sequences_on(actor)
        .into_iter()
        .map(|i| &world.sequences()[i])
        .filter(|s| s.actor == actor && s.plays() && s.laid_over())
        .filter_map(|s| {
            let (_, slot) = world.clip_of(s)?;
            palette.clip_at(u16::try_from(slot).ok()?, f64::from(s.time))
        })
        .collect()
}

/// The last clip `actor` played of `sequences`, whether it played out or
/// was stopped ([`held`]): none for one that played no clip. A sound with a
/// length started after it (the chain pull's pull sound, 13.25 s) isn't
/// one: `is_clip` says which are.
fn last_clip(
    world: &ScriptWorld,
    actor: Handle,
    is_clip: impl Fn(&Sequence) -> bool,
) -> Option<&Sequence> {
    world
        .sequences_on(actor)
        .into_iter()
        .rev()
        .map(|i| &world.sequences()[i])
        .find(|s| s.actor == actor && s.length > 0.0 && s.laid_over() && is_clip(s))
}

/// What a camera's rig holds with no clip on it (openspec AS.141): the last
/// clip its scripts played, at the time it reached. A rig has no idle: its
/// slot 0 is its first shot (`214_Recovered_Shot1.ma`, 3.13 s), which looped
/// under what hung on it, level 201's pod flying back 200 m before it let
/// him go, and between two shots it read no clip at all.
pub fn held<'p>(
    world: &ScriptWorld,
    actor: Handle,
    palette: &'p Palette,
) -> Option<(&'p Clip, f64)> {
    let s = last_clip(world, actor, |s| world.clip_of(s).is_some())?;
    let (_, slot) = world.clip_of(s)?;
    let end = f64::from(s.length) - 1e-3;
    palette.clip_at(u16::try_from(slot).ok()?, f64::from(s.time).min(end))
}

/// Whether `palette` is a camera's rig's: its model under `Models/Cameras`,
/// where every level's animator rig lives (`214_Recovered.mdl`,
/// `201_Intro.mdl`).
fn camera_rig(palette: &Palette) -> bool {
    camera_rig_model(&palette.owner)
}

/// Whether `model` is a camera's rig's, by the path a placement names it.
pub fn camera_rig_model(model: &str) -> bool {
    model.contains("/Models/Cameras/")
}

/// What a drawn actor's clips pose as the TV draws it (openspec AS.141):
/// [`playing`], and with none on it a camera's rig holds what [`held`] says,
/// and so does a placement with no script of its own (openspec AS.371,
/// [`ScriptWorld::scriptless`]: the chain pull's chain holds its pull clip's
/// end, the galleon docked on its node; stand-in ledger: `held-clip`),
/// where any other goes back to its idle. A card game's clone holds its
/// last clip too ([`holds_last_clip`]).
pub fn posing<'p>(
    world: &ScriptWorld,
    actor: Handle,
    palette: &'p Palette,
) -> Vec<(&'p Clip, f64)> {
    let mut on = playing(world, actor, palette);
    let holds_last = camera_rig(palette) || holds_last_clip(world, actor);
    if on.is_empty() && holds_last {
        on.extend(held(world, actor, palette));
    } else if !holds_last
        && world.scene_objects.binary_search(&actor).is_ok()
        && let Some(i) = played_out(world, actor)
        // Counted from the next note on: the step it plays out holds too.
        && world
            .scene_held
            .get(&actor)
            .filter(|h| h.0 == i)
            .is_none_or(|h| h.1 <= SCENE_HOLD_STEPS)
        && let Some(end) = played_out_end(world, i, palette)
    {
        on.insert(0, end);
    }
    on
}

/// The most steps a running cutscene's object holds a played-out one-shot's
/// last frame ([`note_scene_holds`], openspec AS.1742, AS.1820; stand-in
/// ledger: `scene-hold`): past them he goes back to his idle as off a
/// scene. Enough for a scene's hand-over to its next step (201's landing
/// pod: six steps from its landing's end to its grounded loop), short of a
/// pose standing frozen through a scene's lines (214's dock Mabu held his
/// sigh's end 26 s, Cali and Flynn theirs 5.6 s and 3 s, 208's Heavy
/// Biclops an axe wind-up's 5.3 s).
pub const SCENE_HOLD_STEPS: u32 = 12;

/// Each running cutscene object's played-out one-shot ([`played_out`]) and
/// how many steps running it has been his last, counted from `world`'s last
/// note: once a step, as the scripts' objects are read
/// ([`crate::scripts::add_scripted`]).
pub fn note_scene_holds(world: &mut ScriptWorld) {
    let mut next = std::collections::HashMap::new();
    for &a in &world.scene_objects {
        if let Some(i) = played_out(world, a) {
            let steps = world
                .scene_held
                .get(&a)
                .filter(|h| h.0 == i)
                .map_or(1, |h| h.1 + 1);
            next.insert(a, (i, steps));
        }
    }
    world.scene_held = next;
}

/// The one-shot whole clip last played on `actor`, by its sequence's index,
/// while it has played out and no whole clip has started on him since: none
/// for a loop, a clip a script or a whole clip stopped, or one with no
/// length.
fn played_out(world: &ScriptWorld, actor: Handle) -> Option<usize> {
    let whole = |s: &&Sequence| {
        s.actor == actor
            && s.kind == crate::scripts::ClipInfo::BASE
            && !s.layered
            && s.length > 0.0
            && world.clip_of(s).is_some()
    };
    let on = world.sequences_on(actor);
    let seqs = world.sequences();
    if on
        .iter()
        .map(|&i| &seqs[i])
        .filter(whole)
        .any(|s| s.plays())
    {
        return None;
    }
    let (i, s) = on
        .iter()
        .rev()
        .map(|&i| (i, &seqs[i]))
        .find(|(_, s)| whole(s))?;
    (s.done && !s.stopped && !s.looping).then_some(i)
}

/// The last frame of the played-out one-shot `i` ([`played_out`], openspec
/// AS.1742; stand-in ledger: `scene-hold`): what a running cutscene's
/// object holds under the rest until its next step plays the next, for at
/// most [`SCENE_HOLD_STEPS`]. A
/// scene's clips chain end to start (201's landing pod's landing ends on
/// its grounded loop's first frame, which the next scene plays six steps
/// later), and back at his idle between them the pod's sail rose and fell.
fn played_out_end<'p>(
    world: &ScriptWorld,
    i: usize,
    palette: &'p Palette,
) -> Option<(&'p Clip, f64)> {
    let s = world.sequences().get(i)?;
    let (_, slot) = world.clip_of(s)?;
    let end = f64::from(s.length) - 1e-3;
    palette.clip_at(u16::try_from(slot).ok()?, end)
}

/// Whether `actor`, with no clip playing on it, holds the last one's end
/// rather than going back to its idle: a placement with no script of its own
/// ([`ScriptWorld::scriptless`]), and a clone of the card game's streams
/// (openspec AS.672, the as-cards-pad review: a stone's stock turns over on
/// a one-shot clip, its other side its new owner's colour, and nothing
/// plays on it after; back at its idle every stone the opponent flipped
/// showed the player's colour again), and a clone of a level's scriptless
/// template (openspec AS.1150: 205's chain, cloned from `Titan_Chain` at
/// the peg, the galleon hung on its node; back at its idle the galleon went
/// out again), and an actor posed by others' scripts alone (openspec AS.3039,
/// [`ScriptWorld::posed_by_others`]: 208's pushable statue fell and stood up
/// again at its idle; the statue's script, on a reload with it pushed, plays
/// the fall alone and counts on its end holding). Stand-in ledger:
/// `held-clip`.
pub fn holds_last_clip(world: &ScriptWorld, actor: Handle) -> bool {
    world.scriptless(actor)
        || world.posed_by_others(actor)
        || world.scriptless_template_clone(actor)
        || crate::card_game::card_clone(world, actor)
}

/// The palette slot [`posing`] poses `actor` at last (the topmost clip):
/// the latest clip playing on it, else the one it holds; none at its idle.
/// What the tests read a stone's drawn side by, with no palette.
pub fn posed_slot(world: &ScriptWorld, actor: Handle) -> Option<u32> {
    let on = |s: &&Sequence| s.actor == actor && s.laid_over() && world.clip_of(s).is_some();
    let playing = world
        .sequences_on(actor)
        .into_iter()
        .rev()
        .map(|i| &world.sequences()[i])
        .filter(on)
        .find(|s| s.plays());
    let s = match playing {
        Some(s) => s,
        None if holds_last_clip(world, actor) => {
            last_clip(world, actor, |s| world.clip_of(s).is_some())?
        }
        None => return None,
    };
    world.clip_of(s).map(|(_, slot)| slot)
}

/// Where something hung on a hero's attach node is drawn, from where the
/// scripts hold it (openspec AS.1124): his nodes stay upright in the script
/// world (his lean is the engine's, never the script's, and what reads them
/// there, his colliders and launch points, plays as it did), while his body
/// is drawn leaned to his `up` on a slope; what hangs on him is drawn leaned
/// with it about his `pivot`. On the hub's stairs Chill leaned 31° and her
/// helmet and shield hung 0.8 m off her.
pub fn leaned(at: Vec3, turn: Quat, pivot: Vec3, up: Vec3) -> (Vec3, Quat) {
    let lean = Quat::from_rotation_arc(Vec3::Y, up);
    (pivot + lean * (at - pivot), lean * turn)
}

/// What poses an actor's attach nodes where nothing picks his locomotion
/// (the headless runs): his model (its skeleton and idle), the palette his
/// scripts play from, his model's attach list and his scale.
#[derive(Debug, Clone)]
pub struct Rig {
    pub model: Model,
    pub palette: Palette,
    pub nodes: AttachNodes,
    pub scale: f32,
}

impl Rig {
    /// `actor`'s nodes set on `world`: his idle at `idle` seconds with what
    /// his scripts play on him laid over it. [`ScriptWorld::place_hung`]
    /// then sets what hangs from them there.
    pub fn pose(&self, world: &mut ScriptWorld, actor: Handle, idle: f64) {
        let over = playing(world, actor, &self.palette);
        let base = [(&self.model.idle, idle, 1.0)];
        let nodes = posed(&self.model.skeleton, &self.nodes, &base, &over, self.scale);
        world.name_nodes(actor, &self.nodes);
        world.set_nodes(actor, nodes);
    }
}

#[cfg(test)]
mod tests {
    /// openspec AS.1124: what hangs on a hero is drawn leaned with him about
    /// his pivot; upright it's where the scripts hold it.
    #[test]
    fn what_hangs_on_him_leans_with_him_about_his_pivot() {
        let pivot = Vec3::new(1.0, 2.0, 3.0);
        let head = pivot + Vec3::new(0.0, 1.5, 0.2);
        let turn = Quat::from_rotation_y(0.4);
        assert_eq!(super::leaned(head, turn, pivot, Vec3::Y), (head, turn));
        let lean = Quat::from_rotation_x(31f32.to_radians());
        let (at, t) = super::leaned(head, turn, pivot, lean * Vec3::Y);
        assert!(at.distance(pivot + lean * (head - pivot)) < 1e-5, "{at}");
        assert!((at.distance(pivot) - head.distance(pivot)).abs() < 1e-5);
        assert!(at.distance(head) > 0.7, "off where the scripts hold it");
        assert!(t.angle_between(lean * turn) < 1e-3);
    }

    use guac_ir::model::{Joint, Transform};
    use guac_ir::nodes::AttachNode;
    use guac_ir::{DumpIdentity, Sha256};

    use super::*;

    fn identity() -> DumpIdentity {
        DumpIdentity {
            title_id: "BLUS30968".into(),
            app_ver: "01.00".into(),
            manifest_hash: Sha256([0; 32]),
        }
    }

    fn at(t: [f32; 3]) -> Transform {
        Transform {
            translation: t,
            ..Transform::IDENTITY
        }
    }

    fn joint(name: &str, parent: Option<u16>, t: [f32; 3]) -> Joint {
        Joint {
            name: name.into(),
            parent,
            reference: at(t),
            inverse_bind: [[0.0; 4]; 4],
        }
    }

    /// A root, a shoulder 1 m up and a palm 0.5 m along +Z from it; the
    /// attach list's node 0 on the palm 0.1 m further, node 1 on the
    /// model's origin and node 2 on a bone the skeleton lacks.
    fn rig() -> (Skeleton, AttachNodes) {
        let skeleton = Skeleton {
            joints: vec![
                joint("J_root", None, [0.0; 3]),
                joint("J_shoulder", Some(0), [0.0, 1.0, 0.0]),
                joint("J_palm_L", Some(1), [0.0, 0.0, 0.5]),
            ],
        };
        let node = |bone: &str, joint, t| AttachNode {
            name: None,
            bone: Some(bone.into()),
            joint,
            offset: at(t),
        };
        let nodes = AttachNodes {
            identity: identity(),
            load_file: "009_Eruptor".into(),
            nodes: vec![
                node("J_palm_L", Some(2), [0.0, 0.0, 0.1]),
                node("*root*", None, [0.0, 0.2, 0.0]),
                node("J_gone", Some(9), [1.0, 1.0, 1.0]),
            ],
        };
        (skeleton, nodes)
    }

    /// A clip of `seconds` that swings the shoulder from where it rests to
    /// 0.5 m left of it, linearly over its two frames.
    fn swing() -> Clip {
        use guac_ir::clip::{RotationTrack, Track, VecSpline, VecTrack};
        Clip {
            name: "Swing.ma".into(),
            duration: 1.0,
            frame_duration: 1.0,
            frames: 2,
            tracks: vec![Track {
                joint: 1,
                translation: VecTrack {
                    constant: [0.0, 1.0, 0.0],
                    spline: Some(VecSpline {
                        channels: [true, false, false],
                        degree: 1,
                        knots: vec![0, 0, 1, 1],
                        points: vec![[0.0, 0.0, 0.0], [0.5, 0.0, 0.0]],
                    }),
                },
                rotation: RotationTrack::Constant([0.0, 0.0, 0.0, 1.0]),
                scale: VecTrack {
                    constant: [1.0; 3],
                    spline: None,
                },
            }],
        }
    }

    /// openspec AS.141: a rig holds the last clip it played, played out or
    /// stopped, not a sound's sequence on it or a clip of another actor's.
    #[test]
    fn the_clip_a_rig_holds_is_its_last() {
        let sequence = |actor: Handle, length: f32, time: f32, done: bool| Sequence {
            actor,
            template: guac_script::Value::Null,
            length,
            time,
            rate: 100.0,
            looping: false,
            stopped: false,
            done,
            blend: 100.0,
            kind: 0,
            layered: false,
            allow_restart: false,
            ping_pong: false,
            back: false,
        };
        let mut played = vec![
            sequence(7, 3.0, 3.0, true),
            sequence(7, 2.0, 1.5, false),
            sequence(7, 0.0, 0.0, true),
            sequence(8, 4.0, 4.0, true),
        ];
        played[1].stopped = true;
        use crate::scripts::{Files, headless_objects};
        use std::collections::HashMap;
        let mut world = ScriptWorld::new(
            &Files::default(),
            &HashMap::new(),
            headless_objects(&HashMap::new()),
        );
        world.sequences = played;
        assert_eq!(last_clip(&world, 7, |_| true).map(|s| s.time), Some(1.5));
        assert!(last_clip(&world, 9, |_| true).is_none());
        // One his locomotion's weights pose isn't laid over him.
        world.sequences[1].layered = true;
        assert_eq!(last_clip(&world, 7, |_| true).map(|s| s.time), Some(3.0));
    }

    /// openspec AS.371: a placement with no script of its own holds the
    /// last clip others' scripts played on it, at its end, once nothing
    /// plays on it (the chain pull's chain, the galleon on its node 0), and
    /// so does a clone of its template, a file's template with no script
    /// (AS.1150: the chain 205's peg spawns off it); one with a script, and
    /// a clone of it, go back to their idle. The scriptless actors something
    /// hangs on are listed, while they're on.
    #[test]
    fn a_scriptless_placement_holds_its_last_clip() {
        use crate::script_engine::{Actor, Object, Sequence};
        use crate::scripts::{Files, Placed, headless_handles, headless_objects};
        let chain = guac_script::Obj { unit: 5, index: 1 };
        let grunt = guac_script::Obj { unit: 5, index: 2 };
        let peg = guac_script::Obj { unit: 5, index: 3 };
        let rope = guac_script::Obj { unit: 5, index: 4 };
        let files = Files {
            placed: vec![
                Placed::named(chain, "Titan_Chain", None, 5),
                Placed::named(grunt, "Grunt", Some("C:/x/Grunt.ai"), 4),
                Placed::named(peg, "Peg", Some("C:/x/Peg.ai"), 5),
                Placed::named(rope, "Rope", None, 4),
            ],
            ..Files::default()
        };
        let handles = headless_handles(&files);
        let mut world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        let (c, g, clone) = (handles[&chain], handles[&grunt], 990);
        world.actors.insert(
            clone,
            Actor {
                template: Some(chain),
                ..Actor::blank()
            },
        );
        assert!(world.scriptless(c));
        assert!(!world.scriptless(g) && !world.scriptless(clone));
        let palette = Palette {
            identity: identity(),
            owner: "C:/tfb/Content/Models/characters/TitanChain.mdl".into(),
            slots: 3,
            entries: (0..3u16)
                .map(|slot| guac_ir::palette::PaletteSlot {
                    slot,
                    name: None,
                    label: None,
                    entry: guac_ir::palette::SlotEntry::Clip {
                        additive: false,
                        partial: false,
                        layered: false,
                        motion_extraction: 0,
                        clip: Clip {
                            name: format!("pull{slot}.ma"),
                            ..swing()
                        },
                    },
                })
                .collect(),
            refused: Vec::new(),
        };
        for actor in [c, g, clone] {
            for (slot, time) in [(1, 0.4), (2, 1.0)] {
                let template = world.objs.value(Object::Clip {
                    template: chain,
                    slot,
                });
                world.sequences.push(Sequence {
                    actor,
                    template,
                    length: 1.0,
                    time,
                    rate: 100.0,
                    looping: false,
                    stopped: false,
                    done: true,
                    blend: 100.0,
                    kind: 0,
                    layered: false,
                    allow_restart: false,
                    ping_pong: false,
                    back: false,
                });
            }
        }
        // The pull's sound, started on the chain after its last clip, isn't
        // one it holds.
        world.sequences.push(Sequence {
            template: guac_script::Value::Null,
            length: 13.25,
            time: 13.25,
            ..world.sequences[0].clone()
        });
        let held = posing(&world, c, &palette);
        assert_eq!(held.len(), 1, "the chain holds its pull");
        assert_eq!(held[0].0.name, "pull2.ma");
        assert!((held[0].1 - 0.999).abs() < 1e-6, "{}", held[0].1);
        assert!(posing(&world, g, &palette).is_empty(), "his script's");
        let held = posing(&world, clone, &palette);
        assert_eq!(held.len(), 1, "the template's clone holds its pull");
        assert_eq!(held[0].0.name, "pull2.ma");
        // A clone of the scripted one goes back to its idle.
        world.actors.get_mut(&clone).unwrap().template = Some(grunt);
        assert!(posing(&world, clone, &palette).is_empty(), "his clone");
        // So does a clone of a scripted template, and of a scriptless live
        // placement (AS.1150's widening reaches a scriptless template alone).
        for (t, what) in [(peg, "a scripted template's"), (rope, "a live placement's")] {
            world.actors.get_mut(&clone).unwrap().template = Some(t);
            assert!(posing(&world, clone, &palette).is_empty(), "{what} clone");
        }
        // What hangs on the chain's node rides its pose; one hung on the
        // grunt doesn't list him.
        let (boat, other) = (991, 992);
        for (h, on) in [(boat, c), (other, g)] {
            let attach = world.objs.value(Object::Node(on, 0));
            world.actors.insert(
                h,
                Actor {
                    attach,
                    ..Actor::blank()
                },
            );
        }
        assert_eq!(world.scriptless_hung_on(), [c]);
        world.actors.get_mut(&c).unwrap().removed = true;
        assert!(world.scriptless_hung_on().is_empty(), "taken off");
    }

    /// openspec AS.3039: an actor whose script starts no clip anywhere (208's
    /// statue's base, `Titan_Pushable_Statue_Animation.ai`) holds the end of
    /// the one-shot another script played on it (the statue's fall), where
    /// one whose script can start clips goes back to its idle, and so does
    /// it while it's in a running cutscene or before the program is read.
    #[test]
    fn an_actor_posed_by_others_alone_holds_its_fall() {
        use crate::script_engine::{Actor, Object, Sequence};
        use crate::scripts::{Files, Placed, headless_handles, headless_objects};
        const BASE: &str = "C:/x/Statue_Animation.ai";
        let base = guac_script::Obj { unit: 5, index: 1 };
        let grunt = guac_script::Obj { unit: 5, index: 2 };
        let files = Files {
            placed: vec![
                Placed::named(base, "Statue_Base", Some(BASE), 5),
                Placed::named(grunt, "Grunt", Some("C:/x/Grunt.ai"), 5),
            ],
            ..Files::default()
        };
        let handles = headless_handles(&files);
        let mut world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        let (clone, other) = (990, 991);
        for (h, t) in [(clone, base), (other, grunt)] {
            world.actors.insert(
                h,
                Actor {
                    template: Some(t),
                    ..Actor::blank()
                },
            );
        }
        let palette = Palette {
            identity: identity(),
            owner: "C:/x/Statue.mdl".into(),
            slots: 2,
            entries: (0..2u16)
                .map(|slot| guac_ir::palette::PaletteSlot {
                    slot,
                    name: None,
                    label: None,
                    entry: guac_ir::palette::SlotEntry::Clip {
                        additive: false,
                        partial: false,
                        layered: false,
                        motion_extraction: 0,
                        clip: Clip {
                            name: format!("fall{slot}.ma"),
                            ..swing()
                        },
                    },
                })
                .collect(),
            refused: Vec::new(),
        };
        for actor in [clone, other] {
            let template = world.objs.value(Object::Clip {
                template: base,
                slot: 1,
            });
            world.sequences.push(Sequence {
                actor,
                template,
                length: 1.0,
                time: 1.0,
                rate: 100.0,
                looping: false,
                stopped: false,
                done: true,
                blend: 100.0,
                kind: 0,
                layered: false,
                allow_restart: false,
                ping_pong: false,
                back: false,
            });
        }
        assert!(posing(&world, clone, &palette).is_empty(), "not yet read");
        world.clipless_scripts = Some([BASE.to_owned()].into_iter().collect());
        let held = posing(&world, clone, &palette);
        assert_eq!(held.len(), 1, "the base holds its fall");
        assert_eq!(held[0].0.name, "fall1.ma");
        assert!((held[0].1 - 0.999).abs() < 1e-6, "{}", held[0].1);
        assert_eq!(posed_slot(&world, clone), Some(1));
        assert!(posing(&world, other, &palette).is_empty(), "his own clips");
        world.scene_objects = vec![clone];
        assert!(world.scene_objects.contains(&clone));
        assert!(!world.posed_by_others(clone), "a scene's object");
        world.scene_objects.clear();
        world.actors.get_mut(&clone).unwrap().removed = true;
        assert!(!world.posed_by_others(clone), "taken off");
    }

    /// openspec AS.1742: a running cutscene's object holds the last frame
    /// of a one-shot whole clip it played out until a whole clip plays on
    /// it again (201's landing pod between its landing and the next scene's
    /// grounded loop); off the cutscene's objects he goes back to his idle,
    /// and so does one whose one-shot a script or a whole clip stopped.
    #[test]
    fn a_scenes_object_holds_its_played_out_one_shot() {
        use crate::script_engine::{Object, Sequence};
        use crate::scripts::{Files, Placed, headless_handles, headless_objects};
        let pod = guac_script::Obj { unit: 5, index: 1 };
        let files = Files {
            placed: vec![Placed::named(pod, "Pod", Some("C:/x/Pod.ai"), 4)],
            ..Files::default()
        };
        let handles = headless_handles(&files);
        let mut world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        let p = handles[&pod];
        let palette = Palette {
            identity: identity(),
            owner: "C:/x/Pod.mdl".into(),
            slots: 3,
            entries: (0..3u16)
                .map(|slot| guac_ir::palette::PaletteSlot {
                    slot,
                    name: None,
                    label: None,
                    entry: guac_ir::palette::SlotEntry::Clip {
                        additive: false,
                        partial: false,
                        layered: false,
                        motion_extraction: 0,
                        clip: Clip {
                            name: format!("clip{slot}.ma"),
                            ..swing()
                        },
                    },
                })
                .collect(),
            refused: Vec::new(),
        };
        let push = |world: &mut ScriptWorld, slot: u32, looping: bool, done: bool| {
            let template = world.objs.value(Object::Clip {
                template: pod,
                slot,
            });
            world.sequences.push(Sequence {
                actor: p,
                template,
                length: 1.0,
                time: if done { 1.0 } else { 0.25 },
                rate: 100.0,
                looping,
                stopped: false,
                done,
                blend: 100.0,
                kind: 0,
                layered: false,
                allow_restart: false,
                ping_pong: false,
                back: false,
            });
            world.sequences.len() - 1
        };
        // His glide (a loop a whole clip stopped), then his landing played out.
        let glide = push(&mut world, 0, true, false);
        world.sequences[glide].stopped = true;
        let landing = push(&mut world, 1, false, true);
        assert!(
            posing(&world, p, &palette).is_empty(),
            "off the scene: idle"
        );
        world.scene_objects = vec![p];
        // The step it plays out, before a note counts it: held.
        assert_eq!(posing(&world, p, &palette).len(), 1, "held at once");
        note_scene_holds(&mut world);
        let held = posing(&world, p, &palette);
        assert_eq!(held.len(), 1, "the scene's object holds it");
        assert_eq!(held[0].0.name, "clip1.ma");
        assert!(
            (held[0].1 - 0.999).abs() < 1e-6,
            "its last frame: {}",
            held[0].1
        );
        // openspec AS.1820: for at most SCENE_HOLD_STEPS steps, then his idle.
        for _ in 1..SCENE_HOLD_STEPS {
            note_scene_holds(&mut world);
        }
        assert_eq!(posing(&world, p, &palette).len(), 1, "held to the bound");
        note_scene_holds(&mut world);
        assert!(
            posing(&world, p, &palette).is_empty(),
            "back to his idle past the bound"
        );
        world.scene_held.clear();
        note_scene_holds(&mut world);
        assert_eq!(posing(&world, p, &palette).len(), 1, "a fresh hold");
        // Its next step's loop plays: that alone.
        let grounded = push(&mut world, 2, true, false);
        let on = posing(&world, p, &palette);
        assert_eq!(on.len(), 1);
        assert_eq!(on[0].0.name, "clip2.ma", "the next whole clip");
        // The landing stopped rather than played out: no hold.
        world.sequences[grounded].stopped = true;
        world.sequences[landing].stopped = true;
        assert!(posing(&world, p, &palette).is_empty(), "a stopped one-shot");
        // A loop last, stopped: no hold either.
        world.sequences[landing].stopped = false;
        let looped = push(&mut world, 0, true, false);
        world.sequences[looped].stopped = true;
        assert!(
            posing(&world, p, &palette).is_empty(),
            "a stopped loop last"
        );
    }

    #[test]
    fn a_node_rides_its_bone_through_the_clip_at_the_actors_scale() {
        let (skeleton, mut nodes) = rig();
        // The palm's node turned a quarter about +Y on it: its turn, which
        // doesn't move it.
        let s = std::f32::consts::FRAC_1_SQRT_2;
        nodes.nodes[0].offset.rotation = [0.0, s, 0.0, s];
        let clip = swing();
        let rest = posed(&skeleton, &nodes, &[], &[], 1.5);
        let to = |v: [f32; 3]| Vec3::from_array(v) * 1.5;
        assert!(
            rest[0].at.distance(to([0.0, 1.0, 0.6])) < 1e-6,
            "{:?}",
            rest[0]
        );
        let quarter = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        assert!(rest[0].turn.angle_between(quarter) < 1e-5, "{:?}", rest[0]);
        assert!(
            rest[1].at.distance(to([0.0, 0.2, 0.0])) < 1e-6,
            "{:?}",
            rest[1]
        );
        assert_eq!(
            rest[2],
            NodePose::at(Vec3::ZERO),
            "a joint the skeleton lacks: the pivot, turned as the actor"
        );
        // Half way through the swing laid over the rest, the palm 0.25 m
        // left; the node on the origin doesn't move.
        let half = posed(&skeleton, &nodes, &[], &[(&clip, 0.5)], 1.5);
        assert!(
            half[0].at.distance(to([0.25, 1.0, 0.6])) < 1e-6,
            "{:?}",
            half[0]
        );
        assert_eq!(half[1], rest[1]);
        // Under a base clip at full weight the same: the over clip tracks
        // the shoulder, so the base sets nothing it moves.
        let based = posed(
            &skeleton,
            &nodes,
            &[(&clip, 0.0, 1.0)],
            &[(&clip, 0.5)],
            1.5,
        );
        assert!(based[0].at.distance(half[0].at) < 1e-6);
        // With nothing laid over it the base clip moves the palm, at the
        // base's own time: three quarters through, 0.375 m left.
        let base_only = posed(&skeleton, &nodes, &[(&clip, 0.75, 1.0)], &[], 1.0);
        assert!(
            base_only[0].at.distance(Vec3::new(0.375, 1.0, 0.6)) < 1e-6,
            "{:?}",
            base_only[0]
        );
    }

    /// AH.49: what his scripts play is laid over his locomotion's weighted
    /// clips, not among them: a throw (partial) and a whole clip his
    /// scripts play are laid over, oldest first; his idle, walk and run (base
    /// clips the locomotion set the layered bit on) and a lean (additive)
    /// aren't, nor anything stopped or played out.
    #[test]
    fn what_is_laid_over_leaves_out_his_locomotions_clips() {
        use crate::script_engine::{Object, Sequence};
        use crate::scripts::{Files, headless_objects};
        use std::collections::HashMap;
        let files = Files {
            lights: HashMap::new(),
            emitters: HashMap::new(),
            placed: Vec::new(),
            ids: HashMap::new(),
            points: HashMap::new(),
            turns: HashMap::new(),
        };
        let handles = HashMap::new();
        let mut world = ScriptWorld::new(&files, &handles, headless_objects(&handles));
        let template = guac_script::Obj { unit: 3, index: 9 };
        let clip = |name: &str| Clip {
            name: name.into(),
            ..swing()
        };
        let palette = Palette {
            identity: identity(),
            owner: "009_Eruptor".into(),
            slots: 6,
            entries: (0..6u16)
                .map(|slot| guac_ir::palette::PaletteSlot {
                    slot,
                    name: None,
                    label: None,
                    entry: guac_ir::palette::SlotEntry::Clip {
                        additive: slot == 4,
                        partial: slot == 2,
                        layered: false,
                        motion_extraction: 0,
                        clip: clip(&format!("clip{slot}.ma")),
                    },
                })
                .collect(),
            refused: Vec::new(),
        };
        let sequence = |world: &mut ScriptWorld, slot: u32, kind: u8, layered: bool, done: bool| {
            let template = world.objs.value(Object::Clip { template, slot });
            world.sequences.push(Sequence {
                actor: 7,
                template,
                length: 1.0,
                time: 0.25 * slot as f32 / 4.0,
                rate: 100.0,
                looping: false,
                stopped: false,
                done,
                blend: 100.0,
                kind,
                layered,
                allow_restart: false,
                ping_pong: false,
                back: false,
            });
        };
        sequence(&mut world, 0, 0, true, false); // his idle
        sequence(&mut world, 1, 0, true, false); // his walk
        sequence(&mut world, 2, 1, false, false); // a throw
        sequence(&mut world, 3, 0, false, false); // a whole clip
        sequence(&mut world, 4, 2, true, false); // a lean
        sequence(&mut world, 5, 1, false, true); // a throw played out
        let names: Vec<&str> = playing(&world, 7, &palette)
            .iter()
            .map(|(c, _)| c.name.as_str())
            .collect();
        assert_eq!(names, ["clip2.ma", "clip3.ma"]);
        // AS.78: a clip past one block in slot 3 plays the block its time
        // is in, at the time within it (two 1 s blocks; 1.5 s in is the
        // second's half way), and a node rides that block's swing.
        let mut long = palette.clone();
        long.entries[3].entry = guac_ir::palette::SlotEntry::Blocks {
            additive: false,
            partial: false,
            layered: false,
            motion_extraction: 0,
            clip: guac_ir::clip::Blocks {
                name: "Long.ma".into(),
                duration: 2.0,
                frame_duration: 1.0,
                frames: 3,
                blocks: vec![clip("first.ma"), clip("second.ma")],
            },
        };
        world.sequences[3].time = 1.5;
        let played: Vec<(&str, f64)> = playing(&world, 7, &long)
            .iter()
            .map(|(c, t)| (c.name.as_str(), *t))
            .collect();
        assert_eq!(played, [("clip2.ma", 0.125), ("second.ma", 0.5)]);
        let (skeleton, nodes) = rig();
        let over = playing(&world, 7, &long);
        let node = posed(&skeleton, &nodes, &[], &over[1..], 1.0);
        assert!(
            node[0].at.distance(Vec3::new(0.25, 1.0, 0.6)) < 1e-6,
            "{:?}",
            node[0]
        );
        // AS.141: what plays poses a camera's rig too; with its clips over
        // it holds the last one's end, and anything else goes to its idle.
        let mut cam = long.clone();
        cam.owner = "C:/tfb/Content/Models/Cameras/SKY2_cinematics/201_Intro.mdl".into();
        assert_eq!(posing(&world, 7, &cam).len(), 2);
        for s in &mut world.sequences {
            s.done = true;
        }
        world.sequences[5].time = 1.0;
        assert!(posing(&world, 7, &long).is_empty());
        let end = posing(&world, 7, &cam);
        assert_eq!(end.len(), 1);
        assert_eq!(end[0].0.name, "clip5.ma");
        assert!((end[0].1 - 0.999).abs() < 1e-6, "{}", end[0].1);
    }
}
