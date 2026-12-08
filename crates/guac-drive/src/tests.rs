//! The driver on built arenas over `ParryWorld`, no disc: each test ends in
//! the outcome class it is named for. The arena's hero is a toy (a sphere
//! moved by the stick at 5 m/s, dropped onto what's under it), its foes and
//! block toy rules; what's under test is the driver's reading of them.

use guac_motion::parry::ParryWorld;
use guac_motion::seam::{Body, BodyId, BodyKind, Collider, PhysicsSeam, Pose, Quat, Shape, Vec3};

use crate::goal::{Axis, Cond, Goal, Leg, Place};
use crate::report::{Blocker, Outcome, Reach, Report};
use crate::sight::{HeroNow, Life, Scene, Sight, Thing};
use crate::{Driver, Health, Policy, Step};

const HERO_R: f32 = 0.4;

fn block(id: u32, min: Vec3, max: Vec3) -> Body {
    Body {
        id: BodyId(id),
        kind: BodyKind::Kinematic,
        collider: Collider::Convex(Shape::Box {
            half_extents: (max - min) * 0.5,
            margin: 0.0,
        }),
        pose: Pose::new((min + max) * 0.5, Quat::IDENTITY),
    }
}

#[derive(Clone, Debug)]
enum Kind {
    /// Wakes when he's within `wake` (never at 0), chases him if `chases`,
    /// loses 10 a swing within 3 m if `hittable`, hurts him `bite` a second
    /// within 1.5 m.
    Foe {
        wake: f32,
        chases: bool,
        hittable: bool,
        bite: f32,
    },
    /// Moves 0.05 m a step along `heading` while he pushes into its face
    /// across from it with the stick on that heading; no other face moves
    /// it.
    Block {
        heading: f32,
    },
    Plain,
}

#[derive(Clone, Debug)]
struct T {
    name: String,
    at: Vec3,
    life: Life,
    hp: Option<f32>,
    behaviour: String,
    body: Option<Body>,
    kind: Kind,
}

/// A rule of the arena's: at a step, what it does.
type Rule = (u32, fn(&mut Arena));

struct Arena {
    world: ParryWorld,
    hero: Vec3,
    health: f32,
    things: Vec<T>,
    groups: Vec<(String, Vec<String>)>,
    step: u32,
    stops: Vec<String>,
    /// Steps at which a rule of the arena's runs.
    rules: Vec<Rule>,
    /// While true, the stick moves him the other way (a lost driver's
    /// arena).
    mirror: Option<fn(Vec3) -> bool>,
    /// The stick moves him nowhere (glued: a hold no way shows).
    glued: bool,
    /// The run shows no hero (between a swap's two, say).
    heroless: bool,
}

impl Arena {
    fn new(bodies: Vec<Body>, hero: Vec3) -> Arena {
        Arena {
            world: ParryWorld::new(&bodies).unwrap(),
            hero,
            health: 100.0,
            things: Vec::new(),
            groups: Vec::new(),
            step: 0,
            stops: Vec::new(),
            rules: Vec::new(),
            mirror: None,
            glued: false,
            heroless: false,
        }
    }

    fn add(&mut self, name: &str, at: Vec3, kind: Kind, body: Option<Body>) {
        if let Some(b) = &body {
            self.world.set_body(b).unwrap();
        }
        let life = match kind {
            Kind::Foe { .. } => Life::Asleep,
            _ => Life::Awake,
        };
        let hp = matches!(kind, Kind::Foe { .. }).then_some(30.0);
        self.things.push(T {
            name: name.to_owned(),
            at,
            life,
            hp,
            behaviour: "idle".into(),
            body,
            kind,
        });
    }

    fn foe(&mut self, name: &str, at: Vec3, wake: f32, hittable: bool) {
        self.add(
            name,
            at,
            Kind::Foe {
                wake,
                chases: true,
                hittable,
                bite: 0.0,
            },
            None,
        );
    }

    fn thing_mut(&mut self, name: &str) -> &mut T {
        self.things.iter_mut().find(|t| t.name == name).unwrap()
    }

