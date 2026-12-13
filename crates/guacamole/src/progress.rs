//! The TV's half of a figure's progress (openspec AH.1, design decision 8):
//! each figure on the portal with the values the TV holds for it, handed to
//! the server's latest-wins map whenever they change, in whole when the
//! figure leaves the portal or the level ends. The quit's flush is `main`'s,
//! once the app has exited. Once the extract's progression tables are in
//! (AH.2), what a figure holds stops at the game's caps on the TV too, so
//! nothing past them is sent or carried on.
//!
//! What changes the values (AH.23):
//! - The hero's figure in his scripts ([`crate::hero_scripts`]): his tag's
//!   words are made from his slot's values when his scripts join, and the
//!   experience and gold the scripts leave in them are read back after every
//!   step ([`Earning::earned`]), under the generation they were made from:
//!   values from before an edit or a reset are dropped.
//! - Playtime ([`count_playtime`]): each figure on the portal counts its own
//!   time there while a level shows, in play, paused, held under an alert
//!   and with no hero in it alike, as the original's save control counts it
//!   on a timer that runs with every game frame (AH.11). The original folds
//!   that time into the figure's words only at its tag writes, which don't
//!   run here, so the words keep the playtime they were made with and the
//!   map gets the count (stand-in ledger: `playtime`).
//!
//! - The hat he wears (openspec AS.2106): the scripts' `pp_Hat` word,
//!   which the row keeps beside the values. He comes in wearing what the
//!   session last left on him, else what his placement read off the row
//!   (a word the disc has no hat for comes in bare); it goes in his tag at
//!   his join and his spawn equips it. Once the scripts move it (a yes at a
//!   box, a hat taken off) it goes to the server with the rest, and only
//!   then, so a word he came in bare over is never written away.
//!
//! A figure placed with no profile unlocked earns too, its values starting
//! fresh, but they go nowhere and are dropped when it leaves the portal.

use std::collections::HashMap;
use std::time::Duration;

use bevy::prelude::*;
use guac_server::instances::PlacedHats;
use guac_server::progress::{ProgressSink, ProgressionSlot};
use guacamole::figure::{Tag, Values};
use skylander_core::{FigureId, SLOT_COUNT};
use skylander_rpcs3_control::{FigureProgress, Placement};

use crate::cards::PortalChanged;
use crate::driver::PortalChange;
use crate::play::Play;

/// The server's end of the map; absent when the server never came up.
#[derive(Resource, Clone)]
pub struct ProgressOut(pub ProgressSink);

/// The server's progression slot, which the extraction fills (AH.2): the
/// caps the TV holds every figure's values to once it's filled. Absent when
/// the server never came up.
#[derive(Resource, Clone)]
pub struct ProgressionIn(pub ProgressionSlot);

/// Whatever ends the level writes this, so every figure's values go in whole.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelEnded;

/// Made when a figure is placed, dropped when it leaves. `progress` is the
/// TV's; the server's row lags it until the drain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Earner {
    /// The placing profile; `None` when no profile was unlocked.
    pub profile_id: Option<String>,
    pub figure_id: FigureId,
    /// The toy and its subtype, as its tag names them.
    pub toy_id: u32,
    pub subtype: u32,
    /// The serial its tag stands under: one per (profile, figure) for the
    /// session, as a toy's own serial is one per toy.
    pub serial: u32,
    pub progress: FigureProgress,
    /// The hat his figure wears (`pp_Hat`'s word, openspec AS.2105): what a
    /// yes at a hat box writes into his words, read back as the experience
    /// is, and put in his words at every join so his spawn equips it. Kept
    /// beside the server's values, which are the product's shape; the store
    /// keeps it in its own column (AS.2106).
    pub hat: u32,
    /// The scripts moved `hat` off what he came in wearing (this session),
    /// so it goes to the server: until then the row's word stands.
    hat_moved: bool,
    /// What the server was last handed.
    sent: FigureProgress,
    sent_hat: Option<u32>,
    /// Its playtime as it arrived, and its time on the portal since while a
    /// level showed.
    playtime_at: u32,
    played: Duration,
}

impl Earner {
    /// The hat the server is handed: his once the scripts moved it.
    fn hat_out(&self) -> Option<u32> {
        self.hat_moved.then_some(self.hat)
    }

