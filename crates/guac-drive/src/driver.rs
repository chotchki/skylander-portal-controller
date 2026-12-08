//! The step function ([`Driver::step`]): one decision a game step.

use std::collections::BTreeMap;

use guac_motion::ground;
use guac_motion::route::{self, Grid};
use guac_motion::seam::{BodyId, PhysicsSeam, Vec3};

use crate::goal::{Axis, Cond, Goal, Leg, Place};
use crate::report::{Blocker, LegReport, Member, Outcome, Reach, Report};
use crate::sight::{Life, Scene, Sight, Thing};
use crate::{Health, Policy};

/// The pad for one step: the stick at a world heading (degrees, 0 is +z, 90
/// is +x) pushed `push` of its travel, the faces down.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PadOut {
    pub heading: Option<f32>,
    pub push: f32,
    pub actions: [bool; 4],
}

impl PadOut {
    /// The stick let go, nothing pressed.
    pub const STILL: PadOut = PadOut {
        heading: None,
        push: 0.0,
        actions: [false; 4],
    };

    fn at(heading: f32, push: f32) -> PadOut {
        PadOut {
            heading: Some(heading),
            push,
            actions: [false; 4],
        }
    }
}

/// What the run does this step.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Hold this pad for one game step.
    Play(PadOut),
    /// Set his health to this, then ask again before stepping (the health
    /// policy's food, counted).
    Feed(f32),
    /// Run the piece of its own by this name to its end, then give its
    /// outcome to [`Driver::custom_done`] and ask again.
    Custom(&'static str),
    /// The list is over.
    Done,
}