    /// One step of the toy world under the driver's pad.
    fn play(&mut self, pad: crate::PadOut) {
        let mut dir = pad
            .heading
            .map(|h| Vec3::new(h.to_radians().sin(), 0.0, h.to_radians().cos()))
            .unwrap_or(Vec3::ZERO);
        if self.mirror.is_some_and(|m| m(self.hero)) {
            dir = -dir;
        }
        let motion = if self.glued {
            Vec3::ZERO
        } else {
            dir * pad.push * 5.0 / 60.0
        };
        let centre = self.hero + Vec3::Y * (HERO_R + 0.1);
        let sphere = Shape::Sphere { radius: HERO_R };
        let mut hit_body = None;
        if motion.length() > 0.0 {
            match self.world.cast(&sphere, Pose::at(centre), motion, 0.0, &[]) {
                Some(c) => {
                    let f = (c.fraction - 0.02).max(0.0);
                    self.hero += motion * f;
                    hit_body = c.planes.first().map(|p| p.body);
                    // Slid along what it met, once.
                    if let Some(p) = c.planes.first() {
                        let n = Vec3::new(p.normal.x, 0.0, p.normal.z).normalize_or_zero();
                        let rest = motion * (1.0 - f);
                        let slide = rest - n * rest.dot(n);
                        let at = self.hero + Vec3::Y * (HERO_R + 0.1);
                        if slide.length() > 1e-4
                            && self
                                .world
                                .cast(&sphere, Pose::at(at), slide, 0.0, &[])
                                .is_none()
                        {
                            self.hero += slide;
                        }
                    }
                }
                None => self.hero += motion,
            }
        }
        // Onto what's under him, within a 0.7 m step; else he falls.
        let over = self.hero + Vec3::Y * 0.7;
        match self.world.ray(over, Vec3::NEG_Y, 0.9, &[]) {
            Some(g) if g.normal.y > 0.7 => self.hero.y = g.point.y,
            _ => self.hero.y -= 0.3,
        }
        if self.hero.y < -10.0 {
            self.health = 0.0;
        }
        // The block's one face.
        let me = self.hero;
        let mut moved = None;
        for t in &mut self.things {
            if let Kind::Block { heading } = t.kind
                && let Some(b) = &t.body
                && hit_body == Some(b.id)
                && pad.heading.is_some_and(|h| {
                    let d = (h - heading).rem_euclid(360.0);
                    !(30.0..=330.0).contains(&d)
                })
            {
                let d = Vec3::new(heading.to_radians().sin(), 0.0, heading.to_radians().cos());
                // Only from behind it along its heading, and only where
                // nothing stops it.
                let shape = match b.collider {
                    Collider::Convex(sh) => sh,
                    _ => unreachable!(),
                };
                let free = self
                    .world
                    .cast(&shape, b.pose, d * 0.05, 0.0, &[b.id])
                    .is_none();
                if free && (me - t.at).dot(d) < 0.0 {
                    t.at += d * 0.05;
                    let mut nb = b.clone();
                    nb.pose.position += d * 0.05;
                    moved = Some(nb.clone());
                    t.body = Some(nb);
                }
            }
        }
        if let Some(b) = moved {
            self.world.set_body(&b).unwrap();
        }
        // Foes.
        let swing = pad.actions[0];
        let step = self.step;
        for t in &mut self.things {
            if let Kind::Foe {
                wake,
                chases,
                hittable,
                bite,
            } = t.kind
            {
                let d = Vec3::new(me.x - t.at.x, 0.0, me.z - t.at.z);
                if t.life == Life::Asleep && wake > 0.0 && d.length() < wake {
                    t.life = Life::Awake;
                    t.behaviour = "battle".into();
                }
                if t.life != Life::Awake {
                    continue;
                }
                if chases && d.length() > 1.2 {
                    t.at += d.normalize() * (2.0 / 60.0);
                }
                if swing && hittable && d.length() < 3.0 {
                    let hp = t.hp.unwrap() - 10.0;
                    t.hp = Some(hp);
                    if hp <= 0.0 {
                        t.life = Life::Gone;
                    }
                }
                if bite > 0.0 && d.length() < 1.5 && step.is_multiple_of(60) {
                    self.health -= bite;
                }
            }
        }
        self.step += 1;
        let rules: Vec<Rule> = self.rules.clone();
        for (at, rule) in rules {
            if at == self.step {
                rule(self);
            }
        }
    }

    /// The list played to its end or `most` steps.
    fn run(&mut self, legs: &[Leg], policy: Policy, most: u32) -> Report {
        let mut d = Driver::new(legs, policy);
        for _ in 0..most {
            match d.step(self) {
                Step::Play(pad) => self.play(pad),
                Step::Feed(h) => self.health = h,
                Step::Custom(_) => {
                    let o = Outcome::Reached {
                        how: Reach::Planned,
                        ratio: 1.0,
                    };
                    d.custom_done(self, o);
                }
                Step::Done => break,
            }
        }
        d.report().clone()
    }
}

impl Sight for Arena {
    fn step(&self) -> u32 {
        self.step
    }
    fn hero(&self) -> Option<HeroNow> {
        if self.heroless {
            return None;
        }
        Some(HeroNow {
            pivot: self.hero,
            health: Some(self.health),
        })
    }
    fn seam(&self) -> &dyn PhysicsSeam {
        &self.world
    }
    fn exclude(&self) -> Vec<BodyId> {
        Vec::new()
    }
    fn fit(&self) -> Option<crate::Fit> {
        None
    }
    fn thing(&self, name: &str) -> Option<Thing> {
        let (i, t) = self
            .things
            .iter()
            .enumerate()
            .find(|(_, t)| t.name == name)?;
        Some(Thing {
            handle: i as u64,
            at: t.at,
            life: t.life,
            behaviour: t.behaviour.clone(),
            hp: t.hp,
            body: t.body.as_ref().map(|b| b.id),
            half: t.body.as_ref().map(|b| match b.collider {
                Collider::Convex(Shape::Box { half_extents, .. }) => half_extents,
                _ => Vec3::splat(0.5),
            }),
        })
    }
    fn group(&self, set: &str) -> Option<Vec<String>> {
        let g = &self.groups.iter().find(|(n, _)| n == set)?.1;
        Some(
            g.iter()
                .filter(|m| {
                    self.things
                        .iter()
                        .any(|t| &t.name == *m && t.life != Life::Gone)
                })
                .cloned()
                .collect(),
        )
    }
    fn local(&self, _: &str, _: &str) -> Option<i32> {
        None
    }
    fn scene(&self) -> Scene {
        Scene::Play
    }
    fn body_name(&self, body: BodyId) -> String {
        self.things
            .iter()
            .find(|t| t.body.as_ref().is_some_and(|b| b.id == body))
            .map_or_else(|| format!("body {}", body.0), |t| t.name.clone())
    }
    fn stops(&self) -> usize {
        self.stops.len()
    }
    fn stop(&self, i: usize) -> String {
        self.stops[i].clone()
    }
}