    /// The tag its figure's words are made from (AH.23): its toy, its
    /// serial and its values now.
    pub fn tag(&self) -> Tag {
        Tag {
            toy_id: self.toy_id,
            subtype: self.subtype,
            serial: self.serial,
            values: Values {
                xp: self.progress.xp,
                gold: self.progress.gold,
                playtime_secs: self.progress.playtime_secs,
                hat: self.hat,
            },
        }
    }
}

/// Per slot, the figure earning on it.
#[derive(Resource, Default, Debug)]
pub struct Earning {
    pub slots: [Option<Earner>; SLOT_COUNT],
    /// What each (profile, figure) last held, kept across a removal. Put back
    /// under the same generation it carries on from these, which can be ahead
    /// of the row it was placed from; a newer generation (an edit or a reset)
    /// starts from the row.
    held: HashMap<(String, FigureId), FigureProgress>,
    /// The hat each (profile, figure) last wore, under the generation it
    /// wore it in, and whether the scripts moved it this session (openspec
    /// AS.2105): put back with it, so a hat stays on through a lift, a swap
    /// and a new level for the session; an edit or a reset since starts it
    /// from the row.
    held_hats: HashMap<(String, FigureId), HeldHat>,
    /// Each (profile or none, figure)'s serial for the session.
    serials: HashMap<(Option<String>, FigureId), u32>,
    /// What a hero whose figure came off under a scene's lock earned, to
    /// hand the server next (openspec AS.112).
    earned_off: Vec<(String, FigureId, FigureProgress, Option<u32>)>,
}

/// A hat kept across a removal ([`Earning`]'s `held_hats`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HeldHat {
    hat: u32,
    generation: i64,
    moved: bool,
}

/// The hat a figure comes in wearing off its row's word: the word, when the
/// disc has a hat for it ([`guacamole::hats::wearable`]); bare otherwise (a
/// later game's word, a hand-edited row), the row keeping it.
fn row_hat(word: u32) -> u32 {
    if guacamole::hats::wearable(word) {
        word
    } else {
        if word != 0 {
            warn!(
                word,
                "a figure's saved hat names none of the disc's: he comes in bare"
            );
        }
        0
    }
}

impl Earning {
    /// The slot's figure left: an owned one's values go to the server in
    /// whole; an ownerless one's go nowhere.
    fn leave(&mut self, slot: usize, out: Option<&ProgressSink>) {
        let Some(e) = self.slots[slot].take() else {
            return;
        };
        let hat = e.hat_out();
        let Some(profile_id) = e.profile_id else {
            return;
        };
        if let Some(out) = out {
            out.send_final(&profile_id, &e.figure_id, e.progress, hat);
        }
        self.held_hats.insert(
            (profile_id.clone(), e.figure_id.clone()),
            HeldHat {
                hat: e.hat,
                generation: e.progress.generation,
                moved: e.hat_moved,
            },
        );
        self.held.insert((profile_id, e.figure_id), e.progress);
    }

    /// The slot's figure arrived; `placed` is what its placement read off
    /// the row of its hat (absent with no server).
    fn arrive(&mut self, slot: usize, placement: &Placement, placed: Option<&PlacedHats>) {
        let profile_id = placement.owner.as_ref().map(|o| o.profile_id.clone());
        let progress = match &placement.owner {
            Some(owner) => {
                let key = (owner.profile_id.clone(), placement.figure_id.clone());
                match self.held.get(&key) {
                    Some(held) if held.generation == owner.progress.generation => *held,
                    _ => owner.progress,
                }
            }
            // Fresh for the session alone.
            None => FigureProgress::default(),
        };
        // The session's, else the row's as the placement read it, under the
        // owner's generation alone (AS.2106).
        let (hat, hat_moved) = match &placement.owner {
            Some(o) => {
                let key = (o.profile_id.clone(), placement.figure_id.clone());
                match self.held_hats.get(&key) {
                    Some(h) if h.generation == o.progress.generation => (h.hat, h.moved),
                    _ => {
                        let word = placed.and_then(|p| {
                            p.get(
                                &o.profile_id,
                                placement.figure_id.as_str(),
                                o.progress.generation,
                            )
                        });
                        (row_hat(word.unwrap_or(0)), false)
                    }
                }
            }
            None => (0, false),
        };
        let next = self.serials.len() as u32 + 1;
        let serial = *self
            .serials
            .entry((profile_id.clone(), placement.figure_id.clone()))
            .or_insert(next);
        self.slots[slot] = Some(Earner {
            profile_id,
            figure_id: placement.figure_id.clone(),
            toy_id: placement.toy_type.get(),
            subtype: u32::from(placement.variant.0),
            serial,
            progress,
            hat,
            hat_moved,
            sent: progress,
            sent_hat: if hat_moved { Some(hat) } else { None },
            playtime_at: progress.playtime_secs,
            played: Duration::ZERO,
        });
    }