/// Across the ground.
fn flat(a: Vec3, b: Vec3) -> f32 {
    Vec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

/// The world heading from `a` to `b`, degrees.
fn heading(a: Vec3, b: Vec3) -> f32 {
    (b.x - a.x).atan2(b.z - a.z).to_degrees()
}

fn way_length(from: Vec3, way: &[Vec3], to: Vec3) -> f32 {
    let mut at = from;
    let mut l = 0.0;
    for p in way {
        l += at.distance(*p);
        at = *p;
    }
    l + at.distance(to)
}

/// The steps a replan waits, and the steps standing pressed that force one.
const REPLAN: u32 = 90;
const PRESSED: u32 = 60;
/// Swings at one foe with its health never moving that make it unhittable.
const UNHIT: u32 = 10;
/// The heading probe: steps a heading, and how far it has to move him.
const PROBE_STEPS: u32 = 30;
const PROBE_MOVE: f32 = 0.5;
/// How often conditions that read the router are tested, steps.
const ROUTE_EVERY: u32 = 60;
/// How often the sets are read again, steps.
const READ_EVERY: u32 = 60;

#[derive(Debug, Clone)]
struct Probe {
    k: usize,
    steps: u32,
    from: Vec3,
    free: Vec<f32>,
}

/// A leg under way.
#[derive(Debug, Clone)]
struct Leg_ {
    from: u32,
    stops: usize,
    health: Option<f32>,
    last: Vec3,
    walked: f32,
    planned: Option<f32>,
    fed: u32,
    fed_at: Option<u32>,
    lost: f32,
    seen_health: Option<f32>,
    unfitted: u32,
    fought: Vec<String>,
    bases: BTreeMap<String, Vec3>,
    // The way.
    way: Vec<Vec3>,
    way_to: Vec3,
    /// The way's cell he walks at.
    next: usize,
    routed: Option<u32>,
    found: bool,
    no_ways: u32,
    /// The step the plans began to find no way.
    no_way_since: u32,
    still: (Vec3, u32),
    // Progress.
    best: f32,
    progress: u32,
    signature: Vec<(String, i64)>,
    // The fight.
    pressed: u32,
    swings: BTreeMap<String, (u32, Option<f32>)>,
    unreachable: BTreeMap<String, u32>,
    /// Each fought foe's nearest so far.
    foe_best: BTreeMap<String, f32>,
    members: Vec<String>,
    members_read: Option<u32>,
    foes: Vec<String>,
    foes_read: Option<u32>,
    // A press.
    presses: u32,
    in_reach: u32,
    probe: Option<Probe>,
    first: bool,
}

/// A list played a step at a time ([`crate`]'s contract).
#[derive(Debug, Clone)]
pub struct Driver {
    legs: Vec<Leg>,
    policy: Policy,
    at: usize,
    report: Report,
    leg: Option<Leg_>,
    full: Option<f32>,
    custom: bool,
    /// Every cutscene seen so far, in order.
    seen: Vec<String>,
    /// Where each thing a [`Cond::Rests`] watches last moved to, and when.
    rests: BTreeMap<String, (Vec3, u32)>,
}

impl Driver {
    pub fn new(legs: &[Leg], policy: Policy) -> Driver {
        Driver {
            legs: legs.to_vec(),
            policy,
            at: 0,
            report: Report::default(),
            leg: None,
            full: None,
            custom: false,
            seen: Vec::new(),
            rests: BTreeMap::new(),
        }
    }

    pub fn report(&self) -> &Report {
        &self.report
    }

    /// The leg under way, by name.
    pub fn leg_name(&self) -> Option<&'static str> {
        self.legs.get(self.at).map(|l| l.name)
    }

    /// The leg under way's step cap (a custom piece's, for the run to hold
    /// it to: the driver doesn't step inside one).
    pub fn leg_cap(&self) -> Option<u32> {
        self.legs.get(self.at).map(|l| l.cap)
    }

    /// A [`Step::Custom`]'s end: its outcome is the leg's.
    pub fn custom_done(&mut self, s: &dyn Sight, outcome: Outcome) {
        assert!(self.custom, "no custom piece under way");
        self.custom = false;
        let outcome = match outcome {
            Outcome::Reached { .. } => self.must(s).unwrap_or(outcome),
            o => o,
        };
        self.end(s, outcome);
    }

    /// The run broke in a step (a panic, its text `note`): the leg under
    /// way ends diagnosed with what can be read without stepping, and the
    /// list with it.
    pub fn fail_step(&mut self, s: &dyn Sight, note: String) {
        if self.at >= self.legs.len() {
            return;
        }
        if self.leg.is_none() {
            self.start(s);
        }
        let goal = self.legs[self.at].goal.clone();
        let outcome = match goal {
            Goal::EndGroup { .. } => {
                let members = self.list_members(s);
                if members.is_empty() {
                    Outcome::Stopped { what: note }
                } else {
                    Outcome::GroupStuck {
                        members,
                        note: Some(note),
                    }
                }
            }
            _ => Outcome::Stopped { what: note },
        };
        self.custom = false;
        self.end(s, outcome);
    }

    /// One decision for this step.
    pub fn step(&mut self, s: &dyn Sight) -> Step {
        loop {
            assert!(!self.custom, "a custom piece's outcome not given");
            if self.at >= self.legs.len() {
                return Step::Done;
            }
            if self.leg.is_none() {
                self.start(s);
                if let Goal::Custom(piece) = self.legs[self.at].goal {
                    self.custom = true;
                    return Step::Custom(piece);
                }
            }
            match self.tick(s) {
                Ok(step) => return step,
                Err(outcome) => self.end(s, outcome),
            }
        }
    }

    fn start(&mut self, s: &dyn Sight) {
        let me = s.hero().map_or(Vec3::ZERO, |h| h.pivot);
        let now = s.step();
        let leg = &self.legs[self.at];
        let mut bases = BTreeMap::new();
        let mut moved = Vec::new();
        for c in leg.must.iter().chain(&leg.holds) {
            names_moved(c, &mut moved);
        }
        match &leg.goal {
            Goal::Until(c)
            | Goal::Lean { until: c, .. }
            | Goal::Press { until: c, .. }
            | Goal::Push { until: c, .. }
            | Goal::EndGroup { until: Some(c), .. } => names_moved(c, &mut moved),
            _ => {}
        }
        for n in moved {
            if let Some(t) = s.thing(&n) {
                bases.insert(n, t.at);
            }
        }
        self.leg = Some(Leg_ {
            from: now,
            stops: s.stops(),
            health: s.hero().and_then(|h| h.health),
            last: me,
            walked: 0.0,
            planned: None,
            fed: 0,
            fed_at: None,
            lost: 0.0,
            seen_health: None,
            unfitted: 0,
            fought: Vec::new(),
            bases,
            way: Vec::new(),
            way_to: Vec3::splat(f32::MAX),
            next: 0,
            routed: None,
            found: false,
            no_ways: 0,
            no_way_since: 0,
            still: (me, now),
            best: f32::MAX,
            progress: now,
            signature: Vec::new(),
            pressed: 0,
            swings: BTreeMap::new(),
            unreachable: BTreeMap::new(),
            foe_best: BTreeMap::new(),
            members: Vec::new(),
            members_read: None,
            foes: Vec::new(),
            foes_read: None,
            presses: 0,
            in_reach: 0,
            probe: None,
            first: true,
        });
    }

    fn end(&mut self, s: &dyn Sight, outcome: Outcome) {
        let leg = &self.legs[self.at];
        let l = self.leg.take().expect("a leg under way");
        let report = LegReport {
            name: leg.name,
            outcome,
            from: l.from,
            steps: s.step().saturating_sub(l.from),
            fed: l.fed,
            planned: l.planned.unwrap_or(0.0),
            walked: l.walked,
            lost: l.lost,
            unfitted: l.unfitted,
            fought: l.fought,
            detour: leg.detour,
        };
        let failed = report.failed();
        self.report.legs.push(report);
        self.at += 1;
        if failed {
            for rest in &self.legs[self.at..] {
                self.report.legs.push(LegReport {
                    name: rest.name,
                    outcome: Outcome::NotRun,
                    from: s.step(),
                    steps: 0,
                    fed: 0,
                    planned: 0.0,
                    walked: 0.0,
                    lost: 0.0,
                    unfitted: 0,
                    fought: Vec::new(),
                    detour: rest.detour,
                });
            }
            self.at = self.legs.len();
        }
    }

    fn l(&mut self) -> &mut Leg_ {
        self.leg.as_mut().expect("a leg under way")
    }

    /// This step's pad, or the leg's end.
    fn tick(&mut self, s: &dyn Sight) -> Result<Step, Outcome> {
        let now = s.step();
        let Some(hero) = s.hero() else {
            // No hero to drive (between a swap's two heroes, say): the stick
            // let go, and the leg's cap still holds, so a run that never
            // gives him back ends rather than steps on for ever.
            if now.saturating_sub(self.l().from) >= self.legs[self.at].cap {
                return Err(Outcome::Stopped {
                    what: "no hero in the run at the leg's cap".into(),
                });
            }
            return Ok(Step::Play(PadOut::STILL));
        };
        let me = hero.pivot;
        // Script stops.
        let stops = self.l().stops;
        if s.stops() > stops {
            return Err(Outcome::Stopped {
                what: s.stop(stops),
            });
        }
        // Health.
        if let Some(h) = hero.health {
            let l = self.l();
            if let Some(was) = l.seen_health
                && h < was
            {
                l.lost += was - h;
            }
            l.seen_health = Some(h);
            self.full = Some(self.full.map_or(h, |f| f.max(h)));
            let full = self.full.unwrap_or(h);
            match self.policy.health {
                Health::AsIs => {
                    if h <= 0.0 {
                        return Err(Outcome::Died { fed: self.l().fed });
                    }
                }
                Health::Fed { under, to, most } => {
                    let l = self.l();
                    if h <= 0.0 {
                        return Err(Outcome::Died { fed: l.fed });
                    }
                    if h < under * full && l.fed_at != Some(now) {
                        if l.fed >= most {
                            return Err(Outcome::Died { fed: l.fed });
                        }
                        l.fed += 1;
                        l.fed_at = Some(now);
                        return Ok(Step::Feed(to * full));
                    }
                }
            }
        }
        let leg = self.legs[self.at].clone();
        // What has to hold the leg through.
        let route_now = now
            .saturating_sub(self.l().from)
            .is_multiple_of(ROUTE_EVERY);
        for c in &leg.holds {
            if (route_now || !c.routes()) && !self.test(s, c) {
                return Err(Outcome::Unmet {
                    cond: format!("held no more: {c:?}"),
                });
            }
        }
        // Done?
        if self.done(s, &leg.goal) {
            let first = self.l().first;
            let outcome = match self.must(s) {
                Some(o) => o,
                None => {
                    let l = self.l();
                    let (how, ratio) = if first {
                        (Reach::AlreadyTrue, 1.0)
                    } else {
                        match l.planned {
                            Some(p) if p > 1.0 => {
                                let r = l.walked / p;
                                (
                                    if r > 1.2 {
                                        Reach::Detoured
                                    } else {
                                        Reach::Planned
                                    },
                                    r,
                                )
                            }
                            _ => (Reach::Planned, 1.0),
                        }
                    };
                    Outcome::Reached { how, ratio }
                }
            };
            return Err(outcome);
        }
        self.l().first = false;
        // The walked length, outside fights and scenes.
        let last = self.l().last;
        self.l().last = me;
        // A scene holds the stick.
        match s.scene() {
            Scene::Play => {}
            scene => {
                if let Scene::Cutscene(n) = scene
                    && !self.seen.contains(&n)
                {
                    self.seen.push(n);
                }
                let l = self.l();
                l.progress = now;
                l.still = (me, now);
                return self.capped(s, &leg, now).map(|_| Step::Play(PadOut::STILL));
            }
        }
        // A probe under way.
        if self.l().probe.is_some() {
            return self.probe(s, me).map(Step::Play);
        }
        self.note_progress(s, &leg.goal, me);
        self.capped(s, &leg, now)?;
        if now.saturating_sub(self.l().progress) >= self.policy.stall && stalls(&leg.goal) {
            return self.diagnose(s, &leg.goal, me).map(Step::Play);
        }
        // A foe to fight first.
        if let Some(foe) = self.engaged(s, &leg, me) {
            return self.fight(s, &foe, me).map(Step::Play);
        }
        self.l().walked += flat(me, last);
        self.act(s, &leg.goal, me).map(Step::Play)
    }

    /// At the cap: timed out if it was still making progress, else what a
    /// stall's diagnosis says (no probe: the cap is spent).
    fn capped(&mut self, s: &dyn Sight, leg: &Leg, now: u32) -> Result<(), Outcome> {
        let l = self.l();
        if now.saturating_sub(l.from) < leg.cap {
            return Ok(());
        }
        let stalled = now.saturating_sub(l.progress) >= self.policy.stall;
        let me = s.hero().map_or(Vec3::ZERO, |h| h.pivot);
        match &leg.goal {
            Goal::Press { at, .. } if self.l().presses > 0 => Err(Outcome::Unhittable {
                foe: place_name(at),
                swings: self.l().presses,
            }),
            Goal::Lean { until, .. } => Err(Outcome::Unmet {
                cond: format!("never true: {until:?}"),
            }),
            Goal::Until(c) => Err(if stalled {
                Outcome::Unmet {
                    cond: format!("never true: {c:?}"),
                }
            } else {
                Outcome::TimedOut
            }),
            _ if !stalled => Err(Outcome::TimedOut),
            goal => {
                let goal = goal.clone();
                match self.diagnose_now(s, &goal, me) {
                    Some(o) => Err(o),
                    None => Err(Outcome::TimedOut),
                }
            }
        }
    }

    /// Whether the goal is met.
    fn done(&mut self, s: &dyn Sight, goal: &Goal) -> bool {
        match goal {
            Goal::Reach { to, within } => {
                let w = within.unwrap_or(self.policy.within);
                match (place(s, to), s.hero()) {
                    (Some(p), Some(h)) => flat(p, h.pivot) < w && (p.y - h.pivot.y).abs() < 3.0,
                    _ => false,
                }
            }
            Goal::Until(c)
            | Goal::Press { until: c, .. }
            | Goal::Push { until: c, .. }
            | Goal::Lean { until: c, .. } => self.test(s, c),
            Goal::EndGroup { until, .. } => {
                self.read_members(s, goal);
                match until {
                    Some(c) => self.test(s, c),
                    None => self.remaining(s).is_empty(),
                }
            }
            Goal::Custom(_) => false,
        }
    }

    /// The first [`Leg::must`] false, as its outcome.
    fn must(&mut self, s: &dyn Sight) -> Option<Outcome> {
        let must = self.legs[self.at].must.clone();
        must.iter()
            .find(|c| !self.test(s, c))
            .map(|c| Outcome::Unmet {
                cond: format!("must: {c:?}"),
            })
    }

    pub(crate) fn test(&mut self, s: &dyn Sight, c: &Cond) -> bool {
        let behaviour = |n: &str| s.thing(n).map(|t| (t.life, t.behaviour));
        match c {
            Cond::Is(n, b) => behaviour(n).is_some_and(|(l, x)| l != Life::Gone && x == *b),
            Cond::Starts(n, b) => {
                behaviour(n).is_some_and(|(l, x)| l != Life::Gone && x.starts_with(b.as_str()))
            }
            Cond::Removed(n) => s.thing(n).is_none_or(|t| t.life == Life::Gone),
            Cond::Asleep(n) => s.thing(n).is_some_and(|t| t.life == Life::Asleep),
            Cond::Awake(n) => s.thing(n).is_some_and(|t| t.life == Life::Awake),
            Cond::Local(n, v, x) => s.local(n, v) == Some(*x),
            Cond::HeroNear(p, r) => match (place(s, p), s.hero()) {
                (Some(p), Some(h)) => flat(p, h.pivot) < *r && (p.y - h.pivot.y).abs() < 3.0,
                _ => false,
            },
            Cond::HeroBeyond(a, v, less) => {
                s.hero().is_some_and(|h| beyond(h.pivot, *a, *v, *less))
            }
            Cond::Beyond(n, a, v, less) => s.thing(n).is_some_and(|t| beyond(t.at, *a, *v, *less)),
            Cond::Moved(n, r) => {
                let base = self.leg.as_ref().and_then(|l| l.bases.get(n)).copied();
                match (base, s.thing(n)) {
                    (Some(b), Some(t)) => t.at.distance(b) > *r,
                    _ => false,
                }
            }
            Cond::Hurt => {
                let start = self.leg.as_ref().and_then(|l| l.health);
                match (start, s.hero().and_then(|h| h.health)) {
                    (Some(a), Some(b)) => b < a,
                    _ => false,
                }
            }
            Cond::NoWay(p) => match (place(s, p), s.hero()) {
                (Some(to), Some(h)) => {
                    let body = thing_body(s, p);
                    self.way(s, h.pivot, to, body).is_none()
                }
                _ => false,
            },
            Cond::Seen(n) => self.seen.contains(n),
            Cond::Rests(n, steps) => {
                let Some(t) = s.thing(n) else {
                    return false;
                };
                let now = s.step();
                let e = self.rests.entry(n.clone()).or_insert((t.at, now));
                if t.at.distance(e.0) > 0.05 {
                    *e = (t.at, now);
                }
                now.saturating_sub(e.1) >= *steps
            }
            Cond::GroupGone(set) => s.group(set).is_some_and(|m| {
                m.iter()
                    .all(|n| s.thing(n).is_none_or(|t| t.life == Life::Gone))
            }),
            Cond::Not(c) => !self.test(s, c),
            // Every part tested, none skipped: a part that watches (a
            // `Rests`) keeps its record each step.
            Cond::All(v) => {
                let each: Vec<bool> = v.iter().map(|c| self.test(s, c)).collect();
                each.iter().all(|b| *b)
            }
            Cond::Any(v) => {
                let each: Vec<bool> = v.iter().map(|c| self.test(s, c)).collect();
                each.iter().any(|b| *b)
            }
        }
    }

    /// A way from `from` to `to` on the policy's grid with his solid
    /// fitting, ignoring `also` (the target's own body).
    fn way(&self, s: &dyn Sight, from: Vec3, to: Vec3, also: Option<BodyId>) -> Option<Vec<Vec3>> {
        self.way_fitted(s, from, to, also).map(|(w, _)| w)
    }

    /// [`Driver::way`], and whether his solid fitted it: a fitting way
    /// first, and with none the way his knee rays clear (the disc tests'
    /// fit check is stricter than the controller, which takes a Giant down
    /// slopes it finds no fitting cell on: 208's Setup_004 slope for
    /// Ninjini, AV.22).
    fn way_fitted(
        &self,
        s: &dyn Sight,
        from: Vec3,
        to: Vec3,
        also: Option<BodyId>,
    ) -> Option<(Vec<Vec3>, bool)> {
        let mut exclude = s.exclude();
        exclude.extend(also);
        let grid = self.policy.grid;
        let seam = s.seam();
        let Some(fit) = s.fit() else {
            return route::find(seam, from, to, &grid, &exclude).map(|w| (w, true));
        };
        let mut search = route::Search::fitting(from, to, &grid, fit);
        loop {
            let mut budget = u32::MAX;
            match search.advance(seam, &grid, &exclude, &mut budget) {
                route::Progress::Pending => continue,
                route::Progress::Found(w) => return Some((w, true)),
                route::Progress::NoWay => break,
            }
        }
        // None fits him all the way: the unfitted way must exist (else no
        // way at all), and he walks the fitting cells nearest the point,
        // then straight on, as the old flood walked a Giant.
        route::find(seam, from, to, &grid, &exclude)?;
        Some((search.nearest(seam, &grid, &exclude), false))
    }

    /// The members a group's leg fights, read again every [`READ_EVERY`]
    /// steps (a set's members leave it as they're taken off, so the list
    /// only grows).
    fn read_members(&mut self, s: &dyn Sight, goal: &Goal) {
        let Goal::EndGroup {
            set,
            members,
            except,
            ..
        } = goal
        else {
            return;
        };
        let now = s.step();
        let l = self.l();
        if l.members_read.is_some_and(|r| now < r + READ_EVERY) {
            return;
        }
        l.members_read = Some(now);
        let mut all: Vec<String> = members.clone();
        if let Some(set) = set {
            all.extend(s.group(set).unwrap_or_default());
        }
        let l = self.l();
        for m in all {
            if !except.contains(&m) && !l.members.contains(&m) {
                l.members.push(m);
            }
        }
    }

    /// The members still in.
    fn remaining(&self, s: &dyn Sight) -> Vec<(String, Thing)> {
        let Some(l) = self.leg.as_ref() else {
            return Vec::new();
        };
        l.members
            .iter()
            .filter_map(|m| {
                s.thing(m)
                    .filter(|t| t.life != Life::Gone)
                    .map(|t| (m.clone(), t))
            })
            .collect()
    }

    fn list_members(&self, s: &dyn Sight) -> Vec<Member> {
        let me = s.hero().map_or(Vec3::ZERO, |h| h.pivot);
        self.remaining(s)
            .into_iter()
            .map(|(name, t)| Member {
                way: t.life == Life::Awake
                    && (t.at.y - me.y).abs() < self.policy.chase_height
                    && self.way(s, me, t.at, t.body).is_some(),
                under: me.y - t.at.y,
                name,
                behaviour: t.behaviour,
                life: t.life,
                at: t.at,
            })
            .collect()
    }

    /// Progress: nearer the target than ever by half a metre, a member or a
    /// fought foe hurt or gone, a pushed block moved.
    fn note_progress(&mut self, s: &dyn Sight, goal: &Goal, me: Vec3) {
        let now = s.step();
        let target = match goal {
            Goal::Reach { to, .. } | Goal::Press { at: to, .. } | Goal::Lean { toward: to, .. } => {
                place(s, to)
            }
            Goal::Push { block, .. } => s.thing(block).map(|t| t.at),
            _ => None,
        };
        let mut signature: Vec<(String, i64)> = Vec::new();
        if let Goal::Push { block, .. } = goal
            && let Some(t) = s.thing(block)
        {
            signature.push((block.clone(), (t.at.x * 5.0) as i64));
            signature.push((block.clone(), (t.at.z * 5.0) as i64));
        }
        self.read_members(s, goal);
        let watched: Vec<String> = {
            let l = self.l();
            l.members.iter().chain(l.swings.keys()).cloned().collect()
        };
        for n in watched {
            let v = match s.thing(&n) {
                Some(t) if t.life != Life::Gone => t.hp.map_or(1, |h| (h * 10.0) as i64 + 2),
                _ => 0,
            };
            signature.push((n, v));
        }
        signature.sort();
        signature.dedup();
        let l = self.l();
        if l.signature != signature {
            l.signature = signature;
            l.progress = now;
        }
        if let Some(t) = target {
            // Along the way when there is one: a way round a wall first
            // walks away from its end.
            // With no way planned yet nothing is measured: a straight
            // distance then would set a mark the way round can't beat.
            let d = if !l.found || l.way_to.distance(t) >= 3.0 {
                None
            } else {
                Some(match l.way.get(l.next) {
                    Some(c) => flat(me, *c) + way_length(*c, &l.way[l.next + 1..], t),
                    None => flat(me, t),
                })
            };
            if let Some(d) = d
                && d < l.best - 0.5
            {
                l.best = d;
                l.progress = now;
            }
        }
    }

    /// The foe to fight now: a group's leg's nearest member awake within the
    /// chase; any leg's nearest policy foe awake within the engage reach.
    fn engaged(&mut self, s: &dyn Sight, leg: &Leg, me: Vec3) -> Option<(String, Thing)> {
        let now = s.step();
        let (names, reach): (Vec<String>, f32) = match &leg.goal {
            Goal::EndGroup { .. } => (self.l().members.clone(), self.policy.chase),
            _ if !leg.fights || self.policy.foes.is_empty() => return None,
            _ => {
                let l = self.l();
                if l.foes_read.is_none_or(|r| now >= r + READ_EVERY) {
                    l.foes_read = Some(now);
                    let mut read = Vec::new();
                    for set in &self.policy.foes {
                        read.extend(s.group(set).unwrap_or_default());
                    }
                    let l = self.l();
                    for m in read {
                        if !l.foes.contains(&m) {
                            l.foes.push(m);
                        }
                    }
                }
                (self.l().foes.clone(), self.policy.engage)
            }
        };
        let height = match &leg.goal {
            Goal::EndGroup { .. } => self.policy.chase_height,
            _ => 4.0,
        };
        let l = self.l();
        l.unreachable.retain(|_, until| *until > now);
        let mut best: Option<(f32, u64, String, Thing)> = None;
        for n in names {
            if l.unreachable.contains_key(&n) {
                continue;
            }
            let Some(t) = s.thing(&n) else {
                continue;
            };
            if t.life != Life::Awake || (t.at.y - me.y).abs() >= height {
                continue;
            }
            let d = flat(t.at, me);
            if d >= reach {
                continue;
            }
            let better = best
                .as_ref()
                .is_none_or(|(bd, bh, _, _)| d < *bd || (d == *bd && t.handle < *bh));
            if better {
                best = Some((d, t.handle, n, t));
            }
        }
        best.map(|(_, _, n, t)| (n, t))
    }

    /// A step of the fight: at the foe on the way, a swing within reach every
    /// [`Policy::swing_every`] steps, out of it after 240 pressed.
    fn fight(&mut self, s: &dyn Sight, foe: &(String, Thing), me: Vec3) -> Result<PadOut, Outcome> {
        let (name, t) = foe;
        let now = s.step();
        {
            let l = self.l();
            if l.fought.last() != Some(name) {
                l.fought.push(name.clone());
            }
            // The walk's nearest is measured afresh after a fight.
            l.best = f32::MAX;
        }
        let far = flat(t.at, me);
        // Closing on the foe is progress (one that runs along a path keeps
        // its health while he chases it).
        {
            let l = self.l();
            let best = l.foe_best.entry(name.clone()).or_insert(f32::MAX);
            if far < *best - 0.5 {
                *best = far;
                l.progress = now;
            }
        }
        let aim = if far <= 4.0 {
            Some(t.at)
        } else {
            match self.aim(s, t.at, t.body, me) {
                Some(a) => Some(a),
                None => {
                    // No way to it: left for 300 steps, another chosen.
                    self.l().unreachable.insert(name.clone(), now + 300);
                    None
                }
            }
        };
        let Some(aim) = aim else {
            return Ok(PadOut::STILL);
        };
        let (swing_within, swing_every, button) = (
            self.policy.swing_within,
            self.policy.swing_every,
            self.policy.swing,
        );
        let l = self.l();
        l.pressed = if far <= 2.5 { l.pressed + 1 } else { 0 };
        let to = if l.pressed > 240 {
            if l.pressed > 270 {
                l.pressed = 0;
            }
            Vec3::new(me.x * 2.0 - aim.x, me.y, me.z * 2.0 - aim.z)
        } else {
            aim
        };
        let push = if far > 2.5 || l.pressed > 240 {
            1.0
        } else {
            0.35
        };
        let swing = far <= swing_within && now.is_multiple_of(swing_every);
        let mut pad = PadOut::at(heading(me, to), push);
        if swing {
            pad.actions[button] = true;
            let e = l.swings.entry(name.clone()).or_insert((0, t.hp));
            e.0 += 1;
        }
        Ok(pad)
    }

    /// Where to aim the stick on the way to `target`: the way replanned as
    /// the crate's contract says; none with no way.
    fn aim(&mut self, s: &dyn Sight, target: Vec3, body: Option<BodyId>, me: Vec3) -> Option<Vec3> {
        let now = s.step();
        let l = self.leg.as_ref().expect("a leg");
        if me.distance(l.still.0) > 0.5 {
            self.l().still = (me, now);
        }
        let l = self.leg.as_ref().expect("a leg");
        let pressed = now.saturating_sub(l.still.1) >= PRESSED;
        let stale = l.way_to.distance(target) > 3.0;
        if l.routed.is_none_or(|r| now >= r + REPLAN) || stale || pressed {
            let way = self.way_fitted(s, me, target, body);
            let l = self.l();
            l.routed = Some(now);
            l.way_to = target;
            if pressed {
                l.still = (me, now);
            }
            match way {
                Some((w, fitted)) => {
                    l.unfitted += u32::from(!fitted);
                    let length = way_length(me, &w, target);
                    if l.planned.is_none() {
                        l.planned = Some(length);
                    }
                    // A way a fifth longer than the walk's mark: the world
                    // changed under it (a wall came, a block moved), so the
                    // mark is taken afresh (no progress counted for it).
                    if l.best < f32::MAX && length > l.best * 1.2 + 1.0 {
                        l.best = length;
                    }
                    l.way = w;
                    l.next = 0;
                    l.found = true;
                    l.no_ways = 0;
                }
                None => {
                    if l.no_ways == 0 {
                        l.no_way_since = now;
                    }
                    l.way.clear();
                    l.found = false;
                    l.no_ways += 1;
                }
            }
        }
        let l = self.leg.as_ref().expect("a leg");
        if !l.found {
            return None;
        }
        let far = flat(me, target);
        let (exclude, grid) = (s.exclude(), self.policy.grid);
        if l.way.is_empty() || (far <= 4.0 && clear(s.seam(), me, target, &grid, &exclude)) {
            return Some(target);
        }
        // The way's next cell, passed once he's within 0.75 m of it (a
        // way that doubles back has its last cell nearer him than its
        // first, so nearness alone can't say which is next).
        let l = self.l();
        while l.next < l.way.len() && flat(me, l.way[l.next]) <= 0.75 {
            l.next += 1;
        }
        let l = self.leg.as_ref().expect("a leg");
        if let Some(c) = l.way.get(l.next) {
            return Some(*c);
        }
        // At the way's end: the target if his width clears the line, else
        // the way's last cell (the one that sees it) first.
        Some(match l.way.last() {
            Some(last)
                if flat(me, *last) > 0.3 && !clear(s.seam(), me, target, &grid, &exclude) =>
            {
                *last
            }
            _ => target,
        })
    }

    /// A walk to `target` within `within`: with no way, stand, and after
    /// three plans end as no way.
    fn walk(
        &mut self,
        s: &dyn Sight,
        target: Vec3,
        body: Option<BodyId>,
        me: Vec3,
    ) -> Result<PadOut, Outcome> {
        match self.aim(s, target, body, me) {
            Some(aim) => {
                let far = flat(me, target);
                Ok(PadOut::at(
                    heading(me, aim),
                    if far > 1.5 { 1.0 } else { 0.5 },
                ))
            }
            None if self.l().no_ways >= 3 && s.step() >= self.l().no_way_since + 270 => {
                Err(Outcome::NoWay {
                    blocker: first_blocked(s, me, target, &self.policy.grid, body),
                })
            }
            None => Ok(PadOut::STILL),
        }
    }

    /// The goal's own step, no foe engaged.
    fn act(&mut self, s: &dyn Sight, goal: &Goal, me: Vec3) -> Result<PadOut, Outcome> {
        match goal {
            Goal::Reach { to, .. } => {
                let Some(p) = place(s, to) else {
                    return Err(Outcome::Unmet {
                        cond: format!("no place {to:?}"),
                    });
                };
                self.walk(s, p, thing_body(s, to), me)
            }
            Goal::Until(_) | Goal::Custom(_) => Ok(PadOut::STILL),
            Goal::EndGroup { home, .. } => match home.as_ref().and_then(|h| place(s, h)) {
                Some(p) if flat(p, me) > self.policy.within => self.walk(s, p, None, me),
                _ => Ok(PadOut::STILL),
            },
            Goal::Lean { toward, .. } => match place(s, toward) {
                Some(p) => Ok(PadOut::at(heading(me, p), 1.0)),
                None => Err(Outcome::Unmet {
                    cond: format!("no place {toward:?}"),
                }),
            },
            Goal::Press {
                at,
                within,
                button,
                mash,
                ..
            } => {
                let Some(p) = place(s, at) else {
                    return Err(Outcome::Unmet {
                        cond: format!("no place {at:?}"),
                    });
                };
                if flat(p, me) > *within {
                    self.l().in_reach = 0;
                    return self.walk(s, p, thing_body(s, at), me);
                }
                let l = self.l();
                l.in_reach += 1;
                if l.in_reach <= 8 {
                    // Turned to it: the stick full at it 8 steps (under a
                    // quarter of its travel turns nothing).
                    return Ok(PadOut::at(heading(me, p), 1.0));
                }
                let k = l.in_reach - 9;
                let down = if *mash {
                    k % 8 < 4
                } else {
                    k.is_multiple_of(20)
                };
                if down && (!*mash || k.is_multiple_of(8)) {
                    l.presses += 1;
                }
                let mut pad = PadOut::STILL;
                pad.actions[*button] = down;
                Ok(pad)
            }
            Goal::Push {
                block, heading: h, ..
            } => {
                let Some(t) = s.thing(block) else {
                    return Err(Outcome::Unmet {
                        cond: format!("no block {block}"),
                    });
                };
                let dir = Vec3::new(h.to_radians().sin(), 0.0, h.to_radians().cos());
                let half = t.half.unwrap_or(Vec3::splat(1.5));
                let along_ext = dir.x.abs() * half.x + dir.z.abs() * half.z;
                let side_ext = dir.z.abs() * half.x + dir.x.abs() * half.z;
                let rel = Vec3::new(me.x - t.at.x, 0.0, me.z - t.at.z);
                let along = rel.dot(dir);
                let lat = (rel - dir * along).length();
                let behind = along < -(along_ext - 0.3) && along > -(along_ext + 2.0);
                if behind && lat < side_ext.max(0.6) * 0.6 {
                    return Ok(PadOut::at(*h, 1.0));
                }
                let stand = t.at - dir * (along_ext + 1.0);
                let stand = Vec3::new(stand.x, me.y.max(t.at.y - half.y), stand.z);
                if flat(stand, me) < 0.5 {
                    return Ok(PadOut::at(*h, 1.0));
                }
                self.walk(s, stand, None, me)
            }
        }
    }

    /// A stall's diagnosis: an outcome now, or the heading probe started.
    fn diagnose(&mut self, s: &dyn Sight, goal: &Goal, me: Vec3) -> Result<PadOut, Outcome> {
        if let Some(o) = self.diagnose_now(s, goal, me) {
            return Err(o);
        }
        self.l().probe = Some(Probe {
            k: 0,
            steps: 0,
            from: me,
            free: Vec::new(),
        });
        self.probe(s, me)
    }

    /// What a stall shows without stepping: a foe or thing that never took
    /// a hit, a group none of whose members he can reach, no way; none
    /// when only the probe can tell.
    fn diagnose_now(&mut self, s: &dyn Sight, goal: &Goal, me: Vec3) -> Option<Outcome> {
        let l = self.leg.as_ref().expect("a leg");
        for (n, (swings, hp)) in &l.swings {
            if *swings >= UNHIT
                && let Some(t) = s.thing(n)
                && t.life == Life::Awake
                && hp.is_some()
                && t.hp == *hp
            {
                return Some(Outcome::Unhittable {
                    foe: n.clone(),
                    swings: *swings,
                });
            }
        }
        if let Goal::Press { at, .. } = goal
            && l.presses > 0
        {
            return Some(Outcome::Unhittable {
                foe: place_name(at),
                swings: l.presses,
            });
        }
        let target = match goal {
            Goal::EndGroup { until, .. } => {
                let members = self.list_members(s);
                // Every member gone and its end never came: the group's
                // `until` is what holds (a controller waiting on more).
                if members.is_empty()
                    && let Some(c) = until
                {
                    return Some(Outcome::Unmet {
                        cond: format!("every member gone, never true: {c:?}"),
                    });
                }
                if !members.is_empty() && members.iter().all(|m| !m.way) {
                    return Some(Outcome::GroupStuck {
                        members,
                        note: None,
                    });
                }
                return None;
            }
            Goal::Reach { to, .. } | Goal::Press { at: to, .. } | Goal::Lean { toward: to, .. } => {
                place(s, to).map(|p| (p, thing_body(s, to)))
            }
            Goal::Push { block, .. } => s.thing(block).map(|t| (t.at, t.body)),
            Goal::Until(_) | Goal::Custom(_) => None,
        };
        let (to, body) = target?;
        if self.way(s, me, to, body).is_none() {
            return Some(Outcome::NoWay {
                blocker: first_blocked(s, me, to, &self.policy.grid, body),
            });
        }
        None
    }

    /// The heading probe's step: the stick full on heading k * 45 for
    /// [`PROBE_STEPS`] steps each, the headings that moved him kept.
    fn probe(&mut self, s: &dyn Sight, me: Vec3) -> Result<PadOut, Outcome> {
        let l = self.l();
        let p = l.probe.as_mut().expect("a probe");
        if p.steps == PROBE_STEPS {
            if me.distance(p.from) > PROBE_MOVE {
                p.free.push(p.k as f32 * 45.0);
            }
            p.k += 1;
            p.steps = 0;
            p.from = me;
        }
        if p.k == 8 {
            let free = std::mem::take(&mut p.free);
            if free.is_empty() {
                return Err(Outcome::NoWay {
                    blocker: Blocker::Held(me),
                });
            }
            let members = self.list_members(s);
            return Err(Outcome::DriverLost { free, members });
        }
        p.steps += 1;
        Ok(PadOut::at(p.k as f32 * 45.0, 1.0))
    }
}