fn floor(id: u32, min: Vec3, max: Vec3) -> Body {
    Body {
        kind: BodyKind::Static,
        ..block(id, min, max)
    }
}

/// A 60 m floor at y 0.
fn open() -> Vec<Body> {
    vec![floor(
        1,
        Vec3::new(-30.0, -1.0, -30.0),
        Vec3::new(30.0, 0.0, 30.0),
    )]
}

/// The floor and a 3 m wall along x at z 0, from x -10 to 10.
fn walled() -> Vec<Body> {
    let mut b = open();
    b.push(floor(
        2,
        Vec3::new(-10.0, 0.0, -0.5),
        Vec3::new(10.0, 3.0, 0.5),
    ));
    b
}

fn quick() -> Policy {
    Policy {
        stall: 240,
        ..Policy::default()
    }
}

fn outcome(r: &Report, leg: &str) -> Outcome {
    r.leg(leg)
        .unwrap_or_else(|| panic!("{leg} in {r}"))
        .outcome
        .clone()
}

#[test]
fn a_wall_between_is_routed_round_and_reached() {
    let mut a = Arena::new(walled(), Vec3::new(0.0, 0.0, -5.0));
    let legs = [Leg::reach(
        "past the wall",
        Place::At(Vec3::new(0.0, 0.0, 5.0)),
        1200,
    )];
    let r = a.run(&legs, quick(), 2000);
    println!("{r}");
    let o = outcome(&r, "past the wall");
    let Outcome::Reached { how, ratio } = o else {
        panic!("{o}");
    };
    // Round an end: 10 m along and back, against a 10 m straight line.
    assert_eq!(how, Reach::Planned, "{r}");
    assert!(ratio < 1.2, "{ratio}");
    let l = r.leg("past the wall").unwrap();
    assert!(l.planned > 20.0, "round the wall's end: {}", l.planned);
    assert!(a.hero.z > 4.0, "{}", a.hero);
}

#[test]
fn a_reach_past_its_detour_limit_fails_as_detoured() {
    // A way 6 m round a wall, then a second wall laid across the first
    // plan's way as he comes (an invisible wall's stand-in): the leg is
    // reached, by a way far over the plan.
    let mut a = Arena::new(walled(), Vec3::new(0.0, 0.0, -5.0));
    a.rules.push((30, |a: &mut Arena| {
        for (id, x) in [(7u32, 10.0f32), (8, -10.0)] {
            let w = block(
                id,
                Vec3::new(x - 0.5, 0.0, -12.0),
                Vec3::new(x + 0.5, 3.0, 0.5),
            );
            a.world.set_body(&w).unwrap();
        }
    }));
    let legs = [Leg::reach("past the wall", Place::At(Vec3::new(0.0, 0.0, 5.0)), 3000).detour(1.3)];
    let r = a.run(&legs, quick(), 4000);
    println!("{r}");
    let l = r.leg("past the wall").unwrap();
    assert!(
        matches!(l.outcome, Outcome::Reached { how: Reach::Detoured, ratio } if ratio > 1.3),
        "{r}"
    );
    assert!(l.failed(), "over its limit: {r}");
    assert!(!r.passed());
}

#[test]
fn a_place_already_reached_is_already_true() {
    let mut a = Arena::new(open(), Vec3::new(0.0, 0.0, 0.0));
    let legs = [Leg::reach("here", Place::At(Vec3::new(0.3, 0.0, 0.0)), 100)];
    let r = a.run(&legs, quick(), 200);
    assert_eq!(
        outcome(&r, "here"),
        Outcome::Reached {
            how: Reach::AlreadyTrue,
            ratio: 1.0
        }
    );
}