    /// The experience and gold the slot's figure's words hold after a step
    /// (AH.23), made from its values under `generation`: false, and nothing
    /// changed, when the slot's figure is under another generation now (an
    /// edit or a reset came since) or has left.
    pub fn earned(&mut self, slot: usize, values: Values, generation: i64) -> bool {
        match self.slots.get_mut(slot).and_then(Option::as_mut) {
            Some(e) if e.progress.generation == generation => {
                e.progress.xp = values.xp;
                e.progress.gold = values.gold;
                if values.hat != e.hat {
                    e.hat_moved = true;
                    e.hat = values.hat;
                }
                true
            }
            _ => false,
        }
    }

    /// The values the TV holds for the hero's figure, `placement` on
    /// `slot`: the slot's, or with his figure lifted under a scene's lock
    /// (openspec AS.112) what's kept for that figure, which
    /// [`Earning::earned_off`] goes on writing, so the HUD and the report
    /// don't fall back to the row he was first placed with (and a level he
    /// earned since doesn't rise again when it's back). None with neither.
    pub fn hero_progress(
        &self,
        slot: usize,
        placement: &Placement,
        lifted: bool,
    ) -> Option<FigureProgress> {
        if !lifted {
            return self.slots.get(slot)?.as_ref().map(|e| e.progress);
        }
        let owner = placement.owner.as_ref()?;
        self.held
            .get(&(owner.profile_id.clone(), placement.figure_id.clone()))
            .filter(|h| h.generation == owner.progress.generation)
            .copied()
    }

    /// [`Earning::earned`] for a hero whose figure, `placement`, came off
    /// under a scene's lock and who stands in the level still (openspec
    /// AS.112): onto what's kept for that figure, whoever stands in his slot
    /// now, so what the scene pays him reaches his own row and his figure
    /// put back carries on from it. False, and nothing changed, under
    /// another generation or for a figure no profile owns.
    pub fn earned_off(&mut self, placement: &Placement, values: Values, generation: i64) -> bool {
        let Some(owner) = &placement.owner else {
            return false;
        };
        let key = (owner.profile_id.clone(), placement.figure_id.clone());
        match self.held.get_mut(&key) {
            Some(held) if held.generation == generation => {
                let was = self.held_hats.get(&key).copied();
                let moved = was.map_or(values.hat != 0, |h| h.moved || h.hat != values.hat);
                self.held_hats.insert(
                    key.clone(),
                    HeldHat {
                        hat: values.hat,
                        generation,
                        moved,
                    },
                );
                let hat_changed = was.map(|h| h.hat) != Some(values.hat);
                if (held.xp, held.gold) != (values.xp, values.gold) || hat_changed {
                    held.xp = values.xp;
                    held.gold = values.gold;
                    let hat = moved.then_some(values.hat);
                    self.earned_off.push((key.0, key.1, *held, hat));
                }
                true
            }
            _ => false,
        }
    }
}

pub struct ProgressPlugin;

impl Plugin for ProgressPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Earning>()
            .add_message::<LevelEnded>()
            .add_systems(
                Update,
                (
                    follow_portal,
                    count_playtime,
                    send_changes,
                    flush_at_level_end,
                )
                    .chain(),
            );
    }
}

/// A placement over an occupied slot arrives as one `Placed`: the old figure
/// leaves first.
fn follow_portal(
    mut heard: MessageReader<PortalChanged>,
    mut earning: ResMut<Earning>,
    out: Option<Res<ProgressOut>>,
) {
    let out = out.as_deref().map(|o| &o.0);
    let placed = out.map(ProgressSink::placed_hats);
    for PortalChanged(change) in heard.read() {
        match change {
            PortalChange::Placed { slot, placement } => {
                earning.leave(slot.as_usize(), out);
                earning.arrive(slot.as_usize(), placement, placed.as_ref());
            }
            PortalChange::Cleared { slot } => earning.leave(slot.as_usize(), out),
        }
    }
}

