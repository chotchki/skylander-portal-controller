//! Legs, their goals and the conditions they test.

use guac_motion::seam::Vec3;

/// A place: a point, or where a thing stands now.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    At(Vec3),
    Thing(String),
}

impl Place {
    pub fn thing(name: &str) -> Place {
        Place::Thing(name.to_owned())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

/// A condition on the run now. [`Cond::Seen`], [`Cond::Hurt`] and
/// [`Cond::Rests`] read the driver's record (a cutscene seen during the
/// list, his health under the leg's start's, where a thing last moved).
#[derive(Debug, Clone, PartialEq)]
pub enum Cond {
    /// The thing's behaviour is this (lower case).
    Is(String, String),
    /// Its behaviour starts with this (lower case).
    Starts(String, String),
    Removed(String),
    Asleep(String),
    Awake(String),
    Local(String, String, i32),
    /// He stands within `r` of the place across the ground (and 3 m up or
    /// down).
    HeroNear(Place, f32),
    /// His pivot's coordinate on the axis is under (`less`) or over the
    /// value.
    HeroBeyond(Axis, f32, bool),
    /// A thing's coordinate on the axis is under (`less`) or over the value.
    Beyond(String, Axis, f32, bool),
    /// A thing stands farther than `r` from where the leg found it.
    Moved(String, f32),
    /// His health is under what it was at the leg's start.
    Hurt,
    /// The router finds no way from him to the place.
    NoWay(Place),
    /// A cutscene of this name was up during the list so far.
    Seen(String),
    /// The thing has stood within 5 cm of one place this many steps (a
    /// block that's stopped), as far as the conditions tested have watched
    /// it.
    Rests(String, u32),
    /// The set holds no member that's still in (every one gone).
    GroupGone(String),
    Not(Box<Cond>),
    All(Vec<Cond>),
    Any(Vec<Cond>),
}

pub fn is(name: &str, state: &str) -> Cond {
    Cond::Is(name.to_owned(), state.to_ascii_lowercase())
}

impl Cond {
    pub fn is(name: &str, state: &str) -> Cond {
        is(name, state)
    }
    pub fn starts(name: &str, state: &str) -> Cond {
        Cond::Starts(name.to_owned(), state.to_ascii_lowercase())
    }
    pub fn removed(name: &str) -> Cond {
        Cond::Removed(name.to_owned())
    }
    pub fn asleep(name: &str) -> Cond {
        Cond::Asleep(name.to_owned())
    }
    pub fn awake(name: &str) -> Cond {
        Cond::Awake(name.to_owned())
    }
    pub fn seen(name: &str) -> Cond {
        Cond::Seen(name.to_owned())
    }
    pub fn no_way(to: Place) -> Cond {
        Cond::NoWay(to)
    }
    pub fn negate(c: Cond) -> Cond {
        Cond::Not(Box::new(c))
    }
    pub fn group_gone(set: &str) -> Cond {
        Cond::GroupGone(set.to_owned())
    }

    /// Whether the condition reads the router (dear: tested every 60 steps
    /// inside a leg, and at its end).
    pub fn routes(&self) -> bool {
        match self {
            Cond::NoWay(_) => true,
            Cond::Not(c) => c.routes(),
            Cond::All(v) | Cond::Any(v) => v.iter().any(Cond::routes),
            _ => false,
        }
    }
}

/// What a leg is for.
#[derive(Debug, Clone, PartialEq)]
pub enum Goal {
    /// Walk to the place, within `within` across the ground (the policy's
    /// when none).
    Reach { to: Place, within: Option<f32> },
    /// Stand with the stick let go (fighting what engages) until it holds.
    Until(Cond),
    /// Fight a group's members wherever they are within the chase until
    /// `until` (the members all gone when none): the members of `set` as
    /// the scripts read it and `members` beside them, less `except`. With
    /// none awake near he goes to `home` if given.
    EndGroup {
        set: Option<String>,
        members: Vec<String>,
        except: Vec<String>,
        until: Option<Cond>,
        home: Option<Place>,
    },
    /// Walk to within `within` of the thing, turn to it and press `button`
    /// (tapped every 20 steps, or mashed four on four off) until `until`.
    Press {
        at: Place,
        within: f32,
        button: usize,
        mash: bool,
        until: Cond,
    },
    /// Push the block along the heading (degrees, the world's: 0 is +z, 90
    /// is +x) from its face across from it, walked to round the block,
    /// until `until`; walked to again whenever he's off its line.
    Push {
        block: String,
        heading: f32,
        until: Cond,
    },
    /// The stick held full at the place, no route, until it holds: a test
    /// of what stands between (a fence that holds and hurts).
    Lean { toward: Place, until: Cond },
    /// The run's own piece, by name ([`crate::Step::Custom`]).
    Custom(&'static str),
}

/// One leg of a list.
#[derive(Debug, Clone, PartialEq)]
pub struct Leg {
    pub name: &'static str,
    pub goal: Goal,
    pub cap: u32,
    pub must: Vec<Cond>,
    pub holds: Vec<Cond>,
    /// The most the walked length may be of the first plan's before the
    /// leg fails as detoured; none, no limit (the ratio is reported).
    pub detour: Option<f32>,
    /// Whether foes that engage are fought on this leg (on, by default).
    pub fights: bool,
}

impl Leg {
    pub fn new(name: &'static str, goal: Goal, cap: u32) -> Leg {
        Leg {
            name,
            goal,
            cap,
            must: Vec::new(),
            holds: Vec::new(),
            detour: None,
            fights: true,
        }
    }
    pub fn must(mut self, c: Cond) -> Leg {
        self.must.push(c);
        self
    }
    pub fn holds(mut self, c: Cond) -> Leg {
        self.holds.push(c);
        self
    }
    pub fn detour(mut self, most: f32) -> Leg {
        self.detour = Some(most);
        self
    }
    pub fn no_fights(mut self) -> Leg {
        self.fights = false;
        self
    }

    /// [`Goal::Reach`].
    pub fn reach(name: &'static str, to: Place, cap: u32) -> Leg {
        Leg::new(name, Goal::Reach { to, within: None }, cap)
    }
    /// [`Goal::Until`].
    pub fn until(name: &'static str, c: Cond, cap: u32) -> Leg {
        Leg::new(name, Goal::Until(c), cap)
    }
    /// [`Goal::EndGroup`] over a set.
    pub fn end_set(name: &'static str, set: &str, cap: u32) -> Leg {
        Leg::new(
            name,
            Goal::EndGroup {
                set: Some(set.to_owned()),
                members: Vec::new(),
                except: Vec::new(),
                until: None,
                home: None,
            },
            cap,
        )
    }
    /// [`Goal::EndGroup`] over named members.
    pub fn end_members(name: &'static str, members: &[&str], cap: u32) -> Leg {
        Leg::new(
            name,
            Goal::EndGroup {
                set: None,
                members: members.iter().map(|m| (*m).to_owned()).collect(),
                except: Vec::new(),
                until: None,
                home: None,
            },
            cap,
        )
    }
    /// [`Goal::Custom`].
    pub fn custom(name: &'static str, piece: &'static str, cap: u32) -> Leg {
        Leg::new(name, Goal::Custom(piece), cap)
    }
}