#[test]
fn a_pit_is_no_way_and_he_never_walks_into_it() {
    // Two floors with a 6 m gap and nothing under it.
    let bodies = vec![
        floor(1, Vec3::new(-30.0, -1.0, -30.0), Vec3::new(30.0, 0.0, -3.0)),
        floor(2, Vec3::new(-30.0, -1.0, 3.0), Vec3::new(30.0, 0.0, 30.0)),
    ];
    let mut a = Arena::new(bodies, Vec3::new(0.0, 0.0, -8.0));
    let legs = [Leg::reach(
        "over the pit",
        Place::At(Vec3::new(0.0, 0.0, 8.0)),
        1200,
    )];
    let r = a.run(&legs, quick(), 2000);
    println!("{r}");
    let o = outcome(&r, "over the pit");
    assert!(
        matches!(o, Outcome::NoWay { blocker: Blocker::NoGround(p) } if p.z > -3.5 && p.z < 3.0),
        "{o}"
    );
    assert!(a.hero.y > -0.1, "never in the pit: {}", a.hero);
    assert_eq!(a.health, 100.0);
}

#[test]
fn a_member_asleep_in_its_set_is_a_group_stuck() {
    let mut a = Arena::new(open(), Vec3::new(0.0, 0.0, 0.0));
    a.foe("near", Vec3::new(4.0, 0.0, 4.0), 10.0, true);
    // Asleep for good, 20 m off.
    a.foe("sleeper", Vec3::new(-20.0, 0.0, 15.0), 0.0, true);
    a.groups
        .push(("yard".into(), vec!["near".into(), "sleeper".into()]));
    let legs = [Leg::end_set("the yard", "yard", 3000)];
    let r = a.run(&legs, quick(), 4000);
    println!("{r}");
    let o = outcome(&r, "the yard");
    let Outcome::GroupStuck { members, .. } = &o else {
        panic!("{o}");
    };
    assert_eq!(members.len(), 1, "{o}");
    assert_eq!(members[0].name, "sleeper");
    assert_eq!(members[0].life, Life::Asleep);
    assert!(!members[0].way);
    assert_eq!(
        a.thing_mut("near").life,
        Life::Gone,
        "the one he could reach beaten"
    );
}

/// A member in the world whose script never runs (unlisted: openspec
/// AS.1020's form) is named as such, never fought.
#[test]
fn a_member_inert_in_its_set_is_a_group_stuck() {
    let mut a = Arena::new(open(), Vec3::new(0.0, 0.0, 0.0));
    a.foe("near", Vec3::new(4.0, 0.0, 4.0), 10.0, true);
    a.foe("unlisted", Vec3::new(-3.0, 0.0, 3.0), 10.0, true);
    a.thing_mut("unlisted").life = Life::Inert;
    a.groups
        .push(("yard".into(), vec!["near".into(), "unlisted".into()]));
    let legs = [Leg::end_set("the yard", "yard", 3000)];
    let r = a.run(&legs, quick(), 4000);
    println!("{r}");
    let o = outcome(&r, "the yard");
    let Outcome::GroupStuck { members, .. } = &o else {
        panic!("{o}");
    };
    assert_eq!(members.len(), 1, "{o}");
    assert_eq!(members[0].name, "unlisted");
    assert_eq!(members[0].life, Life::Inert);
    assert!(
        !r.leg("the yard")
            .unwrap()
            .fought
            .contains(&"unlisted".to_owned())
    );
}

#[test]
fn a_foe_that_never_loses_health_is_unhittable() {
    let mut a = Arena::new(open(), Vec3::new(0.0, 0.0, 0.0));
    a.foe("stone", Vec3::new(5.0, 0.0, 0.0), 10.0, false);
    a.groups.push(("yard".into(), vec!["stone".into()]));
    let legs = [Leg::end_set("the yard", "yard", 3000)];
    let r = a.run(&legs, quick(), 4000);
    println!("{r}");
    let o = outcome(&r, "the yard");
    assert!(
        matches!(&o, Outcome::Unhittable { foe, swings } if foe == "stone" && *swings >= 10),
        "{o}"
    );
}

/// The floor, a wall along x at z 0 with a 3 m doorway at x 0, and a box
/// across the doorway named `door`.
fn doorway() -> Arena {
    let mut b = open();
    b.push(floor(
        2,
        Vec3::new(-20.0, 0.0, -0.5),
        Vec3::new(-1.5, 3.0, 0.5),
    ));
    b.push(floor(
        3,
        Vec3::new(1.5, 0.0, -0.5),
        Vec3::new(20.0, 3.0, 0.5),
    ));
    // Round the wall's ends: shut too, so the doorway is the one way.
    b.push(floor(
        4,
        Vec3::new(-20.5, 0.0, -30.0),
        Vec3::new(-19.5, 3.0, 30.0),
    ));
    b.push(floor(
        5,
        Vec3::new(19.5, 0.0, -30.0),
        Vec3::new(20.5, 3.0, 30.0),
    ));
    let mut a = Arena::new(b, Vec3::new(0.0, 0.0, -6.0));
    let door = block(20, Vec3::new(-1.5, 0.0, -0.4), Vec3::new(1.5, 3.0, 0.4));
    a.add("door", Vec3::new(0.0, 0.0, 0.0), Kind::Plain, Some(door));
    a.add("lever", Vec3::new(5.0, 0.0, -6.0), Kind::Plain, None);
    a
}

fn open_the_door(a: &mut Arena) {
    a.world.remove_body(BodyId(20));
    let d = a.thing_mut("door");
    d.body = None;
    d.life = Life::Gone;
}