/// Every figure on the portal counts its own time there while a level shows
/// (the module docs), on the TV's real clock, so a pause or a hold counts
/// as play does.
fn count_playtime(time: Res<Time<Real>>, play: Option<Res<Play>>, mut earning: ResMut<Earning>) {
    if !play.is_some_and(|p| p.started()) {
        return;
    }
    let dt = time.delta();
    for e in earning.slots.iter_mut().flatten() {
        e.played += dt;
        let secs = u32::try_from(e.played.as_secs()).unwrap_or(u32::MAX);
        e.progress.playtime_secs = e.playtime_at.saturating_add(secs);
    }
}

/// Holds each figure's values to the game's caps, then hands over whatever
/// changed since the last frame, latest wins.
fn send_changes(
    mut earning: ResMut<Earning>,
    out: Option<Res<ProgressOut>>,
    progression: Option<Res<ProgressionIn>>,
) {
    if let Some(caps) = progression.and_then(|p| p.0.get()).map(|p| p.caps()) {
        for e in earning.slots.iter_mut().flatten() {
            (e.progress.xp, e.progress.gold) = caps.clamp(e.progress.xp, e.progress.gold);
        }
    }
    let Some(out) = out else {
        earning.earned_off.clear();
        return;
    };
    for (profile_id, figure_id, progress, hat) in earning.earned_off.drain(..) {
        out.0.send(&profile_id, &figure_id, progress, hat);
    }
    for e in earning.slots.iter_mut().flatten() {
        let Some(profile_id) = &e.profile_id else {
            continue;
        };
        let hat = e.hat_out();
        if e.progress != e.sent || hat != e.sent_hat {
            out.0.send(profile_id, &e.figure_id, e.progress, hat);
            e.sent = e.progress;
            e.sent_hat = hat;
        }
    }
}

fn flush_at_level_end(mut ended: MessageReader<LevelEnded>, out: Option<Res<ProgressOut>>) {
    if ended.read().count() > 0
        && let Some(out) = out
    {
        out.0.flush();
    }
}

#[cfg(test)]
mod tests {
    use guac_server::progress::Sent;
    use skylander_core::SlotIndex;
    use skylander_rpcs3_control::PlacementOwner;

    use super::*;

    const ERUPTOR: &str = "000009-0000";

    fn eruptor(owner: Option<(&str, FigureProgress)>) -> Placement {
        let figure_id = FigureId::new(ERUPTOR);
        let (toy_type, variant) = figure_id.subtype_parts().unwrap();
        Placement {
            figure_id,
            toy_type,
            variant,
            name: "Eruptor".into(),
            element: None,
            portrait: None,
            owner: owner.map(|(id, progress)| PlacementOwner {
                profile_id: id.into(),
                initial: "A".into(),
                color: "#e63946".into(),
                progress,
            }),
        }
    }

    fn row(xp: u32, generation: i64) -> FigureProgress {
        FigureProgress {
            xp,
            generation,
            ..FigureProgress::default()
        }
    }

    struct Tv {
        app: App,
        sink: ProgressSink,
    }

    fn tv() -> Tv {
        let sink = ProgressSink::new();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<PortalChanged>()
            .insert_resource(ProgressOut(sink.clone()))
            .add_plugins(ProgressPlugin);
        app.update();
        Tv { app, sink }
    }

    impl Tv {
        fn change(&mut self, change: PortalChange) {
            self.app.world_mut().write_message(PortalChanged(change));
            self.app.update();
        }

        fn place(&mut self, n: u8, placement: Placement) {
            let slot = SlotIndex::new(n).unwrap();
            self.change(PortalChange::Placed { slot, placement });
        }

        fn clear(&mut self, n: u8) {
            let slot = SlotIndex::new(n).unwrap();
            self.change(PortalChange::Cleared { slot });
        }

        /// What AH.23's figure buffer will do after a logic tick.
        fn earn(&mut self, n: usize, xp: u32) {
            let mut earning = self.app.world_mut().resource_mut::<Earning>();
            earning.slots[n].as_mut().expect("an earner").progress.xp = xp;
            self.app.update();
        }

        fn waiting(&self) -> Vec<(String, Sent)> {
            self.sink
                .waiting()
                .into_iter()
                .map(|(p, f, s)| {
                    assert_eq!(f.as_str(), ERUPTOR);
                    (p, s)
                })
                .collect()
        }
    }