/// Whether a sphere his clearance across clears the line from `a` to `b`
/// at the knee.
fn clear(seam: &dyn PhysicsSeam, a: Vec3, b: Vec3, grid: &Grid, exclude: &[BodyId]) -> bool {
    let from = a + Vec3::Y * grid.knee;
    let to = Vec3::new(b.x, b.y.max(a.y), b.z) + Vec3::Y * grid.knee;
    let r = (grid.clear - 0.1).max(0.1);
    seam.cast(
        &guac_motion::seam::Shape::Sphere { radius: r },
        guac_motion::seam::Pose::at(from),
        to - from,
        0.0,
        exclude,
    )
    .is_none()
}

/// Whether a goal's stall is diagnosed (a wait or a lean runs to its cap).
fn stalls(goal: &Goal) -> bool {
    !matches!(goal, Goal::Until(_) | Goal::Lean { .. } | Goal::Custom(_))
}

fn beyond(p: Vec3, a: Axis, v: f32, less: bool) -> bool {
    let x = match a {
        Axis::X => p.x,
        Axis::Y => p.y,
        Axis::Z => p.z,
    };
    if less { x < v } else { x > v }
}

fn place(s: &dyn Sight, p: &Place) -> Option<Vec3> {
    match p {
        Place::At(v) => Some(*v),
        Place::Thing(n) => s.thing(n).map(|t| t.at),
    }
}