fn lever_done(a: &mut Arena) {
    a.thing_mut("lever").behaviour = "done".into();
}

#[test]
fn a_box_across_a_door_is_no_way_naming_it() {
    let mut a = doorway();
    let legs = [Leg::reach(
        "through the door",
        Place::At(Vec3::new(0.0, 0.0, 6.0)),
        1200,
    )];
    let r = a.run(&legs, quick(), 2000);
    println!("{r}");
    let o = outcome(&r, "through the door");
    assert!(
        matches!(&o, Outcome::NoWay { blocker: Blocker::Body(n, _) } if n == "door"),
        "{o}"
    );
}

#[test]
fn a_door_that_must_hold_until_its_lever_holds() {
    let past = Place::At(Vec3::new(0.0, 0.0, 6.0));
    let legs = [
        Leg::until("the lever", Cond::is("lever", "done"), 600).holds(Cond::no_way(past.clone()))
    ];
    // Held shut until the lever: reached.
    let mut a = doorway();
    a.rules.push((200, lever_done));
    a.rules.push((260, open_the_door));
    let r = a.run(&legs, quick(), 1000);
    println!("{r}");
    assert!(
        matches!(outcome(&r, "the lever"), Outcome::Reached { .. }),
        "{r}"
    );
    // Opened before the lever: the holds condition breaks, named.
    let mut a = doorway();
    a.rules.push((100, open_the_door));
    a.rules.push((200, lever_done));
    let r = a.run(&legs, quick(), 1000);
    println!("{r}");
    let o = outcome(&r, "the lever");
    assert!(
        matches!(&o, Outcome::Unmet { cond } if cond.contains("held no more") && cond.contains("NoWay")),
        "{o}"
    );
}

#[test]
fn a_block_is_pushed_by_its_one_face() {
    // The block moves only east (heading 90), from its west face; he
    // starts east of it, so he has to walk round to that face.
    let mut a = Arena::new(open(), Vec3::new(6.0, 0.0, 6.0));
    let b = block(30, Vec3::new(-1.0, 0.0, 4.0), Vec3::new(1.0, 2.0, 6.0));
    a.add(
        "block",
        Vec3::new(0.0, 0.0, 5.0),
        Kind::Block { heading: 90.0 },
        Some(b),
    );
    let legs = [Leg::new(
        "the block east",
        Goal::Push {
            block: "block".into(),
            heading: 90.0,
            until: Cond::Beyond("block".into(), Axis::X, 3.0, false),
        },
        3000,
    )];
    let r = a.run(&legs, quick(), 4000);
    println!("{r}");
    assert!(
        matches!(outcome(&r, "the block east"), Outcome::Reached { .. }),
        "{r}"
    );
    let t = a.thing_mut("block");
    assert!(t.at.x > 3.0 && (t.at.z - 5.0).abs() < 1e-3, "{}", t.at);
}

/// A block pushed until it has moved and rests against a stop: `Moved`
/// measured from where the leg found it, `Rests` watched inside an `All`.
#[test]
fn a_block_pushed_until_it_rests_against_a_stop() {
    let mut b = open();
    b.push(floor(
        31,
        Vec3::new(5.0, 0.0, 3.0),
        Vec3::new(6.0, 3.0, 7.0),
    ));
    let mut a = Arena::new(b, Vec3::new(-6.0, 0.0, 5.0));
    let blk = block(30, Vec3::new(-1.0, 0.0, 4.0), Vec3::new(1.0, 2.0, 6.0));
    a.add(
        "block",
        Vec3::new(0.0, 0.0, 5.0),
        Kind::Block { heading: 90.0 },
        Some(blk),
    );
    let legs = [Leg::new(
        "east to the stop",
        Goal::Push {
            block: "block".into(),
            heading: 90.0,
            until: Cond::All(vec![
                Cond::Moved("block".into(), 2.0),
                Cond::Rests("block".into(), 60),
            ]),
        },
        3000,
    )];
    let r = a.run(&legs, quick(), 4000);
    println!("{r}");
    assert!(
        matches!(outcome(&r, "east to the stop"), Outcome::Reached { .. }),
        "{r}"
    );
    let x = a.thing_mut("block").at.x;
    assert!(x > 3.5 && x < 4.1, "against the stop: {x}");
}

/// A `Rests` inside an `All` keeps its record while an earlier part is
/// false: the block has stood since the leg began, so the leg ends the step
/// the lever comes, not 120 steps after it.
#[test]
fn a_rest_is_watched_while_the_rest_of_its_all_is_false() {
    let mut a = Arena::new(open(), Vec3::new(-6.0, 0.0, 5.0));
    let blk = block(30, Vec3::new(-1.0, 0.0, 4.0), Vec3::new(1.0, 2.0, 6.0));
    a.add(
        "block",
        Vec3::new(0.0, 0.0, 5.0),
        Kind::Block { heading: 90.0 },
        Some(blk),
    );
    a.add("lever", Vec3::new(5.0, 0.0, -6.0), Kind::Plain, None);
    a.rules.push((200, lever_done));
    let legs = [Leg::until(
        "the lever, the block still",
        Cond::All(vec![
            Cond::is("lever", "done"),
            Cond::Rests("block".into(), 120),
        ]),
        600,
    )];
    let r = a.run(&legs, quick(), 1000);
    println!("{r}");
    let l = r.leg("the lever, the block still").unwrap();
    assert!(matches!(l.outcome, Outcome::Reached { .. }), "{r}");
    assert!(l.steps <= 202, "ended {} steps in", l.steps);
}