    fn sent(xp: u32, generation: i64, whole: bool) -> Sent {
        Sent {
            progress: row(xp, generation),
            hat: None,
            whole,
        }
    }

    #[test]
    fn a_placement_sends_nothing_until_it_earns_and_a_removal_sends_it_whole() {
        let mut tv = tv();
        tv.place(0, eruptor(Some(("alice", row(16, 7)))));
        assert_eq!(tv.waiting(), vec![], "nothing changed yet");

        tv.earn(0, 20);
        assert_eq!(tv.waiting(), vec![("alice".into(), sent(20, 7, false))]);
        tv.clear(0);
        assert_eq!(tv.waiting(), vec![("alice".into(), sent(20, 7, true))]);
        assert!(tv.app.world().resource::<Earning>().slots[0].is_none());
    }

    /// An ownerless figure earns on the TV for its time on the portal, fresh
    /// (its words made from nothing, AH.23), and none of it goes anywhere or
    /// comes back: placed again, it's fresh again.
    #[test]
    fn a_placement_with_no_owner_earns_nothing_for_anyone() {
        let mut tv = tv();
        tv.place(3, eruptor(None));
        let e = tv.app.world().resource::<Earning>().slots[3]
            .clone()
            .unwrap();
        assert_eq!(
            (e.profile_id, e.progress),
            (None, FigureProgress::default())
        );
        tv.earn(3, 4);
        let earning = tv.app.world().resource::<Earning>();
        assert_eq!(earning.slots[3].as_ref().unwrap().progress.xp, 4);
        assert_eq!(tv.waiting(), vec![], "sent nowhere");
        tv.clear(3);
        assert_eq!(tv.waiting(), vec![]);
        tv.place(3, eruptor(None));
        let earning = tv.app.world().resource::<Earning>();
        assert_eq!(
            earning.slots[3].as_ref().unwrap().progress,
            FigureProgress::default(),
            "nothing kept"
        );
    }

    /// What his words held after a step lands on his slot's values under the
    /// generation they were made from (AH.23); after a reset (the slot placed
    /// again under a newer generation, fresh) a read-back from the old words
    /// is dropped, nothing sent.
    #[test]
    fn a_read_back_under_the_old_generation_is_dropped_after_a_reset() {
        let mut tv = tv();
        tv.place(0, eruptor(Some(("alice", row(999, 7)))));
        let earned = |tv: &mut Tv, xp: u32, generation: i64| {
            let v = Values {
                xp,
                gold: 3,
                playtime_secs: 0,
                hat: 0,
            };
            let ok = tv
                .app
                .world_mut()
                .resource_mut::<Earning>()
                .earned(0, v, generation);
            tv.app.update();
            ok
        };
        assert!(earned(&mut tv, 1_000, 7));
        assert_eq!(
            tv.waiting(),
            vec![(
                "alice".into(),
                Sent {
                    progress: FigureProgress {
                        gold: 3,
                        ..row(1_000, 7)
                    },
                    hat: None,
                    whole: false
                }
            )]
        );
        // The slot reset: the same figure placed again, fresh under 9; the
        // old one's values go in whole under 7 as it leaves, which the
        // drainer drops against the newer row (AH.1).
        tv.place(0, eruptor(Some(("alice", row(0, 9)))));
        assert!(!earned(&mut tv, 1_004, 7), "the old words' values dropped");
        let earning = tv.app.world().resource::<Earning>();
        assert_eq!(earning.slots[0].as_ref().unwrap().progress, row(0, 9));
        let waiting = tv.waiting();
        assert_eq!(waiting.len(), 1, "{waiting:?}");
        assert_eq!(
            (waiting[0].1.progress.xp, waiting[0].1.progress.generation),
            (1_000, 7),
            "the 1,004 never sent"
        );
        // An empty slot takes nothing.
        tv.clear(0);
        let none = tv
            .app
            .world_mut()
            .resource_mut::<Earning>()
            .earned(0, Values::default(), 9);
        assert!(!none);
    }