fn thing_body(s: &dyn Sight, p: &Place) -> Option<BodyId> {
    match p {
        Place::At(_) => None,
        Place::Thing(n) => s.thing(n).and_then(|t| t.body),
    }
}

fn place_name(p: &Place) -> String {
    match p {
        Place::At(v) => format!("({:.2}, {:.2}, {:.2})", v.x, v.y, v.z),
        Place::Thing(n) => n.clone(),
    }
}

fn names_moved(c: &Cond, out: &mut Vec<String>) {
    match c {
        Cond::Moved(n, _) => out.push(n.clone()),
        Cond::Not(c) => names_moved(c, out),
        Cond::All(v) | Cond::Any(v) => v.iter().for_each(|c| names_moved(c, out)),
        _ => {}
    }
}

/// What blocks the straight line from `from` to `to` first, half a cell at
/// a time: a body at the knee, a cell with no ground within the grid's
/// steps, ground up a step too high.
fn first_blocked(
    s: &dyn Sight,
    from: Vec3,
    to: Vec3,
    grid: &Grid,
    body: Option<BodyId>,
) -> Blocker {
    let seam: &dyn PhysicsSeam = s.seam();
    let mut exclude = s.exclude();
    exclude.extend(body);
    let line = Vec3::new(to.x - from.x, 0.0, to.z - from.z);
    let n = (line.length() / (grid.cell * 0.5)).ceil().max(1.0) as usize;
    let mut at = from;
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let q = Vec3::new(from.x + line.x * t, at.y, from.z + line.z * t);
        let (a, b) = (at + Vec3::Y * grid.knee, q + Vec3::Y * grid.knee);
        if let Some(hit) = ground::ray(seam, a, b - a, (b - a).length(), &exclude) {
            return Blocker::Body(s.body_name(hit.body), hit.point);
        }
        if i == n {
            break;
        }
        let over = q + Vec3::Y * (grid.step_up + 0.1);
        match ground::ray(
            seam,
            over,
            Vec3::NEG_Y,
            grid.step_up + grid.step_down + 0.1,
            &exclude,
        ) {
            Some(g) if g.point.y - at.y > grid.step_up => return Blocker::TooHigh(g.point),
            Some(g) => at = g.point,
            None => return Blocker::NoGround(q),
        }
    }
    Blocker::Unseen
}