#[test]
fn a_fight_on_the_way_is_fought_and_the_walk_goes_on() {
    let mut a = Arena::new(open(), Vec3::new(0.0, 0.0, -20.0));
    a.foe("ambush", Vec3::new(3.0, 0.0, 0.0), 8.0, true);
    a.groups.push(("foes".into(), vec!["ambush".into()]));
    let legs = [Leg::reach(
        "north",
        Place::At(Vec3::new(0.0, 0.0, 20.0)),
        3000,
    )];
    let policy = Policy {
        foes: vec!["foes".into()],
        ..quick()
    };
    let r = a.run(&legs, policy, 4000);
    println!("{r}");
    let l = r.leg("north").unwrap();
    assert!(matches!(l.outcome, Outcome::Reached { .. }), "{r}");
    assert_eq!(l.fought, vec!["ambush".to_owned()], "{r}");
    assert_eq!(a.thing_mut("ambush").life, Life::Gone, "beaten on the way");
    // With fights off on the leg, the same foe is walked past standing.
    let mut a = Arena::new(open(), Vec3::new(0.0, 0.0, -20.0));
    a.foe("ambush", Vec3::new(3.0, 0.0, 0.0), 8.0, true);
    a.groups.push(("foes".into(), vec!["ambush".into()]));
    let legs = [Leg::reach("north", Place::At(Vec3::new(0.0, 0.0, 20.0)), 3000).no_fights()];
    let policy = Policy {
        foes: vec!["foes".into()],
        ..quick()
    };
    let r = a.run(&legs, policy, 4000);
    assert!(r.leg("north").unwrap().fought.is_empty(), "{r}");
    assert_eq!(a.thing_mut("ambush").life, Life::Awake);
}

#[test]
fn the_same_list_twice_is_the_same_report() {
    let play = || {
        let mut a = Arena::new(walled(), Vec3::new(0.0, 0.0, -10.0));
        a.foe("a", Vec3::new(-4.0, 0.0, 6.0), 8.0, true);
        a.foe("b", Vec3::new(4.0, 0.0, 6.0), 8.0, true);
        a.groups.push(("foes".into(), vec!["a".into(), "b".into()]));
        let legs = [
            Leg::reach("past the wall", Place::At(Vec3::new(0.0, 0.0, 5.0)), 2000),
            Leg::end_set("the two", "foes", 3000),
        ];
        let policy = Policy {
            foes: vec!["foes".into()],
            ..quick()
        };
        let r = a.run(&legs, policy, 6000);
        (r, a.hero, a.step)
    };
    let (r1, h1, s1) = play();
    let (r2, h2, s2) = play();
    println!("{r1}");
    assert!(r1.passed(), "{r1}");
    assert_eq!(r1, r2);
    assert_eq!((h1, s1), (h2, s2));
}

#[test]
fn a_hero_with_no_health_left_died_and_food_is_counted() {
    let biter = Kind::Foe {
        wake: 10.0,
        chases: true,
        hittable: false,
        bite: 30.0,
    };
    let legs = [Leg::until("stand", Cond::is("nothing", "ever"), 1000)];
    // As is: he dies.
    let mut a = Arena::new(open(), Vec3::ZERO);
    a.add("biter", Vec3::new(3.0, 0.0, 0.0), biter.clone(), None);
    a.groups.push(("foes".into(), vec!["biter".into()]));
    let r = a.run(&legs, quick(), 2000);
    println!("{r}");
    assert_eq!(outcome(&r, "stand"), Outcome::Died { fed: 0 });
    // Fed: counted, and past its limit died.
    let mut a = Arena::new(open(), Vec3::ZERO);
    a.add("biter", Vec3::new(3.0, 0.0, 0.0), biter, None);
    let policy = Policy {
        health: Health::Fed {
            under: 0.5,
            to: 1.0,
            most: 3,
        },
        ..quick()
    };
    let r = a.run(&legs, policy, 2000);
    println!("{r}");
    assert_eq!(outcome(&r, "stand"), Outcome::Died { fed: 3 });
}

#[test]
fn a_driver_that_gets_nowhere_on_a_way_is_lost_and_names_his_free_headings() {
    // Past z -5 the stick moves him the other way: the way is there, he's
    // free, the driver gets nowhere.
    let mut a = Arena::new(open(), Vec3::new(0.0, 0.0, -10.0));
    a.mirror = Some(|p: Vec3| p.z > -5.0);
    let legs = [Leg::reach(
        "north",
        Place::At(Vec3::new(0.0, 0.0, 10.0)),
        3000,
    )];
    let r = a.run(&legs, quick(), 4000);
    println!("{r}");
    let o = outcome(&r, "north");
    assert!(
        matches!(&o, Outcome::DriverLost { free, .. } if !free.is_empty()),
        "{o}"
    );
}