    /// A waiting figure's slot reset (AH.3: the same figure placed again,
    /// fresh under a newer generation) rebuilds its tag fresh: the words its
    /// join makes come from the fresh row, not from what it held. Its toy
    /// and its serial stay its own; another profile's copy gets another
    /// serial.
    #[test]
    fn a_waiting_figures_slot_reset_rebuilds_its_tag_fresh() {
        let mut tv = tv();
        tv.place(1, eruptor(Some(("alice", row(999, 7)))));
        let tag = |tv: &Tv, n: usize| {
            let e = tv.app.world().resource::<Earning>();
            e.slots[n].as_ref().unwrap().tag()
        };
        let before = tag(&tv, 1);
        assert_eq!((before.toy_id, before.subtype), (9, 0));
        assert_eq!(before.values.xp, 999);
        tv.place(1, eruptor(Some(("alice", row(0, 9)))));
        let after = tag(&tv, 1);
        assert_eq!(after.values, Values::default(), "fresh");
        assert_eq!(after.serial, before.serial, "the same toy");
        tv.place(2, eruptor(Some(("bob", row(0, 4)))));
        assert_ne!(tag(&tv, 2).serial, before.serial, "another instance");
    }

    /// Each figure on the portal counts its own time there while a level
    /// shows, on the real clock: as the hero, with the game's clock paused
    /// (Start's menu stops `Time<Virtual>`), and beside him under an alert
    /// alike (figure-progress' Playtime counts the time in play, AH.11); not
    /// on the portal view. Each second counted is sent; the drainer writes
    /// it a minute at a time.
    #[test]
    fn playtime_counts_while_a_level_shows_paused_or_not_for_each_figure() {
        use bevy::time::TimeUpdateStrategy;

        let mut tv = tv();
        tv.app
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(1)));
        tv.place(0, eruptor(Some(("alice", row(0, 7)))));
        let mut rex = eruptor(Some(("bob", row(0, 8))));
        rex.figure_id = FigureId::new("000014-0000");
        tv.place(1, rex);
        let playtime = |tv: &Tv| {
            let e = tv.app.world().resource::<Earning>();
            [0, 1].map(|n| e.slots[n].as_ref().unwrap().progress.playtime_secs)
        };
        // The portal view: the walk's state there, the level not started.
        tv.app.insert_resource(Play::default());
        for _ in 0..30 {
            tv.app.update();
        }
        assert_eq!(playtime(&tv), [0, 0], "the portal view counts nothing");
        let camera = tv.app.world_mut().spawn_empty().id();
        tv.app.insert_resource(Play::started_for_tests(camera));
        for _ in 0..60 {
            tv.app.update();
        }
        assert_eq!(playtime(&tv), [60, 60], "a minute in the level, each");
        tv.app.world_mut().resource_mut::<Time<Virtual>>().pause();
        for _ in 0..60 {
            tv.app.update();
        }
        assert_eq!(playtime(&tv), [120, 120], "a minute paused counts too");
        // Lifted, his count goes in whole; put back, it carries on.
        tv.clear(0);
        let sent = tv.sink.waiting();
        let alice = sent.iter().find(|(p, ..)| p == "alice").unwrap();
        assert_eq!((alice.2.progress.playtime_secs, alice.2.whole), (120, true));
        // Rex counted on through the lift and the placement (two frames),
        // Eruptor from his 120 in the frame he came back.
        tv.place(0, eruptor(Some(("alice", row(0, 7)))));
        assert_eq!(playtime(&tv), [121, 122]);
    }

    /// Lifted and put straight back, the row may not have the last orb yet;
    /// the TV's own values for the same generation carry on.
    #[test]
    fn put_back_under_the_same_generation_carries_on_from_the_tvs_values() {
        let mut tv = tv();
        tv.place(0, eruptor(Some(("alice", row(0, 7)))));
        tv.earn(0, 4);
        tv.clear(0);
        tv.place(1, eruptor(Some(("alice", row(0, 7)))));
        let earning = tv.app.world().resource::<Earning>();
        assert_eq!(earning.slots[1].as_ref().unwrap().progress, row(4, 7));

        // After an edit (a newer generation) the row's values win.
        tv.clear(1);
        tv.place(1, eruptor(Some(("alice", row(33_000, 9)))));
        let earning = tv.app.world().resource::<Earning>();
        assert_eq!(earning.slots[1].as_ref().unwrap().progress, row(33_000, 9));
    }

    /// openspec AS.2105 (the as-hat-wear review): the hat a profile's figure
    /// wears comes back with that profile's figure alone, under the
    /// generation it was worn in. Bob placing the same figure on the same
    /// slot starts bare; Alice's back wears hers; after an edit hers is bare.
    #[test]
    fn a_worn_hat_comes_back_with_its_own_profiles_figure_alone() {
        let mut tv = tv();
        tv.place(0, eruptor(Some(("alice", row(0, 7)))));
        let worn = |tv: &Tv, n: usize| {
            tv.app.world().resource::<Earning>().slots[n]
                .as_ref()
                .map(|e| e.hat)
        };
        let values = Values {
            hat: 66,
            ..Values::default()
        };
        assert!(
            tv.app
                .world_mut()
                .resource_mut::<Earning>()
                .earned(0, values, 7)
        );
        tv.clear(0);
        tv.place(0, eruptor(Some(("bob", row(0, 7)))));
        assert_eq!(worn(&tv, 0), Some(0), "Bob's figure wears Alice's hat");
        tv.clear(0);
        tv.place(1, eruptor(Some(("alice", row(0, 7)))));
        assert_eq!(worn(&tv, 1), Some(66), "Alice's figure lost her hat");
        tv.clear(1);
        tv.place(1, eruptor(Some(("alice", row(0, 8)))));
        assert_eq!(worn(&tv, 1), Some(0), "an edit since keeps the hat");
    }

    /// AS.2106: a figure comes in wearing the hat his placement read off his
    /// own profile's row, under that row's generation alone; a word the disc
    /// has no hat for comes in bare. Nothing of the hat goes to the server
    /// until the scripts move it; then it goes with the rest and on every
    /// send after, his figure lifted and put back too.
    #[test]
    fn a_figure_comes_in_wearing_his_rows_hat_and_sends_it_once_moved() {
        let mut tv = tv();
        let placed = tv.sink.placed_hats();
        placed.note("alice", ERUPTOR, 66, 7);
        placed.note("bob", ERUPTOR, 53, 4);
        let worn = |tv: &Tv, n: usize| {
            tv.app.world().resource::<Earning>().slots[n]
                .as_ref()
                .map(|e| e.hat)
        };
        tv.place(0, eruptor(Some(("alice", row(0, 7)))));
        tv.place(1, eruptor(Some(("bob", row(0, 4)))));
        assert_eq!((worn(&tv, 0), worn(&tv, 1)), (Some(66), Some(53)));
        tv.clear(1);
        // A placement under another generation than the note's: bare.
        tv.place(1, eruptor(Some(("bob", row(0, 9)))));
        assert_eq!(worn(&tv, 1), Some(0), "an older row's hat");
        tv.clear(1);
        // A later game's word: bare, and never sent back over the row.
        placed.note("bob", ERUPTOR, 500, 10);
        tv.place(1, eruptor(Some(("bob", row(0, 10)))));
        assert_eq!(worn(&tv, 1), Some(0));
        tv.clear(1);
        let hats = |tv: &Tv| -> Vec<(String, Option<u32>)> {
            tv.waiting().into_iter().map(|(p, s)| (p, s.hat)).collect()
        };
        assert_eq!(hats(&tv), [("bob".to_string(), None)]);

        // Alice's yes at a box: 83 over her 65, sent as it moves.
        let earn = |tv: &mut Tv, hat: u32| {
            let values = Values {
                hat,
                ..Values::default()
            };
            assert!(
                tv.app
                    .world_mut()
                    .resource_mut::<Earning>()
                    .earned(0, values, 7)
            );
            tv.app.update();
        };
        earn(&mut tv, 66);
        assert_eq!(
            hats(&tv),
            [("bob".to_string(), None)],
            "the hat she came in with"
        );
        earn(&mut tv, 84);
        assert_eq!(
            hats(&tv),
            [("alice".to_string(), Some(84)), ("bob".to_string(), None)]
        );
        // Lifted and back: hers, and still sent as hers.
        tv.clear(0);
        tv.place(0, eruptor(Some(("alice", row(0, 7)))));
        assert_eq!(worn(&tv, 0), Some(84));
        let earning = tv.app.world().resource::<Earning>();
        assert_eq!(earning.slots[0].as_ref().unwrap().hat_out(), Some(84));
    }

    /// AS.112: a hero whose figure came off under a scene's lock earns on:
    /// onto what's kept for his own figure and on to the server, under the
    /// generation his words were made from, not onto whoever stands in the
    /// slot now; put back, he carries on from it. A figure no profile owns
    /// has nowhere to earn to.
    #[test]
    fn a_lifted_heros_earnings_are_his_own_not_his_slots_next() {
        let mut tv = tv();
        let alice = eruptor(Some(("alice", row(5, 3))));
        tv.place(0, alice.clone());
        tv.clear(0);
        // Bob's in, off and in again on her slot: hers stays hers.
        tv.place(0, eruptor(Some(("bob", row(1, 0)))));
        tv.clear(0);
        tv.place(0, eruptor(Some(("bob", row(1, 0)))));
        let mut earning = tv.app.world_mut().resource_mut::<Earning>();
        let values = |xp| Values {
            xp,
            gold: 12,
            playtime_secs: 0,
            hat: 0,
        };
        assert!(
            !earning.earned_off(&alice, values(70), 4),
            "another generation"
        );
        assert!(earning.earned_off(&alice, values(77), 3));
        assert!(earning.earned_off(&alice, values(77), 3), "the same again");
        assert_eq!(
            earning.slots[0].as_ref().unwrap().progress.xp,
            1,
            "Bob's earned nothing"
        );
        // What the HUD reads for him: his own, not Bob's slot, not his row.
        assert_eq!(
            earning.hero_progress(0, &alice, true).map(|p| p.xp),
            Some(77)
        );
        assert_eq!(
            earning.hero_progress(0, &alice, false).map(|p| p.xp),
            Some(1)
        );
        tv.app.update();
        let waiting = tv.waiting();
        assert!(
            waiting
                .iter()
                .any(|(profile, sent)| profile == "alice" && sent.progress.xp == 77),
            "{waiting:?}"
        );
        tv.place(1, alice);
        let back = &tv.app.world().resource::<Earning>().slots[1];
        assert_eq!(back.as_ref().map(|e| e.progress.xp), Some(77));

        let mut tv = self::tv();
        let nobodys = eruptor(None);
        tv.place(0, nobodys.clone());
        tv.clear(0);
        let mut earning = tv.app.world_mut().resource_mut::<Earning>();
        assert!(
            !earning.earned_off(&nobodys, values(5), 0),
            "owned by no one"
        );
    }

    #[test]
    fn a_figure_placed_over_another_sends_the_old_one_whole() {
        let mut tv = tv();
        tv.place(0, eruptor(Some(("alice", row(0, 7)))));
        tv.earn(0, 4);
        tv.place(0, eruptor(Some(("bob", row(50, 8)))));
        assert_eq!(tv.waiting(), vec![("alice".into(), sent(4, 7, true))]);
        let earning = tv.app.world().resource::<Earning>();
        assert_eq!(
            earning.slots[0].as_ref().unwrap().profile_id.as_deref(),
            Some("bob")
        );
    }

    /// Past the game's caps nothing is sent or held, once the extract's
    /// tables are in; before then nothing is clamped.
    #[test]
    fn values_past_the_games_caps_stop_at_them() {
        let mut tv = tv();
        let slot = ProgressionSlot::default();
        tv.app.insert_resource(ProgressionIn(slot.clone()));
        tv.place(0, eruptor(Some(("alice", row(0, 7)))));
        tv.earn(0, 120_000);
        assert_eq!(
            tv.waiting(),
            vec![("alice".into(), sent(120_000, 7, false))]
        );

        slot.publish(guac_server::progress::Progression {
            level_xp: vec![0, 1000, 96_500],
            gold_cap: 65_000,
        });
        tv.earn(0, 100_000);
        {
            let mut earning = tv.app.world_mut().resource_mut::<Earning>();
            earning.slots[0].as_mut().unwrap().progress.gold = 70_000;
        }
        tv.app.update();
        let want = FigureProgress {
            gold: 65_000,
            ..row(96_500, 7)
        };
        let earning = tv.app.world().resource::<Earning>();
        assert_eq!(earning.slots[0].as_ref().unwrap().progress, want);
        assert_eq!(
            tv.waiting(),
            vec![(
                "alice".into(),
                Sent {
                    progress: want,
                    hat: None,
                    whole: false
                }
            )]
        );
    }

    /// The drainer writes the flush (guac_server's tests); the TV only asks.
    #[test]
    fn the_level_ending_asks_for_a_flush_without_blocking() {
        let mut tv = tv();
        tv.place(0, eruptor(Some(("alice", row(0, 7)))));
        tv.earn(0, 1);
        assert!(!tv.sink.flush_asked());
        tv.app.world_mut().write_message(LevelEnded);
        tv.app.update();
        assert!(tv.sink.flush_asked());
        assert_eq!(tv.waiting(), vec![("alice".into(), sent(1, 7, false))]);
    }
}