#[test]
fn a_hero_held_on_every_heading_is_no_way_held() {
    // A way there, the stick moving him nowhere: the probe says held.
    let mut a = Arena::new(open(), Vec3::ZERO);
    a.glued = true;
    let legs = [Leg::reach(
        "east",
        Place::At(Vec3::new(8.0, 0.0, 0.0)),
        3000,
    )];
    let r = a.run(&legs, quick(), 4000);
    println!("{r}");
    let o = outcome(&r, "east");
    assert!(
        matches!(o, Outcome::NoWay { blocker: Blocker::Held(p) } if p.length() < 1e-3),
        "{o}"
    );
    // Boxed in: no way, the box's wall named.
    let mut b = open();
    for (id, min, max) in [
        (40, Vec3::new(-1.0, 0.0, -1.0), Vec3::new(-0.45, 3.0, 1.0)),
        (41, Vec3::new(0.45, 0.0, -1.0), Vec3::new(1.0, 3.0, 1.0)),
        (42, Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 3.0, -0.45)),
        (43, Vec3::new(-1.0, 0.0, 0.45), Vec3::new(1.0, 3.0, 1.0)),
    ] {
        b.push(block(id, min, max));
    }
    let mut a = Arena::new(b, Vec3::ZERO);
    let r = a.run(&legs, quick(), 4000);
    println!("{r}");
    let o = outcome(&r, "east");
    assert!(
        matches!(&o, Outcome::NoWay { blocker: Blocker::Body(n, _) } if n == "body 41"),
        "{o}"
    );
}

#[test]
fn a_cap_spent_while_progressing_is_timed_out() {
    let mut a = Arena::new(open(), Vec3::new(0.0, 0.0, -25.0));
    let legs = [Leg::reach("far", Place::At(Vec3::new(0.0, 0.0, 25.0)), 120)];
    let r = a.run(&legs, quick(), 400);
    assert_eq!(outcome(&r, "far"), Outcome::TimedOut, "{r}");
}

#[test]
fn a_script_stop_ends_the_leg_stopped_and_the_rest_not_run() {
    let mut a = Arena::new(open(), Vec3::new(0.0, 0.0, -25.0));
    a.rules
        .push((50, |a: &mut Arena| a.stops.push("a script halted".into())));
    let legs = [
        Leg::reach("far", Place::At(Vec3::new(0.0, 0.0, 25.0)), 3000),
        Leg::reach("back", Place::At(Vec3::new(0.0, 0.0, -25.0)), 3000),
    ];
    let r = a.run(&legs, quick(), 4000);
    assert_eq!(
        outcome(&r, "far"),
        Outcome::Stopped {
            what: "a script halted".into()
        }
    );
    assert_eq!(outcome(&r, "back"), Outcome::NotRun);
}

#[test]
fn a_must_false_at_the_end_is_unmet_and_a_custom_piece_is_asked_for() {
    let mut a = Arena::new(open(), Vec3::ZERO);
    let legs = [
        Leg::custom("a ride", "ride", 100),
        Leg::reach("near", Place::At(Vec3::new(3.0, 0.0, 0.0)), 600)
            .must(Cond::is("lever", "done")),
    ];
    a.add("lever", Vec3::new(5.0, 0.0, -6.0), Kind::Plain, None);
    let r = a.run(&legs, quick(), 1000);
    println!("{r}");
    assert!(matches!(outcome(&r, "a ride"), Outcome::Reached { .. }));
    assert!(matches!(outcome(&r, "near"), Outcome::Unmet { cond } if cond.starts_with("must")));
}

/// A lean whose condition never comes true ends unmet at its cap, never
/// reached: a cap is no goal (the av-drive-core review; 209's fence leans
/// run 300 steps).
#[test]
fn a_lean_that_never_comes_true_is_unmet_at_its_cap() {
    let mut a = Arena::new(walled(), Vec3::new(0.0, 0.0, -3.0));
    let legs = [Leg::new(
        "lean on the wall",
        Goal::Lean {
            toward: Place::At(Vec3::new(0.0, 0.0, 5.0)),
            until: Cond::Hurt,
        },
        120,
    )];
    let r = a.run(&legs, quick(), 400);
    println!("{r}");
    let l = r.leg("lean on the wall").unwrap();
    assert!(
        matches!(&l.outcome, Outcome::Unmet { cond } if cond.contains("Hurt")),
        "{r}"
    );
    assert!(l.failed() && !r.passed(), "{r}");
}

/// Two foes the same distance off: the lower handle is fought first, in
/// whatever order the list names them (the av-drive-core review).
#[test]
fn a_tie_between_two_foes_goes_to_the_lower_handle() {
    let mut a = Arena::new(open(), Vec3::ZERO);
    a.foe("first", Vec3::new(-4.0, 0.0, 0.0), 10.0, true);
    a.foe("second", Vec3::new(4.0, 0.0, 0.0), 10.0, true);
    a.thing_mut("first").life = Life::Awake;
    a.thing_mut("second").life = Life::Awake;
    let legs = [Leg::end_members("the two", &["second", "first"], 3000)];
    let r = a.run(&legs, quick(), 4000);
    println!("{r}");
    let l = r.leg("the two").unwrap();
    assert!(matches!(l.outcome, Outcome::Reached { .. }), "{r}");
    assert_eq!(l.fought.first().map(String::as_str), Some("first"), "{r}");
}

/// Every class but a reach fails its leg and the list (the av-drive-core
/// review: no class passes by printing alone).
#[test]
fn every_outcome_but_a_reach_fails() {
    let m = || crate::report::Member {
        name: "m".into(),
        behaviour: "idle".into(),
        life: Life::Awake,
        at: Vec3::ZERO,
        under: 0.0,
        way: false,
    };
    let failing = [
        Outcome::Died { fed: 0 },
        Outcome::NoWay {
            blocker: Blocker::Unseen,
        },
        Outcome::GroupStuck {
            members: vec![m()],
            note: None,
        },
        Outcome::Unhittable {
            foe: "f".into(),
            swings: 10,
        },
        Outcome::DriverLost {
            free: Vec::new(),
            members: vec![m()],
        },
        Outcome::TimedOut,
        Outcome::Stopped { what: "s".into() },
        Outcome::Unmet { cond: "c".into() },
        Outcome::NotRun,
    ];
    let leg = |outcome: Outcome, detour: Option<f32>| crate::report::LegReport {
        name: "leg",
        outcome,
        from: 0,
        steps: 1,
        fed: 0,
        planned: 0.0,
        walked: 0.0,
        lost: 0.0,
        unfitted: 0,
        fought: Vec::new(),
        detour,
    };
    for o in failing {
        let r = Report {
            legs: vec![leg(o.clone(), None)],
        };
        assert!(!r.passed(), "{o} passed");
    }
    let reached = |ratio| Outcome::Reached {
        how: Reach::Detoured,
        ratio,
    };
    assert!(
        Report {
            legs: vec![leg(reached(1.5), None)]
        }
        .passed()
    );
    assert!(
        !Report {
            legs: vec![leg(reached(1.5), Some(1.4))]
        }
        .passed()
    );
}

/// A panic in a step (the bench's death census, a script's assert) given
/// to `fail_step` ends the leg stopped with its text, a group's leg group
/// stuck with its members and the text, and the rest not run: the list
/// fails (the av-drive-core review).
#[test]
fn a_panic_in_a_step_ends_the_leg_and_the_list_fails() {
    let mut a = Arena::new(open(), Vec3::new(0.0, 0.0, -25.0));
    let legs = [
        Leg::reach("far", Place::At(Vec3::new(0.0, 0.0, 25.0)), 3000),
        Leg::reach("back", Place::At(Vec3::new(0.0, 0.0, -25.0)), 3000),
    ];
    let mut d = Driver::new(&legs, quick());
    for _ in 0..40 {
        match d.step(&a) {
            Step::Play(pad) => a.play(pad),
            other => panic!("{other:?}"),
        }
    }
    d.fail_step(&a, "a death held too long".into());
    assert_eq!(d.step(&a), Step::Done);
    let r = d.report().clone();
    assert_eq!(
        outcome(&r, "far"),
        Outcome::Stopped {
            what: "a death held too long".into()
        }
    );
    assert_eq!(outcome(&r, "back"), Outcome::NotRun);
    assert!(!r.passed());

    let mut a = Arena::new(open(), Vec3::ZERO);
    a.foe("stone", Vec3::new(5.0, 0.0, 0.0), 10.0, true);
    a.groups.push(("yard".into(), vec!["stone".into()]));
    let legs = [Leg::end_set("the yard", "yard", 3000)];
    let mut d = Driver::new(&legs, quick());
    for _ in 0..10 {
        match d.step(&a) {
            Step::Play(pad) => a.play(pad),
            other => panic!("{other:?}"),
        }
    }
    d.fail_step(&a, "a death held too long".into());
    let r = d.report().clone();
    let o = outcome(&r, "the yard");
    assert!(
        matches!(&o, Outcome::GroupStuck { members, note: Some(n) }
            if members.iter().any(|m| m.name == "stone") && n == "a death held too long"),
        "{o}"
    );
    assert!(!r.passed());
}

/// A run that shows no hero past a leg's cap ends the leg stopped rather
/// than stepping on for ever (the av-drive-core review).
#[test]
fn no_hero_past_the_cap_is_stopped_not_a_hang() {
    let mut a = Arena::new(open(), Vec3::ZERO);
    a.heroless = true;
    let legs = [Leg::reach("far", Place::At(Vec3::new(0.0, 0.0, 25.0)), 120)];
    let r = a.run(&legs, quick(), 400);
    assert!(
        matches!(outcome(&r, "far"), Outcome::Stopped { ref what } if what.contains("no hero")),
        "{r}"
    );
}
