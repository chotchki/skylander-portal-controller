//! The interpreter: placements, the tick, blocks, macros, paths, cells, sets
//! and structures, as the crate docs set them out. Every failure is a value;
//! nothing here panics on a program, however it's shaped.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use guac_formats::script::{Class, StackClass};

use crate::host::{
    Access, Answer, Builtin, Host, HostFault, Kind, MemberId, MemberSpec, Members, OpCall, Place,
};
use crate::ids::{IdMap, IdSet};
use crate::program::{
    Container, Contents, Decl, DefId, DefKind, Elem, Global, GlobalId, Ins, LiteralClass, Obj,
    OpId, Operand, OperandId, Param, Program, ScriptId, Sym, Tag,
};
use crate::reach::{How, OffList};
use crate::slide::{between, eased};
use crate::value::{ArithFault, Value, arith_in, compare, convert, random_colour, random_literal};
use crate::whitelist::{Listed, Whitelist};

/// A placement as the host knows it (an entity's bits).
pub type Handle = u64;
/// A placement's place in the VM, in the order added.
pub type PlacementId = u32;

/// Over twice the largest single tick the disc tests run (`Init_Setup.ai`'s
/// first: 142,149 op executions since the review's parameter-frame fix,
/// aj-vm's tool 57,418), so only a script that loops inside a tick reaches
/// it.
pub const DEFAULT_BUDGET: u32 = 300_000;

/// How deep expressions may nest and structures contain structures: the
/// disc's go a few deep; the bound keeps a graph that loops back on itself
/// from recursing forever.
const MAX_DEPTH: u32 = 32;

/// The counter past every list: a behaviour's end, a shutdown's.
const END: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Tests: a stop halts the run and comes back as a [`Halt`].
    Strict,
    /// The game: a stop ends that placement's script for good, logged, and
    /// the rest run on.
    Play,
}

/// How the VM computes with fractions (crate docs, Values and arithmetic).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Precision {
    /// The original's: single precision, every result rounded.
    #[default]
    Single,
    /// A perturbation for the tests that must fail without the original's
    /// rounding (design decision 18's exact layer): fractions are carried
    /// in double precision from the first operation that makes one, in
    /// variables too, and rounded only where a member takes them.
    Double,
}

/// A logic tick's seconds at the game's 60 ticks a second, as the
/// original's single-precision step holds it.
pub const TICK_SECONDS: f32 = 1.0 / 60.0;

/// The original's pool of sliders (aj-vm): a slide begun with every one
/// running lands at once and skips its block (crate docs, Slides).
pub const SLIDERS: usize = 400;

#[derive(Debug, Clone)]
pub struct Config {
    pub mode: Mode,
    /// Ops one placement may execute in one tick.
    pub budget: u32,
    pub members: Members,
    pub whitelist: Whitelist,
    pub precision: Precision,
    /// What each tick adds to a placement's `system.script timer`.
    pub tick_seconds: f32,
    /// Macros whose calls the embedder may answer in place of their bodies,
    /// by display name ([`crate::Host::answer`]; crate docs, Left to the
    /// host): none by default.
    pub answered: Vec<String>,
    /// Whose sleepers let go of the locals their scripts declare once their
    /// shutdown has run (crate docs, The tick; openspec AS.233): every
    /// script's, as the original's, by default.
    pub anew_on_wake: AnewOnWake,
    /// Whether [`Vm::off_list`] also keeps the engine members read and
    /// written on an inert placement ([`How::Read`], [`How::Wrote`]): a
    /// census's switch, off by default (openspec AV.1).
    pub reach_members: bool,
}

/// How many watched calls [`Vm::watched_calls`] keeps.
pub const CALLS_KEPT: usize = 128;

/// A watched macro's frame as one call's use block closed
/// ([`Vm::watch_call`]).
#[derive(Debug, Clone, PartialEq)]
pub struct CallRecord {
    /// The definition, as displayed.
    pub def: String,
    /// The placement whose script made the call (its host handle).
    pub placement: Handle,
    /// [`Vm::steps`] when it closed.
    pub step: u64,
    /// Each frame variable by name, sorted.
    pub vars: Vec<(String, Recorded)>,
}

impl CallRecord {
    /// The variable named `name`, any case.
    pub fn var(&self, name: &str) -> Option<&Recorded> {
        self.vars
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, r)| r)
    }
}

/// A variable as a watched call left it.
#[derive(Debug, Clone, PartialEq)]
pub enum Recorded {
    Value(Value),
    /// A structure's fields by name, each as read.
    Fields(Vec<(String, Value)>),
    /// A set's members.
    Members(Vec<Value>),
}

/// Which sleepers wake with the locals their scripts declare made anew
/// (crate docs, The tick; openspec AS.233).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnewOnWake {
    /// Every script's, as the original's.
    Every,
    /// Only the scripts named, by the end of their name; every other
    /// sleeper keeps its locals: an embedder's stand-in while something of
    /// its own leans on kept ones.
    Listed(Vec<String>),
}

impl AnewOnWake {
    /// Whether a sleeper running `script` lets go of its declared locals.
    fn covers(&self, script: &str) -> bool {
        match self {
            AnewOnWake::Every => true,
            AnewOnWake::Listed(names) => names.iter().any(|n| script.ends_with(n.as_str())),
        }
    }
}

impl Config {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            budget: DEFAULT_BUDGET,
            members: Members::new(),
            whitelist: Whitelist::All,
            precision: Precision::Single,
            tick_seconds: TICK_SECONDS,
            answered: Vec::new(),
            anew_on_wake: AnewOnWake::Every,
            reach_members: false,
        }
    }
}

/// A [`Halt`]'s cause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// A member no table entry models, by name or hashes.
    UnmodelledMember(String),
    /// [`crate::Host::op`] answered unmodelled.
    UnmodelledOp(Class),
    /// What the VM met that it doesn't model, in words.
    Unsupported(String),
    /// More ops in one tick than the budget.
    Budget(u32),
}

/// A stopped script: whose, where and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Halt {
    /// `None` for a [`Vm::call`] outside any placement.
    pub placement: Option<Handle>,
    pub placement_name: String,
    pub script: String,
    pub position: u32,
    pub op: Option<Class>,
    pub reason: Reason,
}

impl std::fmt::Display for Halt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let why = match &self.reason {
            Reason::UnmodelledMember(m) => format!("unmodelled member {m}"),
            Reason::UnmodelledOp(c) => format!("unmodelled op {}", c.type_name()),
            Reason::Unsupported(s) => format!("unsupported: {s}"),
            Reason::Budget(n) => format!("over the budget of {n} ops in one tick"),
        };
        write!(
            f,
            "{} ({}) stopped at {} #{}{}: {why}",
            self.placement_name,
            self.placement
                .map_or("no placement".to_owned(), |h| format!("{h:#x}")),
            self.script,
            self.position,
            self.op
                .map_or(String::new(), |c| format!(" {}", c.type_name())),
        )
    }
}

impl std::error::Error for Halt {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub placement: Option<Handle>,
    pub text: String,
}

/// One [`Vm::step`]: placements ticked, ops run, play-mode stops.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StepReport {
    pub ticked: u32,
    pub ops: u64,
    /// Play mode: the scripts this step stopped.
    pub stopped: Vec<Halt>,
}

/// A failure inside a tick, before it becomes a [`Reason`].
#[derive(Debug, Clone)]
enum Fault {
    /// A path through nothing: writes drop, branch ops skip.
    Nothing,
    Member(MemberId),
    Op(Class),
    Unsupported(String),
    Budget,
}

fn unsupported<T>(what: impl Into<String>) -> Result<T, Fault> {
    Err(Fault::Unsupported(what.into()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CellKind {
    Value,
    Reference,
    Set,
    SetReference,
    Structure,
}

#[derive(Debug, Clone)]
struct Cell {
    kind: CellKind,
    value: Value,
    /// The file variable it was made from.
    origin: Option<Obj>,
}

#[derive(Debug, Clone, Default)]
struct SetObj {
    elems: Vec<Value>,
    elem: Option<Contents>,
    /// Where `next` reads from.
    next: usize,
}

/// A lone object a set reference was given, as [`Vm::set_of_one`] keys
/// its set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Lone {
    Object(Obj),
    Entity(u64),
    /// A run-time number variable ([`Vm::set_of_number`]).
    Cell(u32),
}

#[derive(Debug, Clone)]
struct StructObj {
    fields: Vec<(Sym, u32)>,
    /// Its definition, resolved: what a `set reference` checks it against.
    def: Option<DefId>,
}

#[derive(Debug, Clone)]
struct Placement {
    handle: Handle,
    name: String,
    script: ScriptId,
    /// Its object in its file, for a placement a file holds: whose tags
    /// `find variable` reaches.
    obj: Option<Obj>,
    started: bool,
    /// Its first tick, STARTUP's, ran through without stopping.
    set_up: bool,
    behaviour: Option<u32>,
    shutdown: bool,
    locals: IdMap<Sym, u32>,
    /// Its variables of a name `locals` holds under another declaration's
    /// kind: what a `find variable` made on it alongside its script's own
    /// (crate docs, Variables, structures and sets; openspec AU.53: the
    /// arena's wave master flags its commander clone's `commander` value,
    /// beside the clone's own `commander` reference).
    others: Vec<(Sym, CellKind, u32)>,
    stopped: Option<Halt>,
    inert: bool,
    /// Taken off by a `remove`: never ticked again.
    removed: bool,
    /// Whether its variable list exists for `find variable`: from the end of
    /// its STARTUP's tick on, or once another script made a variable on it.
    listed: bool,
    /// Its list let go by a sleep ([`Vm::let_go_of_locals`]): what its
    /// script doesn't declare stays findable on it, list or none.
    slept_list: bool,
    /// Listed for its first tick alone ([`Listed::FirstTick`]).
    first_tick: bool,
    /// Its first tick done: never ticked again, not taken off.
    held: bool,
    /// The step's native runs in its place once, ahead of its first tick
    /// ([`Vm::native_first`]).
    native_first: bool,
    /// Inactive (the embedder's activity rule): not ticked until it wakes;
    /// once its shutdown has run, the locals its script declares gone
    /// (openspec AS.233).
    asleep: bool,
    /// An activator ([`Vm::set_activator`]): its group ticks ahead of every
    /// other placement (crate docs, The tick).
    activator: bool,
    /// Seconds of ticks so far: `system.script timer`.
    active: f32,
    /// `placement.script suspended`: the walk passes it (crate docs, The
    /// tick).
    suspended: bool,
    /// Put to sleep started, on the shutdown queue (openspec AR.22): its
    /// last tick still to come at its place in the walk, then its started
    /// flag cleared and its SHUTDOWN run.
    last_tick: bool,
    /// Its declared locals went with its sleep, so it starts again at its
    /// wake (openspec AS.269): [`Host::made_anew`] tells the embedder.
    anew: bool,
    /// Its reset of itself pending (openspec AS.67): round from its
    /// STARTUP once its tick, and its SHUTDOWN with it, is done.
    restart: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum BlockKind {
    Plain,
    /// A `spawn` or `tell` whose block runs with another receiver: the one to
    /// put back.
    Receiver(Value),
    /// [`Vm::call`]'s caller: the body's return ends the run.
    Root,
}

#[derive(Debug, Clone, Copy)]
struct Block {
    ctx: ScriptId,
    start: u32,
    len: u32,
    op: OpId,
    kind: BlockKind,
}

#[derive(Debug, Clone, Copy)]
struct Call {
    def: DefId,
    /// The context the call was made in, restored on return.
    caller: Option<DefId>,
    /// The body has returned: the use block's after-return code runs.
    returned: bool,
}

#[derive(Debug, Clone, Default)]
struct OpState {
    index: i32,
    count: i32,
    items: Vec<Value>,
    set: Option<u32>,
    cached: Option<Value>,
}

/// The registers of the tick in progress.
#[derive(Debug, Clone)]
struct Run {
    placement: Option<PlacementId>,
    ctx: ScriptId,
    pc: u32,
    blocks: Vec<Block>,
    calls: Vec<Call>,
    /// The running macro's frame, or `None` for the placement's locals.
    frame: Option<DefId>,
    receiver: Value,
    its: Value,
    other_point: Option<Value>,
    ops: u32,
    /// The position of the op executing, for a [`Halt`].
    at: u32,
    at_op: Option<OpId>,
    /// [`Vm::run_span`]'s end: the run stops once the counter reaches it
    /// in the stretch's own list with no call open.
    stop: Option<u32>,
}

/// A path's end: where a read comes from and a write goes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Spot {
    Cell(u32),
    Const(Value),
    /// A set's `count`: reads its length, a write resizes it.
    Count(u32),
    CastToInteger,
    Undefined,
    Member {
        receiver: Option<Value>,
        member: MemberId,
        /// A value cell's slot.
        cell: Option<u32>,
        /// The path's `_otherPoint`, read as the path was walked: what a
        /// distance or a heading on it is measured from.
        other: Option<Value>,
        /// The reference cell the receiver was read through, for a
        /// reference's own members ([`Access::via`]).
        via: Option<u32>,
    },
    /// A part of a packed screen position or colour, read from and written
    /// back through the place that holds it (crate docs, Members).
    Packed {
        base: Base,
        part: Packed,
    },
    /// A slider's sequence member (crate docs, Slides).
    Slider {
        id: u32,
        part: SliderPart,
    },
    /// A placement's `placement.script suspended` (crate docs, The tick).
    Suspended(PlacementId),
}

/// What of a slider a `sequence` member reads and writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SliderPart {
    /// `time remaining`, seconds: what's left of this pass; written, how
    /// much is.
    Left,
    /// `percent remaining`: the same over its time.
    Percent,
    /// `playback rate`, percent: a frame moves it a tick's seconds times
    /// this over 100.
    Rate,
    /// `playback mode`: 0 one way, 1 ping pong.
    Mode,
    /// `looping`: 0 or 1.
    Looping,
    /// `raw duration`, seconds: its time (read only).
    Duration,
    /// `slider.ignores time scales`: kept, and no time scale is modelled to
    /// ignore (a slider runs on the tick's seconds either way).
    IgnoresTimeScales,
    /// `sequence.allow restart`: kept (openspec AH.28: the camera system
    /// sets it on a layer's slider as a cutscene begins); a slide started
    /// again is a new slider either way.
    AllowRestart,
}

impl SliderPart {
    fn of(m: MemberId) -> Option<Self> {
        [
            ("time remaining", SliderPart::Left),
            ("percent remaining", SliderPart::Percent),
            ("playback rate", SliderPart::Rate),
            ("playback mode", SliderPart::Mode),
            ("looping", SliderPart::Looping),
            ("raw duration", SliderPart::Duration),
            ("allow restart", SliderPart::AllowRestart),
        ]
        .into_iter()
        .find(|(n, _)| MemberId::named("sequence", n) == m)
        .map(|(_, p)| p)
        .or_else(|| {
            (MemberId::named("slider", "ignores time scales") == m)
                .then_some(SliderPart::IgnoresTimeScales)
        })
    }
}

/// Where a packed value lives: a cell, a member or a constant.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Base {
    Cell(u32),
    Const(Value),
    Member {
        receiver: Option<Value>,
        member: MemberId,
        cell: Option<u32>,
        other: Option<Value>,
        via: Option<u32>,
    },
}

impl Base {
    fn spot(self) -> Spot {
        match self {
            Base::Cell(c) => Spot::Cell(c),
            Base::Const(v) => Spot::Const(v),
            Base::Member {
                receiver,
                member,
                cell,
                other,
                via,
            } => Spot::Member {
                receiver,
                member,
                cell,
                other,
                via,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Recv {
    Head,
    Value(u8, u64),
    ValueCell(u32),
}

fn recv(v: Value) -> Recv {
    let (tag, bits) = match v {
        Value::Null => (0, 0),
        Value::Int(i) => (1, i as u32 as u64),
        Value::Float(f) => (2, f.to_bits() as u64),
        Value::Double(d) => (11, d.to_bits()),
        Value::Color(c) => (3, c as u64),
        Value::Screen(s) => (4, s as u64),
        Value::Object(o) => (5, (o.unit as u64) << 32 | o.index as u64),
        Value::Named(a, b) => (6, (a as u64) << 32 | b as u64),
        Value::Entity(e) => (7, e),
        Value::Set(s) => (8, s as u64),
        Value::Struct(s) => (9, s as u64),
        Value::Cell(c) => (10, c as u64),
        Value::Bound(b) => (12, b as u64),
        Value::Slider(s) => (13, s as u64),
    };
    Recv::Value(tag, bits)
}

/// `placement.script suspended`'s id, the VM's own member (crate docs, The
/// tick).
fn suspended_member() -> MemberId {
    MemberId::named("placement", "script suspended")
}

/// The place a slide eases as a write ending it compares it: a member's
/// `_otherPoint` aside, which a read of the same place may differ in.
fn slide_key(spot: Spot) -> Spot {
    match spot {
        Spot::Member {
            receiver,
            member,
            cell,
            via,
            ..
        } => Spot::Member {
            receiver,
            member,
            cell,
            other: None,
            via,
        },
        other => other,
    }
}

/// A fingerprint of the place a slide eases ([`slide_key`]): equal for any
/// two places a write ends a slide on, since it reads only parts two equal
/// keys share (a number's bits left out, whose 0 and -0 compare equal); two
/// places it can't tell apart the exact comparison sorts out.
fn slid_place(spot: Spot) -> u64 {
    use std::hash::Hasher;
    let mut h = crate::ids::IdHasher::default();
    let value = |h: &mut crate::ids::IdHasher, v: Value| match v {
        Value::Float(_) | Value::Double(_) => h.write_u8(0xF0),
        v => match recv(v) {
            Recv::Value(tag, bits) => {
                h.write_u8(tag);
                h.write_u64(bits);
            }
            Recv::Head | Recv::ValueCell(_) => {}
        },
    };
    let member = |h: &mut crate::ids::IdHasher, member: MemberId, cell: Option<u32>| {
        h.write_u32(member.namespace);
        h.write_u32(member.name);
        h.write_u32(cell.unwrap_or(u32::MAX));
    };
    match spot {
        Spot::Cell(c) => {
            h.write_u8(1);
            h.write_u32(c);
        }
        Spot::Const(v) => {
            h.write_u8(2);
            value(&mut h, v);
        }
        Spot::Count(c) => {
            h.write_u8(3);
            h.write_u32(c);
        }
        Spot::CastToInteger => h.write_u8(4),
        Spot::Undefined => h.write_u8(5),
        Spot::Member {
            receiver,
            member: m,
            cell,
            via,
            ..
        } => {
            h.write_u8(6);
            member(&mut h, m, cell);
            h.write_u32(via.unwrap_or(u32::MAX));
            if let Some(r) = receiver {
                value(&mut h, r);
            }
        }
        Spot::Packed { base, .. } => {
            h.write_u8(7);
            match base {
                Base::Cell(c) => h.write_u32(c),
                Base::Const(v) => value(&mut h, v),
                Base::Member {
                    member: m, cell, ..
                } => member(&mut h, m, cell),
            }
        }
        Spot::Slider { id, .. } => {
            h.write_u8(8);
            h.write_u32(id);
        }
        Spot::Suspended(id) => {
            h.write_u8(9);
            h.write_u32(id);
        }
    }
    h.finish()
}

/// Whether an operand reads `its`: a path naming it, or an expression with
/// one on either side (a right side `its.$x` wrapped in an expression is
/// read anew for each member `find subset` tests).
fn reads_its(program: &Program, o: OperandId) -> bool {
    match program.operands.get(o as usize) {
        Some(Operand::Path { names_its, .. }) => *names_its,
        Some(Operand::Expr { a, b, .. }) => {
            a.is_some_and(|a| reads_its(program, a)) || b.is_some_and(|b| reads_its(program, b))
        }
        None => false,
    }
}

/// The kind of cell a declaration's container makes.
fn cell_kind(c: Container) -> Option<CellKind> {
    match c {
        Container::Value => Some(CellKind::Value),
        Container::Reference => Some(CellKind::Reference),
        Container::Set => Some(CellKind::Set),
        Container::SetReference => Some(CellKind::SetReference),
        Container::Structure => Some(CellKind::Structure),
        Container::Unknown(_) => None,
    }
}

/// A tag's value: its literal, through any expression holding it alone.
fn tag_value(program: &Program, o: OperandId) -> Option<Value> {
    match program.operands.get(o as usize)? {
        Operand::Path {
            elems,
            literal: Some(l),
            ..
        } if elems.is_empty() && !l.random => Some(l.value()),
        Operand::Expr {
            a: Some(a),
            op: None,
            b: None,
        } => tag_value(program, *a),
        _ => None,
    }
}

/// The object a tag's value names, a path of that object alone.
fn tag_object(program: &Program, o: OperandId) -> Option<Obj> {
    match program.operands.get(o as usize)? {
        Operand::Path { elems, .. } => match elems.as_slice() {
            [Elem::Object(obj)] => Some(*obj),
            [Elem::Op(op)] => Some(program.op_info.get(*op as usize)?.obj),
            _ => None,
        },
        Operand::Expr {
            a: Some(a),
            op: None,
            b: None,
        } => tag_object(program, *a),
        _ => None,
    }
}

/// The file variable a tag's value names, a path of that variable alone
/// (openspec AG.60: a Titan boulder's `Pebble_Set`, a set reference tag
/// naming the level's set of pebble templates).
fn tag_global(program: &Program, o: OperandId) -> Option<GlobalId> {
    match program.operands.get(o as usize)? {
        Operand::Path { elems, .. } => match elems.as_slice() {
            [Elem::Global(g)] => Some(*g),
            _ => None,
        },
        Operand::Expr {
            a: Some(a),
            op: None,
            b: None,
        } => tag_global(program, *a),
        _ => None,
    }
}

/// Whether an operand's path starts at `undefined`: a value check's left
/// side through it reads nothing (openspec AS.96).
fn starts_at_undefined(program: &Program, o: OperandId) -> bool {
    let Some(Operand::Path { elems, .. }) = program.operands.get(o as usize) else {
        return false;
    };
    let first = match elems.first() {
        Some(Elem::Member(m)) => Builtin::of(*m),
        _ => None,
    };
    matches!(first, Some(Builtin::Undefined))
}

/// Whether a tag's value is the VM's `null` or `undefined` alone: a tag
/// naming nothing (openspec AH.28: the spike gate's `close_set`).
fn tag_names_nothing(program: &Program, o: OperandId) -> bool {
    match program.operands.get(o as usize) {
        Some(Operand::Path { elems, .. }) => matches!(
            elems.as_slice(),
            [Elem::Member(m)] if matches!(Builtin::of(*m), Some(Builtin::Null | Builtin::Undefined))
        ),
        Some(Operand::Expr {
            a: Some(a),
            op: None,
            b: None,
        }) => tag_names_nothing(program, *a),
        _ => false,
    }
}

/// Whether a tag's value is literals alone: a literal (a roll included) or
/// an expression of them, no path step anywhere (openspec AS.33).
fn of_literals(program: &Program, o: OperandId, depth: u32) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    match program.operands.get(o as usize) {
        Some(Operand::Path {
            elems,
            literal: Some(_),
            ..
        }) => elems.is_empty(),
        Some(Operand::Expr { a: Some(a), op, b }) => {
            of_literals(program, *a, depth + 1)
                && match (op, b) {
                    (None, None) => true,
                    (Some(_), Some(b)) => of_literals(program, *b, depth + 1),
                    _ => false,
                }
        }
        _ => false,
    }
}

/// What an embedder runs in a held placement's place during a step's walk
/// ([`Vm::step_with`]): the VM, the placement and the host.
pub type Native<'a> = dyn FnMut(&mut Vm, PlacementId, &mut dyn Host) -> Result<(), Halt> + 'a;

/// The interpreter over one [`Program`].
pub struct Vm {
    program: Arc<Program>,
    config: Config,
    placements: Vec<Placement>,
    /// The tick order (crate docs, The tick): the activators' group, then
    /// every other placement's, each in the order added, a placement woken
    /// from sleep moved to its group's end.
    activators: Vec<PlacementId>,
    order: Vec<PlacementId>,
    /// The asleep placements in the order they went to sleep (crate docs,
    /// The tick): the original's asleep list, each joining its end. Those
    /// waking in one activity pass ([`Vm::set_activity`]) wake in this order.
    sleeping: Vec<PlacementId>,
    /// Placements sent round their states ([`Vm::requeue`]), in that order:
    /// off their group's list until the walk has passed every group, then
    /// back on its end and ticked there.
    rejoin: Vec<PlacementId>,
    /// Placements taken off with their SHUTDOWN still to run, or put to
    /// sleep started (crate docs, The tick), in the order they joined: run
    /// once the step's walk is done, or by the embedder after its own
    /// removals ([`Vm::shut_down`]).
    shutting: Vec<PlacementId>,
    /// Woken placements whose locals were let go, not yet told to the host.
    made_anew: Vec<Handle>,
    /// The walk's place during a step: the group (true the activators') and
    /// the index of the next placement in it, stepped back when a placement
    /// at or before it leaves the list, so the walk skips nothing.
    cursor: Option<(bool, usize)>,
    /// Whether a step's walk is under way ([`Vm::step_with`]): what a turn
    /// spawns is adopted at its end ([`Host::adopt`]), or sooner by a
    /// `find variable` on it.
    walking: bool,
    /// Whether an embedder's call outside the walk adopts as the walk does
    /// on a `find variable` ([`Vm::set_adopt_in_calls`]).
    adopt_in_calls: bool,
    cells: Vec<Cell>,
    sets: Vec<SetObj>,
    /// The sets of one lone objects written into set references read as,
    /// by object ([`Vm::set_of_one`]).
    lone: HashMap<Lone, u32>,
    structs: Vec<StructObj>,
    globals: Vec<Option<u32>>,
    frames: IdMap<DefId, IdMap<Sym, u32>>,
    busy: IdSet<DefId>,
    /// [`Config::answered`]'s definitions, as the program resolves them.
    answered: IdSet<DefId>,
    /// Definitions whose frames are read as their use blocks close
    /// ([`Vm::watch_call`]), and those reads, newest last.
    watched: IdSet<DefId>,
    watched_calls: std::collections::VecDeque<CallRecord>,
    /// Steps begun ([`Vm::step_with`]).
    steps: u64,
    op_state: IdMap<OpId, OpState>,
    value_cells: IdMap<(Recv, MemberId), u32>,
    value_cell_values: Vec<Value>,
    /// Each engine member's reads and writes since the VM was made.
    uses: HashMap<MemberId, (u64, u64)>,
    /// A set member's set, per receiver: refilled from the host each read.
    engine_sets: IdMap<(Recv, MemberId), u32>,
    /// The places [`Value::Bound`] names.
    bound: Vec<Spot>,
    /// What a file object naming a placement reads as: its handle.
    objects: IdMap<Obj, Handle>,
    /// The file object each named handle stands for: what a placement with
    /// no script finds its tags by.
    named: IdMap<Handle, Obj>,
    /// The VM's placement running under each handle.
    handles: IdMap<Handle, PlacementId>,
    /// `find variable`'s variables, by owner, name and declaration.
    found: IdMap<(Recv, Sym, Decl), u32>,
    cast: Value,
    reached: HashSet<MemberId>,
    calls: HashMap<DefId, u64>,
    call_sites: HashMap<(ScriptId, u32), u64>,
    log: Vec<LogLine>,
    executed: u64,
    run: Run,
    /// [`Vm::call_with`]'s returns: read from the callee's frame as its
    /// body returns, before the frame resets.
    capture: Option<Capture>,
    /// [`Vm::trace`]: each op executed, up to a cap.
    trace: Option<(usize, Vec<(ScriptId, u32)>)>,
    /// The placements a pause lets rest ([`Vm::rest`]): the walk passes
    /// them, nothing wakes them and their slides hold.
    resting: HashSet<PlacementId>,
    /// Every slider made, in the order begun ([`Value::Slider`] names one);
    /// those running are stepped once a frame ([`Vm::slide`]).
    sliders: Vec<Slider>,
    running: usize,
    /// The sliders that may still run, by index, in the order begun: what
    /// a frame's slides and a script's write scan, rather than every
    /// slider a session has made (about 25 a second in the fight). One
    /// that ended leaves at the next scan.
    live: Vec<u32>,
    /// The running sliders by the place each eases, keyed by the place's
    /// fingerprint ([`slid_place`]): a script's write looks here before it
    /// ends any, so a write to a place nothing slides costs a lookup, not a
    /// scan of every running slider (openspec AS.35).
    slid_places: IdMap<u64, Vec<u32>>,
    /// Sliders a write compared its place with, for the index's test.
    #[cfg(test)]
    slides_compared: u64,
    /// Frames [`Vm::slide`] has begun: a slider begun in a frame first moves
    /// in the next.
    frame: u64,
    /// [`Vm::slide`] has run this frame ([`Vm::step`] clears it).
    slid: bool,
    /// A slider's own write, which doesn't end it.
    sliding: bool,
    /// The stretches run apart ([`Vm::run_span_apart`]) that stopped in
    /// play mode, by placement and first position: they don't run again.
    spans_stopped: HashMap<(PlacementId, u32), Halt>,
    /// The handles of the placements added inert (openspec AV.1).
    inert_handles: HashSet<Handle>,
    /// Who spawned each clone not added yet, by the clone's handle: whose
    /// reach a clone added inert is ([`How::Cloned`]).
    spawned_by: HashMap<Handle, Handle>,
    /// What listed scripts reached off the whitelist ([`Vm::off_list`]).
    off_list: OffList,
    /// The sets an engine query made (an engine set member's read, a
    /// field-of-view check's targets, a `find subset`'s matches): what a
    /// script walks of them is no group it holds ([`How::Held`]).
    query_sets: HashSet<u32>,
    /// Each pair's row by the running placement, the handle reached and
    /// how: a reach made again (a group walked every tick) is counted
    /// without its names looked up.
    off_list_rows: HashMap<(Option<PlacementId>, Handle, How), usize>,
}

/// A `slide value` under way: where it writes, from what to what, over how
/// long and eased how, and whose script began it.
#[derive(Debug, Clone)]
struct Slider {
    spot: Spot,
    placement: Option<PlacementId>,
    ctx: ScriptId,
    receiver: Value,
    from: Value,
    to: Value,
    time: f32,
    out: f32,
    in_: f32,
    elapsed: f32,
    /// `sequence.playback rate`, percent: a frame moves it a tick's seconds
    /// times this over 100.
    rate: f32,
    /// `sequence.looping` and `.playback mode` (ping pong): one way, a slide
    /// ends at its target, or looping starts again; ping pong, it comes back
    /// from its target and ends where it began, or looping goes out again
    /// (crate docs, Slides). A looping slide never ends on its own.
    looping: bool,
    ping_pong: bool,
    ignores_time_scales: bool,
    allow_restart: bool,
    /// Running from its target back to where it began (a ping pong's
    /// return).
    back: bool,
    begun: u64,
    running: bool,
}

#[derive(Debug, Clone)]
struct Capture {
    def: DefId,
    names: Vec<Option<Sym>>,
    values: Vec<Option<Value>>,
}

impl Vm {
    pub fn new(program: Arc<Program>, config: Config) -> Self {
        let globals = vec![None; program.globals.len()];
        let answered = config
            .answered
            .iter()
            .filter_map(|name| program.macro_named(name))
            .collect();
        Self {
            program,
            config,
            placements: Vec::new(),
            activators: Vec::new(),
            order: Vec::new(),
            sleeping: Vec::new(),
            rejoin: Vec::new(),
            shutting: Vec::new(),
            made_anew: Vec::new(),
            cursor: None,
            walking: false,
            adopt_in_calls: false,
            cells: Vec::new(),
            sets: Vec::new(),
            lone: HashMap::new(),
            structs: Vec::new(),
            globals,
            frames: IdMap::default(),
            busy: IdSet::default(),
            answered,
            watched: IdSet::default(),
            watched_calls: std::collections::VecDeque::new(),
            steps: 0,
            op_state: IdMap::default(),
            value_cells: IdMap::default(),
            value_cell_values: Vec::new(),
            uses: HashMap::new(),
            engine_sets: IdMap::default(),
            bound: Vec::new(),
            objects: IdMap::default(),
            named: IdMap::default(),
            handles: IdMap::default(),
            found: IdMap::default(),
            cast: Value::Int(0),
            reached: HashSet::new(),
            calls: HashMap::new(),
            call_sites: HashMap::new(),
            log: Vec::new(),
            executed: 0,
            capture: None,
            trace: None,
            resting: HashSet::new(),
            sliders: Vec::new(),
            running: 0,
            live: Vec::new(),
            slid_places: IdMap::default(),
            #[cfg(test)]
            slides_compared: 0,
            frame: 0,
            slid: false,
            sliding: false,
            spans_stopped: HashMap::new(),
            inert_handles: HashSet::new(),
            spawned_by: HashMap::new(),
            off_list: OffList::default(),
            query_sets: HashSet::new(),
            off_list_rows: HashMap::new(),
            run: Run {
                placement: None,
                ctx: 0,
                pc: 0,
                blocks: Vec::new(),
                calls: Vec::new(),
                frame: None,
                receiver: Value::Null,
                its: Value::Null,
                other_point: None,
                ops: 0,
                at: 0,
                at_op: None,
                stop: None,
            },
        }
    }

    pub fn program(&self) -> &Program {
        &self.program
    }

    /// The program, shared: what an embedder holds while it adds to the VM.
    pub fn program_arc(&self) -> Arc<Program> {
        Arc::clone(&self.program)
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The seconds each tick and slide steps from now on
    /// ([`Config::tick_seconds`]): a model replay steps the oracle's own
    /// frames this way (design decision 18's model replay), where the TV
    /// ticks 1/60 s throughout.
    pub fn set_tick_seconds(&mut self, seconds: f32) {
        self.config.tick_seconds = seconds;
    }

    /// Adds a placement running `script`, ticked after those added before
    /// it. Off the whitelist it stays inert: never ticked, listed.
    pub fn add(&mut self, handle: Handle, name: &str, script: ScriptId) -> PlacementId {
        let script_name = self
            .program
            .scripts
            .get(script as usize)
            .map_or("", |s| s.name.as_str());
        let listing = self.config.whitelist.listing(name, script_name);
        let inert = listing == Listed::Off;
        let spawner = self.spawned_by.remove(&handle);
        if inert {
            self.log.push(LogLine {
                placement: Some(handle),
                text: format!("{name}: off the whitelist ({script_name}), inert"),
            });
            self.inert_handles.insert(handle);
            // A clone of a template off the list, made by a listed script
            // (openspec AV.1).
            if let Some(by) = spawner {
                let by = self.name_of_handle(by);
                let script_name = script_name.to_owned();
                self.off_list
                    .note(&by, name, &script_name, How::Cloned, self.steps);
            }
        } else {
            self.inert_handles.remove(&handle);
        }
        self.placements.push(Placement {
            handle,
            name: name.to_owned(),
            script,
            obj: None,
            started: false,
            set_up: false,
            behaviour: None,
            shutdown: false,
            locals: IdMap::default(),
            others: Vec::new(),
            stopped: None,
            inert,
            removed: false,
            listed: false,
            slept_list: false,
            first_tick: listing == Listed::FirstTick,
            held: false,
            native_first: false,
            asleep: false,
            activator: false,
            active: 0.0,
            suspended: false,
            last_tick: false,
            anew: false,
            restart: false,
        });
        let id = (self.placements.len() - 1) as PlacementId;
        self.order.push(id);
        // A handle names its live placement: one added again under a handle
        // whose placement was taken off (a character's file joining again
        // after his swap took it off, openspec AH.105) takes it over; a live
        // one keeps it.
        match self.handles.get(&handle) {
            Some(&old) if !self.placements[old as usize].removed => {}
            _ => {
                self.handles.insert(handle, id);
            }
        }
        // Variables `find variable` made on it before it ran become its
        // locals in the order they were made (cells are numbered as made),
        // so of two by one name the later holds it, as a find on a running
        // placement leaves it; never in the map's order, which is its
        // hasher's.
        let key = recv(Value::Entity(handle));
        let mut moved: Vec<((Recv, Sym, Decl), u32)> = self
            .found
            .iter()
            .filter(|((owner, ..), _)| *owner == key)
            .map(|(k, c)| (*k, *c))
            .collect();
        moved.sort_unstable_by_key(|&(_, c)| c);
        for (k, c) in moved {
            self.found.remove(&k);
            self.keep_local(id, k.1, c);
            self.placements[id as usize].listed = true;
        }
        id
    }

    /// [`Vm::add`] for a placement of a loaded file: `obj`, wherever a
    /// script names it, reads as `handle`.
    pub fn add_at(
        &mut self,
        handle: Handle,
        name: &str,
        script: ScriptId,
        obj: Obj,
    ) -> PlacementId {
        self.name_object(obj, handle);
        let id = self.add(handle, name, script);
        self.placements[id as usize].obj = Some(obj);
        id
    }

    /// A file object (a placement the host keeps, scripted or not) that
    /// reads as `handle` wherever a script names it, so a placement is one
    /// value however a script reaches it: by name, as `my`, from a member.
    pub fn name_object(&mut self, obj: Obj, handle: Handle) {
        self.objects.insert(obj, handle);
        self.named.insert(handle, obj);
    }

    /// Whether a `remove` took the placement off.
    pub fn removed(&self, id: PlacementId) -> bool {
        self.placements.get(id as usize).is_some_and(|p| p.removed)
    }

    /// The placements listed for their first tick that have had it.
    /// Whether a placement is held after its first tick (the whitelist
    /// listing its script for that tick alone).
    pub fn is_held(&self, id: PlacementId) -> bool {
        self.placements.get(id as usize).is_some_and(|p| p.held)
    }

    /// Asks a walk's native ([`Vm::step_with`]) in `id`'s place just before
    /// its next tick, once: an embedder's word on the world between the
    /// placements ahead of it and this one's first look at it. Nothing for a
    /// placement never ticked again.
    pub fn native_first(&mut self, id: PlacementId) {
        if let Some(p) = self.placements.get_mut(id as usize) {
            p.native_first = true;
        }
    }

    /// Whether a script has suspended the placement (`placement.script
    /// suspended`): the step's walk passes it (crate docs, The tick).
    pub fn is_suspended(&self, id: PlacementId) -> bool {
        self.placements
            .get(id as usize)
            .is_some_and(|p| p.suspended)
    }

    /// Suspends the placement running under `handle`, or lets it go on, as
    /// a script's write of `placement.script suspended` does: the step's
    /// walk passes it and it keeps its state, started or not (crate docs,
    /// The tick). An embedder's or a test's way to hold a placement still
    /// where a sleep would run its SHUTDOWN (openspec AR.22). False when no
    /// placement runs under it.
    pub fn set_suspended(&mut self, handle: Handle, suspended: bool) -> bool {
        let Some(&id) = self.handles.get(&handle) else {
            return false;
        };
        self.placements[id as usize].suspended = suspended;
        true
    }

    /// Lets every placement rest whose handle `rests` names (crate docs, The
    /// tick: the original's pause): the walk passes it as a suspended one,
    /// the asleep among them aren't asked whether they wake, and the slides
    /// it began hold where they are; it keeps its locals, its behaviour and
    /// its clock, and runs no SHUTDOWN or STARTUP. Asked again each step, it
    /// names the placements spawned since; [`Vm::unrest`] lets them all go
    /// on where they were.
    pub fn rest(&mut self, rests: impl Fn(Handle) -> bool) {
        self.resting = self
            .placements
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.removed && rests(p.handle))
            .map(|(id, _)| id as PlacementId)
            .collect();
    }

    /// Ends a rest ([`Vm::rest`]).
    pub fn unrest(&mut self) {
        self.resting.clear();
    }

    /// Whether a rest holds placement `id` ([`Vm::rest`]).
    pub fn resting(&self, id: PlacementId) -> bool {
        self.resting.contains(&id)
    }

    pub fn held(&self) -> Vec<Handle> {
        self.placements
            .iter()
            .filter(|p| p.held)
            .map(|p| p.handle)
            .collect()
    }

    /// The placement running under `handle`, if one does.
    pub fn placement_of(&self, handle: Handle) -> Option<PlacementId> {
        self.handles.get(&handle).copied()
    }

    /// The handle a placement runs under.
    pub fn handle_of(&self, id: PlacementId) -> Option<Handle> {
        self.placements.get(id as usize).map(|p| p.handle)
    }

    /// Sets a placement local by name, made as a number if the script
    /// hasn't used it yet: how an embedder puts a placement in a recorded
    /// state. False when no op names it or the placement doesn't exist.
    pub fn set_local(&mut self, id: PlacementId, name: &str, value: Value) -> bool {
        let Some(sym) = self.program.find_sym(name) else {
            return false;
        };
        if self.placements.get(id as usize).is_none() {
            return false;
        }
        let c = match self.placements[id as usize].locals.get(&sym) {
            Some(&c) => c,
            None => {
                self.cells.push(Cell {
                    kind: CellKind::Value,
                    value: Value::Int(0),
                    origin: None,
                });
                let c = (self.cells.len() - 1) as u32;
                self.placements[id as usize].locals.insert(sym, c);
                c
            }
        };
        self.write_cell(c, value, 0);
        true
    }

    /// Puts the placement running under `handle` to sleep or wakes it
    /// (crate docs, The tick): an inactive placement isn't ticked and keeps
    /// its locals, its STARTUP running on its first tick awake (again, for
    /// one that started: its sleep ran its SHUTDOWN, after one last tick),
    /// its `system.script timer` from 0; one put to sleep
    /// joins the asleep list's end, and one woken ticks after every
    /// placement already awake. False when no placement runs under it.
    pub fn set_asleep(&mut self, handle: Handle, asleep: bool) -> bool {
        let Some(&id) = self.handles.get(&handle) else {
            return false;
        };
        if asleep {
            self.sleep(id);
        } else {
            self.wake(id);
        }
        true
    }

    /// One pass of the embedder's activity rule, each placement's handle
    /// with whether it's awake (crate docs, The tick): those going to sleep
    /// first, in their awake list's order, each joining the asleep list's
    /// end; then those waking, in the asleep list's order, each joining its
    /// group's end. So placements waking together tick in the order they
    /// went to sleep, whatever order the pass names them in. A handle no
    /// placement runs under is skipped.
    pub fn set_activity(&mut self, activity: &[(Handle, bool)]) {
        let awake: HashMap<PlacementId, bool> = activity
            .iter()
            .filter_map(|&(h, a)| self.handles.get(&h).map(|&id| (id, a)))
            .collect();
        let listed: Vec<PlacementId> = self
            .activators
            .iter()
            .chain(&self.order)
            .chain(&self.rejoin)
            .copied()
            .collect();
        for id in listed {
            if awake.get(&id) == Some(&false) {
                self.sleep(id);
            }
        }
        for id in self.sleeping.clone() {
            if awake.get(&id) == Some(&true) {
                self.wake(id);
            }
        }
    }

    /// `id` asleep, on the asleep list's end if it wasn't already. One that
    /// has started and runs (not inert, held, taken off or stopped) joins
    /// the shutdown queue as it goes to sleep (crate docs, The tick): the
    /// next walk still ticks it once at its place, then the queue
    /// ([`Vm::shut_down`]) clears its started flag and runs its SHUTDOWN,
    /// if its script has one, so it runs STARTUP again when it wakes.
    fn sleep(&mut self, id: PlacementId) {
        let p = &mut self.placements[id as usize];
        if p.asleep {
            return;
        }
        let last_tick =
            p.started && !p.shutdown && !p.inert && !p.held && !p.removed && p.stopped.is_none();
        p.asleep = true;
        self.sleeping.push(id);
        if last_tick {
            p.last_tick = true;
            self.shutting.push(id);
        }
    }

    /// `id` awake: off the asleep list and on its group's end, if it slept,
    /// its `system.script timer` from 0 again (its declared locals went
    /// with its shutdown, [`Vm::let_go_of_locals`]). Woken before the queue its
    /// sleep joined has run (between two steps), it never slept: off the
    /// queue, it carries on started, its timer and locals kept.
    fn wake(&mut self, id: PlacementId) {
        let p = &mut self.placements[id as usize];
        if p.asleep {
            p.asleep = false;
            if p.anew {
                p.anew = false;
                self.made_anew.push(p.handle);
            }
            if p.last_tick {
                p.last_tick = false;
                if !p.removed {
                    self.shutting.retain(|&s| s != id);
                }
            } else {
                p.active = 0.0;
            }
            self.sleeping.retain(|&s| s != id);
            self.move_to_end(id);
        }
    }

    /// Makes the placement running under `handle` an activator, or not
    /// (crate docs, The tick): the hero's own minion, whose group ticks
    /// ahead of every other placement; it joins its new group's end. False
    /// when no placement runs under it.
    pub fn set_activator(&mut self, handle: Handle, activator: bool) -> bool {
        let Some(&id) = self.handles.get(&handle) else {
            return false;
        };
        if self.placements[id as usize].activator != activator {
            self.unlist(id);
            self.placements[id as usize].activator = activator;
            let list = self.list_mut(activator);
            list.push(id);
        }
        true
    }

    /// Sends the placement running under `handle` round its states, as the
    /// original's `reset` of a placement does (crate docs, The tick): off
    /// its group's list, its `system.script timer` back to 0, and back on
    /// the list's end once the walk has passed every group, ticking there:
    /// after every placement on the lists this step, those that join them
    /// during the walk included. False when no placement runs under it.
    pub fn requeue(&mut self, handle: Handle) -> bool {
        let Some(&id) = self.handles.get(&handle) else {
            return false;
        };
        self.unlist(id);
        self.rejoin.push(id);
        self.placements[id as usize].active = 0.0;
        true
    }

    /// Placement `id`'s reset of itself (crate docs, The tick; openspec
    /// AS.67): its SHUTDOWN pending when it has one and has started, and
    /// round from its STARTUP once its tick is done ([`Vm::restart`]). One
    /// taken off, stopped, inert or held is left as it is.
    fn go_round(&mut self, id: PlacementId) {
        let has_shutdown = self
            .program
            .scripts
            .get(self.placements[id as usize].script as usize)
            .is_some_and(|s| s.shutdown.is_some());
        let p = &mut self.placements[id as usize];
        if p.removed || p.stopped.is_some() || p.inert || p.held {
            return;
        }
        p.restart = true;
        if p.started && has_shutdown {
            p.shutdown = true;
        }
    }

    /// A placement its reset of itself sent round, its SHUTDOWN behind it:
    /// started flag and behaviour cleared, its locals gone, its list not
    /// yet made, its timer at 0, and back on the list's end as
    /// [`Vm::requeue`] puts it, to run STARTUP there.
    fn restart(&mut self, id: PlacementId) {
        let p = &mut self.placements[id as usize];
        p.restart = false;
        p.started = false;
        p.behaviour = None;
        p.locals.clear();
        p.others.clear();
        p.listed = false;
        p.slept_list = false;
        p.active = 0.0;
        self.unlist(id);
        self.rejoin.push(id);
    }

    /// Whether the placement is an activator.
    pub fn is_activator(&self, id: PlacementId) -> bool {
        self.placements
            .get(id as usize)
            .is_some_and(|p| p.activator)
    }

    /// The tick order as it stands: the activators', then the rest, each
    /// by name in its group's order, then those waiting to rejoin
    /// ([`Vm::requeue`]), each with its group.
    pub fn tick_order(&self) -> Vec<(bool, String)> {
        self.activators
            .iter()
            .map(|&id| (true, id))
            .chain(self.order.iter().map(|&id| (false, id)))
            .chain(
                self.rejoin
                    .iter()
                    .map(|&id| (self.placements[id as usize].activator, id)),
            )
            .map(|(g, id)| (g, self.placements[id as usize].name.clone()))
            .collect()
    }

    fn list_mut(&mut self, activators: bool) -> &mut Vec<PlacementId> {
        if activators {
            &mut self.activators
        } else {
            &mut self.order
        }
    }

    /// Takes `id` off its group's list, the walk's cursor stepped back when
    /// it sat before it in the group being walked, or off the rejoin list.
    fn unlist(&mut self, id: PlacementId) {
        if let Some(at) = self.rejoin.iter().position(|&o| o == id) {
            self.rejoin.remove(at);
            return;
        }
        let group = self.placements[id as usize].activator;
        let list = self.list_mut(group);
        let Some(at) = list.iter().position(|&o| o == id) else {
            return;
        };
        list.remove(at);
        if let Some((g, next)) = self.cursor.as_mut()
            && *g == group
            && at < *next
        {
            *next -= 1;
        }
    }

    /// `id` off its group's list and back on at its end.
    fn move_to_end(&mut self, id: PlacementId) {
        self.unlist(id);
        let group = self.placements[id as usize].activator;
        self.list_mut(group).push(id);
    }

    /// Takes the placement running under `handle` off as a script's `remove`
    /// of it does: its script stopped for good, never told again, its
    /// SHUTDOWN left to run ([`Vm::shut_down`]: at the next step's end, or
    /// when the embedder calls it). An embedder's, for a placement a run
    /// carries over as taken off (openspec AH.27) or a stream unloaded
    /// (AH.105). False when none runs under it or it's already off.
    pub fn remove(&mut self, handle: Handle) -> bool {
        self.handles.contains_key(&handle) && self.take_off(Value::Entity(handle))
    }

    /// Runs the SHUTDOWN of every placement taken off or put to sleep
    /// started since the last run that still has one to run, in the order
    /// they joined the queue (crate docs, The tick): each in a tick of its
    /// own that runs PRESCRIPT to its SHUTDOWN and ends there, its
    /// `system.script timer` not growing; one a SHUTDOWN takes off runs its
    /// own after; a sleeper whose script has no SHUTDOWN only has its
    /// started flag cleared. [`Vm::step`] runs this once
    /// its walk is done; an embedder
    /// that takes placements off between steps runs it before it adds a
    /// placement under one of their handles (a character's file again,
    /// openspec AH.105), so the old SHUTDOWN can't act through the handle on
    /// the new one. Strict mode returns the first stop; play mode records it.
    pub fn shut_down(&mut self, host: &mut dyn Host) -> Result<StepReport, Halt> {
        let mut report = StepReport::default();
        self.shut_down_into(&mut report, host)?;
        Ok(report)
    }

    fn shut_down_into(&mut self, report: &mut StepReport, host: &mut dyn Host) -> Result<(), Halt> {
        let program = self.program.clone();
        while !self.shutting.is_empty() {
            let id = self.shutting.remove(0);
            // One its sleep queued, its last tick behind it: its started flag
            // cleared, its SHUTDOWN, if any, run below. One taken off since
            // runs its SHUTDOWN as a taken-off one does; one stopped, none.
            if let Some(p) = self.placements.get_mut(id as usize)
                && p.last_tick
            {
                p.last_tick = false;
                if p.removed || p.stopped.is_some() || !p.started {
                    continue;
                }
                let has_shutdown = program
                    .scripts
                    .get(p.script as usize)
                    .is_some_and(|s| s.shutdown.is_some());
                if !has_shutdown {
                    p.started = false;
                    p.behaviour = None;
                    if let Some(s) = program.scripts.get(p.script as usize)
                        && self.config.anew_on_wake.covers(&s.name)
                    {
                        Self::let_go_of_locals(p, &s.declared);
                    }
                    continue;
                }
                p.shutdown = true;
            }
            let pending = self
                .placements
                .get(id as usize)
                .is_some_and(|p| p.shutdown && p.started && p.stopped.is_none());
            if !pending {
                continue;
            }
            let before = self.executed;
            let result = self.shutdown_tick(id, host);
            report.ticked += 1;
            report.ops += self.executed - before;
            self.adopt(&program, host);
            match result {
                Ok(None) => {}
                Ok(Some(halt)) => report.stopped.push(halt),
                Err(halt) => return Err(halt),
            }
        }
        Ok(())
    }

    /// A taken-off or sleeping placement's shutdown tick: PRESCRIPT to its
    /// SHUTDOWN, whose end ends it (crate docs, A script's frame), no
    /// seconds counted, its started flag and behaviour cleared after,
    /// however it went: a taken-off one is off for good, a sleeping one
    /// lets go of its declared locals and runs STARTUP again when it wakes.
    fn shutdown_tick(
        &mut self,
        id: PlacementId,
        host: &mut dyn Host,
    ) -> Result<Option<Halt>, Halt> {
        let p = &self.placements[id as usize];
        let (handle, script) = (p.handle, p.script);
        self.begin(Some(id), script, Value::Entity(handle));
        let result = self.execute(host);
        let out = self.finish(result);
        let program = Arc::clone(&self.program);
        let p = &mut self.placements[id as usize];
        p.shutdown = false;
        p.started = false;
        p.behaviour = None;
        if p.asleep
            && !p.removed
            && let Some(s) = program.scripts.get(script as usize)
            && self.config.anew_on_wake.covers(&s.name)
        {
            Self::let_go_of_locals(p, &s.declared);
        }
        out
    }

    /// A sleeper's locals gone once its shutdown has run (crate docs, The
    /// tick; openspec AS.233): the ones its script declares, each made again
    /// at its declared value as it's next reached once it wakes, as the
    /// original's sleepers hold no list of those until they wake. Its tags
    /// and what other scripts made on it stay, as the original keeps those
    /// on the placement itself (a wall controller's `setup data`, made by
    /// its surface's definition once at the level's start).
    fn let_go_of_locals(p: &mut Placement, declared: &HashMap<Sym, Decl>) {
        p.locals.retain(|name, _| !declared.contains_key(name));
        // Its list goes with them, as a reset's does: woken, its STARTUP's
        // filter-1 find of a declared local finds none until that tick is
        // done (openspec AS.3476).
        p.listed = false;
        p.slept_list = true;
        p.anew = true;
    }

    /// Tells the host of each placement woken with its locals made anew
    /// since the last call, before anything of its runs.
    fn tell_made_anew(&mut self, host: &mut dyn Host) {
        for h in std::mem::take(&mut self.made_anew) {
            host.made_anew(h);
        }
    }

    /// Whether the placement is asleep (inactive).
    pub fn asleep(&self, id: PlacementId) -> bool {
        self.placements.get(id as usize).is_some_and(|p| p.asleep)
    }

    /// What listed scripts reached off the whitelist so far, one row per
    /// pair, in the order first reached (openspec AV.1; [`crate::reach`]).
    pub fn off_list(&self) -> &OffList {
        &self.off_list
    }

    /// Whether the placement under `handle` was added inert.
    pub fn is_inert_handle(&self, handle: Handle) -> bool {
        self.inert_handles.contains(&handle)
    }

    /// Whether the VM holds a placement under `handle`.
    pub fn holds_handle(&self, handle: Handle) -> bool {
        self.handles.contains_key(&handle)
    }

    /// The whitelist placements added from now on are listed by; those
    /// added before keep what they were added as.
    pub fn set_whitelist(&mut self, whitelist: Whitelist) {
        self.config.whitelist = whitelist;
    }

    /// The embedder's wake of an inert placement ([`How::Woken`]): `by`'s
    /// script wrote the range or buffer that wakes `what` by the activity
    /// rule. Nothing when `what` isn't inert.
    pub fn note_woken(&mut self, by: Handle, what: Handle) {
        if !self.inert_handles.contains(&what) {
            return;
        }
        let by = self.name_of_handle(by);
        self.note_reach_by(&by, what, How::Woken);
    }

    /// The name of the placement under `handle`, empty for none.
    fn name_of_handle(&self, handle: Handle) -> String {
        self.handles
            .get(&handle)
            .and_then(|&id| self.placements.get(id as usize))
            .map_or_else(String::new, |p| p.name.clone())
    }

    /// `what`, inert, reached `how` by the running placement.
    fn note_reach(&mut self, what: Handle, how: How) {
        if !self.inert_handles.contains(&what) {
            return;
        }
        let key = (self.run.placement, what, how);
        if let Some(&i) = self.off_list_rows.get(&key) {
            self.off_list.bump(i);
            return;
        }
        let by = self
            .run
            .placement
            .and_then(|id| self.placements.get(id as usize))
            .map_or_else(String::new, |p| p.name.clone());
        if let Some(i) = self.note_reach_by(&by, what, how) {
            self.off_list_rows.insert(key, i);
        }
    }

    fn note_reach_by(&mut self, by: &str, what: Handle, how: How) -> Option<usize> {
        let p = self
            .handles
            .get(&what)
            .and_then(|&id| self.placements.get(id as usize))?;
        let script = self
            .program
            .scripts
            .get(p.script as usize)
            .map_or("", |s| s.name.as_str());
        Some(self.off_list.note(by, &p.name, script, how, self.steps))
    }

    /// Each inert placement set `s` holds, reached [`How::Held`].
    fn note_held(&mut self, s: u32) {
        if self.inert_handles.is_empty() || self.query_sets.contains(&s) {
            return;
        }
        let Some(set) = self.sets.get(s as usize) else {
            return;
        };
        let held: Vec<Handle> = set
            .elems
            .iter()
            .filter_map(|v| match *v {
                Value::Entity(h) => Some(h),
                Value::Object(o) => self.objects.get(&o).copied(),
                _ => None,
            })
            .filter(|h| self.inert_handles.contains(h))
            .collect();
        for h in held {
            self.note_reach(h, How::Held);
        }
    }

    /// The placements that are inert, off the whitelist.
    pub fn inert(&self) -> Vec<Handle> {
        self.placements
            .iter()
            .filter(|p| p.inert)
            .map(|p| p.handle)
            .collect()
    }

    /// Asks a placement to run its SHUTDOWN on its next tick.
    pub fn request_shutdown(&mut self, id: PlacementId) {
        if let Some(p) = self.placements.get_mut(id as usize) {
            p.shutdown = true;
        }
    }

    /// The running placement's behaviour as the object `set behavior`
    /// names; nothing outside a placement or before its first.
    fn current_behaviour(&self) -> Value {
        let Some(p) = self
            .run
            .placement
            .and_then(|id| self.placements.get(id as usize))
        else {
            return Value::Null;
        };
        let op = p.behaviour.and_then(|pos| {
            self.program
                .scripts
                .get(p.script as usize)?
                .ops
                .get(pos as usize)
                .copied()
        });
        match op {
            Some(op) => Value::Object(self.program.op_info[op as usize].obj),
            None => Value::Null,
        }
    }

    /// The placement's current behaviour, by name as lowercased.
    pub fn behaviour(&self, id: PlacementId) -> Option<&str> {
        let p = self.placements.get(id as usize)?;
        let pos = p.behaviour?;
        let script = self.program.scripts.get(p.script as usize)?;
        let op = *script.ops.get(pos as usize)?;
        match &self.program.ops[op as usize] {
            Ins::Behaviour { name } => Some(self.program.sym(*name)),
            _ => None,
        }
    }

    /// Why a placement's script stopped, in play mode.
    pub fn stopped(&self, id: PlacementId) -> Option<&Halt> {
        self.placements.get(id as usize)?.stopped.as_ref()
    }

    /// A placement local by name; `None` until the script has used it.
    pub fn local(&self, id: PlacementId, name: &str) -> Option<Value> {
        let sym = self.program.find_sym(name)?;
        let c = *self.placements.get(id as usize)?.locals.get(&sym)?;
        Some(self.cells[c as usize].value)
    }

    /// Every variable a placement holds by `name`: the one its locals key
    /// by it, then those kept beside it under other containers.
    #[cfg(test)]
    pub(crate) fn locals_named(&self, id: PlacementId, name: &str) -> Vec<Value> {
        let Some(sym) = self.program.find_sym(name) else {
            return Vec::new();
        };
        let Some(p) = self.placements.get(id as usize) else {
            return Vec::new();
        };
        let others = p.others.iter().filter(|(n, _, _)| *n == sym).map(|o| o.2);
        p.locals
            .get(&sym)
            .copied()
            .into_iter()
            .chain(others)
            .map(|c| self.cells[c as usize].value)
            .collect()
    }

    /// A macro frame's variable, by name: what a call left there before its
    /// use block closed (nothing, once it has).
    pub fn frame(&self, def: DefId, name: &str) -> Option<Value> {
        let sym = self.program.find_sym(name)?;
        let c = *self.frames.get(&def)?.get(&sym)?;
        Some(self.cells[c as usize].value)
    }

    /// A file variable's value, made from the file if nothing has read it
    /// yet.
    pub fn global(&mut self, g: GlobalId) -> Option<Value> {
        let c = self.global_cell(g).ok()?;
        Some(self.cells[c as usize].value)
    }

    /// A file variable's value if something has made it yet, without making
    /// it: what a reader holding the VM shared asks.
    pub fn global_peek(&self, g: GlobalId) -> Option<Value> {
        let c = self.globals.get(g as usize).copied().flatten()?;
        Some(self.cells[c as usize].value)
    }

    /// Sets a file variable's number, made from the file first if nothing
    /// has read it yet: how an embedder puts the shared state in a recorded
    /// state (a test standing in for a script the whitelist doesn't run).
    /// False when it isn't a number cell.
    pub fn set_global(&mut self, g: GlobalId, value: Value) -> bool {
        let Ok(c) = self.global_cell(g) else {
            return false;
        };
        if self.cells[c as usize].kind != CellKind::Value {
            return false;
        }
        self.write_cell(c, value, 0);
        true
    }

    /// Points a reference file variable at `target`, made from the file
    /// first if nothing has read it yet, as a script's `setref` would: how an
    /// embedder makes a link the original's own unrun scripts make (the Pause
    /// Controller's level switch naming the adventure it enters, openspec
    /// AS.38). False when it isn't a reference.
    pub fn set_global_reference(&mut self, g: GlobalId, target: Value) -> bool {
        let Ok(c) = self.global_cell(g) else {
            return false;
        };
        if self.cells[c as usize].kind != CellKind::Reference {
            return false;
        }
        self.write_cell(c, target, 0);
        true
    }

    /// The members of the set `v` holds or names; `None` for a non-set.
    pub fn set(&self, v: Value) -> Option<&[Value]> {
        match self.peek(v) {
            Value::Set(s) => self.sets.get(s as usize).map(|s| s.elems.as_slice()),
            _ => None,
        }
    }

    /// A field of the structure `v` holds or names; `None` when missing.
    pub fn field(&self, v: Value, name: &str) -> Option<Value> {
        let sym = self.program.find_sym(name)?;
        match self.peek(v) {
            Value::Struct(s) => {
                let (_, c) = self
                    .structs
                    .get(s as usize)?
                    .fields
                    .iter()
                    .find(|(n, _)| *n == sym)?;
                Some(self.cells[*c as usize].value)
            }
            _ => None,
        }
    }

    /// A number field of the structure `v` holds or names as a reference
    /// read gives it, the place itself (what a script hands a macro's set
    /// reference by reference, openspec AT.47); `None` when missing or not
    /// a number variable.
    pub fn field_place(&self, v: Value, name: &str) -> Option<Value> {
        let sym = self.program.find_sym(name)?;
        let Value::Struct(s) = self.peek(v) else {
            return None;
        };
        let &(_, c) = self
            .structs
            .get(s as usize)?
            .fields
            .iter()
            .find(|(n, _)| *n == sym)?;
        (self.cells[c as usize].kind == CellKind::Value).then_some(Value::Cell(c))
    }

    /// `element` added to the set `set` holds or names, as a `combine` adds
    /// it (a member already there isn't added twice). False when `set` holds
    /// no set.
    pub fn set_add(&mut self, set: Value, element: Value) -> bool {
        let Value::Set(s) = self.peek(set) else {
            return false;
        };
        self.combine(s, element, 0).is_ok()
    }

    /// Sets a number field of the structure `v` holds or names: how an
    /// embedder puts a recorded state's shared numbers in (the combat
    /// manager's next alert at an anchor). False when the structure has no
    /// number field of that name.
    pub fn set_field(&mut self, v: Value, name: &str, value: Value) -> bool {
        let Some(sym) = self.program.find_sym(name) else {
            return false;
        };
        let Value::Struct(s) = self.peek(v) else {
            return false;
        };
        let Some(c) = self
            .structs
            .get(s as usize)
            .and_then(|st| st.fields.iter().find(|(n, _)| *n == sym))
            .map(|(_, c)| *c)
        else {
            return false;
        };
        if self.cells[c as usize].kind != CellKind::Value {
            return false;
        }
        self.write_cell(c, value, 0);
        true
    }

    /// Points a reference field of the structure `v` holds or names at
    /// `target`, as `setref` does: how an embedder makes a link the
    /// original's own unrun scripts make (the portal manager handing a
    /// slot its tag's data, openspec AH.23). False when the structure has
    /// no reference field of that name.
    pub fn set_reference(&mut self, v: Value, name: &str, target: Value) -> bool {
        let Some(sym) = self.program.find_sym(name) else {
            return false;
        };
        let Value::Struct(s) = self.peek(v) else {
            return false;
        };
        let Some(c) = self
            .structs
            .get(s as usize)
            .and_then(|st| st.fields.iter().find(|(n, _)| *n == sym))
            .map(|(_, c)| *c)
        else {
            return false;
        };
        if !matches!(
            self.cells[c as usize].kind,
            CellKind::Reference | CellKind::SetReference
        ) {
            return false;
        }
        self.write_cell(c, target, 0);
        true
    }

    /// Writes a number into the number variable `v` names (a set's member,
    /// [`Value::Cell`]), converted as a script's write converts it: how an
    /// embedder puts a figure's words in its tag's save area (AH.23). False
    /// when `v` names no number variable.
    pub fn put(&mut self, v: Value, value: Value) -> bool {
        let Value::Cell(c) = v else {
            return false;
        };
        match self.cells.get(c as usize) {
            Some(cell) if cell.kind == CellKind::Value => {
                self.write_cell(c, value, 0);
                true
            }
            _ => false,
        }
    }

    /// Appends one fresh default member to the set `v` holds or names, as
    /// `inc count` does, and returns it: how an embedder makes what the
    /// original's own unrun scripts would (the portal save control's data
    /// for a tag put on the portal, AH.23). `None` for anything but a set,
    /// or a member that can't be made.
    pub fn grow(&mut self, v: Value, host: &mut dyn Host) -> Option<Value> {
        let Value::Set(s) = self.materialize(v) else {
            return None;
        };
        let n = self.sets.get(s as usize)?.elems.len();
        self.resize(s, n + 1, host).ok()?;
        self.sets[s as usize].elems.last().copied()
    }

    /// A fresh structure of the definition placed under `name`, each field
    /// made as a structure variable's are (numbers 0, references nothing,
    /// sets empty): how an embedder makes what a script's spawn of a
    /// structure variable would hand it (the objectives screen's data,
    /// openspec AS.53). `None` when no structure is placed under `name`.
    pub fn new_structure(&mut self, name: &str) -> Option<Value> {
        let def = self.program.structure_named(name)?;
        self.new_struct(def, 0).ok().flatten().map(Value::Struct)
    }

    /// What `v` holds when it names a cell or a file variable that has one
    /// (a set's number member, a reference's target); `v` itself otherwise.
    pub fn value(&self, v: Value) -> Value {
        self.peek(v)
    }

    /// Every field the structure `v` holds or names, by name as
    /// lowercased, in the order they were made.
    pub fn fields(&self, v: Value) -> Vec<(&str, Value)> {
        match self.peek(v) {
            Value::Struct(s) => self.structs.get(s as usize).map_or(Vec::new(), |st| {
                st.fields
                    .iter()
                    .map(|(n, c)| (self.program.sym(*n), self.cells[*c as usize].value))
                    .collect()
            }),
            _ => Vec::new(),
        }
    }

    /// A value cell's content (`None` until written or read).
    pub fn value_cell(&self, receiver: Option<Value>, member: MemberId) -> Option<Value> {
        let key = (receiver.map_or(Recv::Head, recv), member);
        let slot = *self.value_cells.get(&key)?;
        self.value_cell_values.get(slot as usize).copied()
    }

    /// A value cell kept beneath an object value cell reading nothing
    /// (`object`, on whatever receiver holds it): what a script last wrote
    /// to `member` through it (crate docs, Members; openspec AS.2847, the
    /// viewport's black and white effect's level). None before a write.
    pub fn value_cell_beneath(&self, object: MemberId, member: MemberId) -> Option<Value> {
        let mut found = None;
        for (&(_, m), &slot) in self.value_cells.iter() {
            if m != object {
                continue;
            }
            if let Some(&beneath) = self.value_cells.get(&(Recv::ValueCell(slot), member)) {
                found = self.value_cell_values.get(beneath as usize).copied();
                break;
            }
        }
        found
    }

    /// Writes a value cell from outside the scripts, making it if no path
    /// has yet (an embedder's test setting what a script would leave).
    /// Test-only (the `test-fixtures` feature): nothing that ships writes a
    /// script's cell from outside.
    #[cfg(feature = "test-fixtures")]
    pub fn set_value_cell(&mut self, receiver: Option<Value>, member: MemberId, value: Value) {
        let key = (receiver.map_or(Recv::Head, recv), member);
        let slot = *self.value_cells.entry(key).or_insert_with(|| {
            self.value_cell_values.push(value);
            (self.value_cell_values.len() - 1) as u32
        });
        self.value_cell_values[slot as usize] = value;
    }

    /// Writes a value cell kept beneath an object value cell reading nothing
    /// from outside the scripts, as a script's write through the object
    /// leaves it ([`Vm::value_cell_beneath`] reads it back; openspec
    /// AS.2996). Test-only (the `test-fixtures` feature).
    #[cfg(feature = "test-fixtures")]
    pub fn set_value_cell_beneath(&mut self, object: MemberId, member: MemberId, value: Value) {
        let slot = *self
            .value_cells
            .entry((Recv::Head, object))
            .or_insert_with(|| {
                self.value_cell_values.push(Value::Null);
                (self.value_cell_values.len() - 1) as u32
            });
        let beneath = *self
            .value_cells
            .entry((Recv::ValueCell(slot), member))
            .or_insert_with(|| {
                self.value_cell_values.push(value);
                (self.value_cell_values.len() - 1) as u32
            });
        self.value_cell_values[beneath as usize] = value;
    }

    /// Every member a path has named since the VM was made, the VM's own
    /// included: the count's "reached".
    pub fn reached(&self) -> &HashSet<MemberId> {
        &self.reached
    }

    /// Each engine member a path read or wrote since the VM was made: its
    /// reads and writes (a value cell's included), the count's evidence
    /// for whether a branch reads one.
    pub fn uses(&self) -> &HashMap<MemberId, (u64, u64)> {
        &self.uses
    }

    /// A placement's `system.script timer`: seconds of ticks so far.
    pub fn active_seconds(&self, id: PlacementId) -> Option<f32> {
        self.placements.get(id as usize).map(|p| p.active)
    }

    /// Calls per macro since the VM was made (a call [`Vm::call`] makes
    /// included).
    pub fn calls(&self) -> &HashMap<DefId, u64> {
        &self.calls
    }

    /// Calls per call site (script, position) since the VM was made.
    pub fn call_sites(&self) -> &HashMap<(ScriptId, u32), u64> {
        &self.call_sites
    }

    /// Ops executed since the VM was made.
    pub fn executed(&self) -> u64 {
        self.executed
    }

    pub fn log(&self) -> &[LogLine] {
        &self.log
    }

    pub fn drain_log(&mut self) -> Vec<LogLine> {
        std::mem::take(&mut self.log)
    }

    /// Records each op executed from here on, as (script, position), up to
    /// `cap` of them (`None` stops recording): a tool's view of what a
    /// tick ran.
    pub fn trace(&mut self, cap: Option<usize>) {
        self.trace = cap.map(|c| (c, Vec::new()));
    }

    /// What [`Vm::trace`] has recorded, taken.
    pub fn traced(&mut self) -> Vec<(ScriptId, u32)> {
        self.trace
            .as_mut()
            .map(|(_, t)| std::mem::take(t))
            .unwrap_or_default()
    }

    /// One logic tick: every placement that isn't inert, asleep or stopped,
    /// in the tick order (crate docs, The tick), then the SHUTDOWN of each
    /// taken off with one to run. Strict mode returns the first stop; play
    /// mode records it and runs the rest.
    pub fn step(&mut self, host: &mut dyn Host) -> Result<StepReport, Halt> {
        self.step_with(host, &mut |_, _, _| Ok(()))
    }

    /// [`Vm::step`], with `native` run for each held placement where the
    /// walk reaches it (crate docs, The tick): what an embedder runs in a
    /// placement's place natively (design decision 2's player loop: the
    /// portal manager's and the game systems' ticks). A native's halt ends
    /// the step there.
    pub fn step_with(
        &mut self,
        host: &mut dyn Host,
        native: &mut Native<'_>,
    ) -> Result<StepReport, Halt> {
        let mut report = StepReport::default();
        self.steps += 1;
        if !self.slid {
            match self.slide(host) {
                Ok(slid) => report.stopped = slid.stopped,
                Err(halt) => {
                    self.slid = false;
                    return Err(halt);
                }
            }
        }
        self.walking = true;
        let result = self.tick_all(&mut report, host, native);
        self.walking = false;
        // The frame's over: the next slides begin the next.
        self.slid = false;
        self.cursor = None;
        result.map(|()| report)
    }

    /// Every placement's tick, in the tick order: the activators' group,
    /// then the rest's, each list walked from its head as it stands when the
    /// walk reaches each place; a held placement runs `native` there. What
    /// one spawns with a script of its own joins the order's end and ticks
    /// this tick too ([`Host::adopt`]). Then those sent round their states
    /// ([`Vm::requeue`]), each back on its group's end and ticked there, in
    /// the order they were sent; one sent again after its turn waits for
    /// the next step. Last, the SHUTDOWN of each placement taken off with
    /// one still to run ([`Vm::shut_down`]).
    fn tick_all(
        &mut self,
        report: &mut StepReport,
        host: &mut dyn Host,
        native: &mut Native<'_>,
    ) -> Result<(), Halt> {
        let program = self.program.clone();
        self.adopt(&program, host);
        self.tell_made_anew(host);
        for group in [true, false] {
            self.cursor = Some((group, 0));
            while let Some((g, at)) = self.cursor {
                let list = if g { &self.activators } else { &self.order };
                let Some(&id) = list.get(at) else {
                    break;
                };
                self.cursor = Some((g, at + 1));
                self.tick_in_place(id, &program, report, host, native)?;
            }
        }
        self.cursor = None;
        let mut rejoined = Vec::new();
        let mut at = 0;
        while let Some(&id) = self.rejoin.get(at) {
            if rejoined.contains(&id) {
                at += 1;
                continue;
            }
            self.rejoin.remove(at);
            rejoined.push(id);
            let group = self.placements[id as usize].activator;
            self.list_mut(group).push(id);
            self.tick_in_place(id, &program, report, host, native)?;
        }
        // Then the asleep placements' checks (crate docs, The tick; openspec
        // AS.83): one the host's rule finds awake now wakes onto its group's
        // end and ticks there, this step.
        self.wake_checks(&program, report, host, native)?;
        // Then what was taken off this step, or since the last, runs its
        // SHUTDOWN (crate docs, The tick).
        self.shut_down_into(report, host)
    }

    /// The asleep placements' checks after the walk (crate docs, The tick):
    /// the host asked which of the asleep, in the asleep list's order, its
    /// activity rule finds awake now ([`Host::wakes`]), each it names woken
    /// onto its group's end and ticked there. One put to sleep this step,
    /// its last tick still to come or behind it, isn't asked: it goes
    /// through the shutdown queue.
    fn wake_checks(
        &mut self,
        program: &Program,
        report: &mut StepReport,
        host: &mut dyn Host,
        native: &mut Native<'_>,
    ) -> Result<(), Halt> {
        let asleep: Vec<Handle> = self
            .sleeping
            .iter()
            .filter(|id| !self.resting.contains(id))
            .map(|&id| &self.placements[id as usize])
            .filter(|p| p.asleep && !p.last_tick && !p.removed)
            .map(|p| p.handle)
            .collect();
        if asleep.is_empty() {
            return Ok(());
        }
        for h in host.wakes(&asleep) {
            let Some(&id) = self.handles.get(&h) else {
                continue;
            };
            if !self.placements[id as usize].asleep {
                continue;
            }
            self.wake(id);
            self.tell_made_anew(host);
            self.tick_in_place(id, program, report, host, native)?;
        }
        Ok(())
    }

    /// Placement `id`'s turn in the walk: nothing if it's inert, taken off,
    /// asleep (but for the last tick of one its sleep put on the shutdown
    /// queue) or stopped; `native` if it's held; else its tick. What the
    /// turn spawns is adopted after it.
    fn tick_in_place(
        &mut self,
        id: PlacementId,
        program: &Program,
        report: &mut StepReport,
        host: &mut dyn Host,
        native: &mut Native<'_>,
    ) -> Result<(), Halt> {
        let p = &self.placements[id as usize];
        if p.inert || p.removed || (p.asleep && !p.last_tick) || p.suspended || p.stopped.is_some()
        {
            return Ok(());
        }
        if self.resting.contains(&id) {
            return Ok(());
        }
        if p.held {
            native(self, id, host)?;
            self.adopt(program, host);
            return Ok(());
        }
        if p.native_first {
            self.placements[id as usize].native_first = false;
            native(self, id, host)?;
        }
        let before = self.executed;
        let result = self.tick(id, host);
        report.ticked += 1;
        report.ops += self.executed - before;
        self.adopt(program, host);
        match result {
            Ok(None) => Ok(()),
            Ok(Some(halt)) => {
                report.stopped.push(halt);
                Ok(())
            }
            Err(halt) => Err(halt),
        }
    }

    /// The frame's slides, once a frame before the scripts (crate docs,
    /// Slides): each running slider a tick's seconds on, its place written
    /// where it now stands, one finished landing on its target and ending.
    /// A slider begun this frame first moves in the next. [`Vm::step`] runs
    /// this itself unless the embedder has this frame, as one that makes
    /// native calls ahead of the step does first. A slider whose write
    /// stops in play mode ends, and its placement's script stops with it.
    pub fn slide(&mut self, host: &mut dyn Host) -> Result<StepReport, Halt> {
        let mut report = StepReport::default();
        self.frame += 1;
        self.slid = true;
        if self.running == 0 {
            self.live.clear();
            return Ok(report);
        }
        let dt = self.config.tick_seconds;
        let live = std::mem::take(&mut self.live);
        let mut failed = None;
        for &id in &live {
            let i = id as usize;
            let s = &mut self.sliders[i];
            if !s.running
                || s.begun >= self.frame
                || s.placement.is_some_and(|p| self.resting.contains(&p))
            {
                continue;
            }
            let (spot, placement) = (s.spot, s.placement);
            if self.slid_gone(spot, placement, host) {
                self.stop_slider(id);
                continue;
            }
            let s = &mut self.sliders[i];
            s.elapsed += dt * s.rate / 100.0;
            let mut done = s.elapsed + 1e-6 >= s.time;
            // At a pass's end: a ping pong one out turns back, looping or
            // not; any other pass ends the slide unless it loops.
            if done && (s.looping || (s.ping_pong && !s.back)) {
                s.elapsed = (s.elapsed - s.time).max(0.0);
                if s.ping_pong {
                    s.back = !s.back;
                }
                done = false;
            }
            let x = s.elapsed / s.time;
            let k = eased(if s.back { 1.0 - x } else { x }, s.out, s.in_);
            // Ended, it lands where its last pass was going: its target, or
            // back where it began from a ping pong's return.
            let v = match (done, s.back) {
                (true, false) => s.to,
                (true, true) => s.from,
                (false, _) => between(s.from, s.to, k).unwrap_or(s.to),
            };
            let (spot, placement, ctx, receiver) = (s.spot, s.placement, s.ctx, s.receiver);
            if done {
                self.stop_slider(id);
            }
            report.ticked += 1;
            self.begin(placement, ctx, receiver);
            self.sliding = true;
            let result = self.write(spot, v, host);
            self.sliding = false;
            match self.finish(result) {
                Ok(None) => {}
                Ok(Some(halt)) => {
                    self.stop_slider(id);
                    report.stopped.push(halt);
                }
                Err(halt) => {
                    failed = Some(halt);
                    break;
                }
            }
        }
        // Any begun meanwhile follow those scanned, in the order begun.
        let begun = std::mem::replace(&mut self.live, live);
        self.live.extend(begun);
        let sliders = &self.sliders;
        self.live.retain(|&i| sliders[i as usize].running);
        match failed {
            Some(halt) => Err(halt),
            None => Ok(report),
        }
    }

    /// A tick the embedder ran natively for a placement (the portal
    /// manager's, decision 2's player loop): its `system.script timer`
    /// grows by a tick's seconds, as a tick of its own would.
    pub fn count_tick(&mut self, id: PlacementId) {
        let dt = self.config.tick_seconds;
        if let Some(p) = self.placements.get_mut(id as usize) {
            p.active += dt;
        }
    }

    /// Sliders a script's writes have compared their places with so far.
    #[cfg(test)]
    pub(crate) fn slides_compared(&self) -> u64 {
        self.slides_compared
    }

    /// Sliders running now.
    pub fn sliders_running(&self) -> usize {
        self.running
    }

    /// Sliders a frame's slides and a script's write scan: those running,
    /// and any that ended since the last scan.
    pub fn sliders_scanned(&self) -> usize {
        self.live.len()
    }

    /// Whether an embedder's calls outside a step's walk adopt what the
    /// host has spawned on a `find variable` on it, as the walk does (crate
    /// docs, The tick): the TV's entry beams' manager on its own (openspec
    /// AS.200: an enemy minion's beam's on-spawn logic sets the minion
    /// controller it spawns the op after). Off, the embedder adds what a
    /// call spawned once it's done.
    pub fn set_adopt_in_calls(&mut self, on: bool) {
        self.adopt_in_calls = on;
    }

    /// What the host has spawned with scripts of their own, added at the
    /// order's end.
    fn adopt(&mut self, program: &Program, host: &mut dyn Host) {
        for (handle, name, script) in host.adopt(program) {
            self.add(handle, &name, script);
        }
    }

    /// One tick of one placement. `Ok(Some)` is a play-mode stop.
    pub fn tick(&mut self, id: PlacementId, host: &mut dyn Host) -> Result<Option<Halt>, Halt> {
        let Some(p) = self.placements.get(id as usize) else {
            return Ok(None);
        };
        if p.inert || p.removed || p.held || (p.asleep && !p.last_tick) || p.stopped.is_some() {
            return Ok(None);
        }
        let handle = p.handle;
        let script = p.script;
        self.begin(Some(id), script, Value::Entity(handle));
        let result = self.execute(host);
        let dt = self.config.tick_seconds;
        if let Some(p) = self.placements.get_mut(id as usize) {
            p.active += dt;
            p.listed |= p.started;
            if p.first_tick && p.started {
                p.held = true;
            }
        }
        let out = self.finish(result);
        if let Some(p) = self.placements.get_mut(id as usize) {
            p.set_up |= p.started && p.stopped.is_none() && out.as_ref().is_ok_and(Option::is_none);
            // Its reset of itself, its SHUTDOWN run (openspec AS.67); one
            // taken off or stopped since goes no further.
            if p.restart && (p.removed || p.stopped.is_some()) {
                p.restart = false;
            } else if p.restart && !p.shutdown {
                self.restart(id);
            }
        }
        out
    }

    /// Whether a placement's first tick, its STARTUP's, ran through without
    /// stopping: the character whose setup it is has set himself up
    /// (openspec AG.27). False for one never ticked, and for one that
    /// stopped in it.
    pub fn set_up(&self, id: PlacementId) -> bool {
        self.placements.get(id as usize).is_some_and(|p| p.set_up)
    }

    /// Runs the ops at positions `from..to` of a placement's own script as
    /// a stretch of its tick (crate docs, A stretch of a tick): its locals,
    /// `my` and its `system.script timer` as its tick reads them, no tick
    /// counted. What a native rule that schedules part of a placement's
    /// tick runs (design decision 2's player loop: the portal manager's
    /// ops for orbs, the award and loot, only their scheduling ours). The
    /// stretch starts and ends between statements of one list: every block
    /// it opens closes inside it. `Ok(true)` when it ran to `to`,
    /// `Ok(false)` when a `flow end` ended the tick inside it or the
    /// placement doesn't run (taken off, stopped, never added). A stop is
    /// returned in either mode, the placement stopped with it, as
    /// [`Vm::call_with`] returns one.
    pub fn run_span(
        &mut self,
        id: PlacementId,
        from: u32,
        to: u32,
        host: &mut dyn Host,
    ) -> Result<bool, Halt> {
        let Some(p) = self.placements.get(id as usize) else {
            return Ok(false);
        };
        if p.removed || p.stopped.is_some() {
            return Ok(false);
        }
        let len = self
            .program
            .scripts
            .get(p.script as usize)
            .map_or(0, |s| s.ops.len() as u32);
        if from > to || to > len {
            return Err(self.halt_outside(Reason::Unsupported(format!(
                "a stretch {from}..{to} of a list of {len} ops"
            ))));
        }
        let (handle, script) = (p.handle, p.script);
        self.begin(Some(id), script, Value::Entity(handle));
        self.run.pc = from;
        self.run.stop = Some(to);
        let result = if from == to {
            Ok(())
        } else {
            self.execute(host)
        };
        let ran = result.is_ok() && self.run.ctx == script && self.run.pc == to;
        match self.finish(result)? {
            None => Ok(ran),
            Some(halt) => Err(halt),
        }
    }

    /// [`Vm::run_span`] for a stretch that stops alone (crate docs, A
    /// stretch of a tick): in play mode what would stop the placement's
    /// script stops this stretch for good, logged, the placement running on
    /// and the stretch skipped from then on ([`Vm::span_stopped`]); strict
    /// mode halts as `run_span` does. The gameplay camera's frame runs so in
    /// the portal manager's tick (openspec AG.28): it stopping leaves the
    /// player loop's other stretches running and hands the view to the TV.
    pub fn run_span_apart(
        &mut self,
        id: PlacementId,
        from: u32,
        to: u32,
        host: &mut dyn Host,
    ) -> Result<bool, Halt> {
        if self.spans_stopped.contains_key(&(id, from)) {
            return Ok(false);
        }
        match self.run_span(id, from, to, host) {
            Err(h) if self.config.mode == Mode::Play => {
                if let Some(p) = self.placements.get_mut(id as usize) {
                    p.stopped = None;
                }
                self.spans_stopped.insert((id, from), h);
                Ok(false)
            }
            other => other,
        }
    }

    /// Why the stretch of `id`'s script from `from` stopped, if it did
    /// ([`Vm::run_span_apart`]).
    pub fn span_stopped(&self, id: PlacementId, from: u32) -> Option<&Halt> {
        self.spans_stopped.get(&(id, from))
    }

    /// Runs the macro `name` as a parameterless call from a fresh context,
    /// for a placement or none: what a script's first tick does when it
    /// calls one. Returns the ops it executed.
    pub fn call(
        &mut self,
        placement: Option<PlacementId>,
        name: &str,
        host: &mut dyn Host,
    ) -> Result<u32, Halt> {
        self.call_with(placement, name, &[], &[], host)
            .map(|(ops, _)| ops)
    }

    /// [`Vm::call`] with arguments, as a native caller makes one (one that
    /// only schedules the original's macros, as the join and the player loop
    /// do; stand-in ledger: `join`, `player-loop`): each `(parameter,
    /// value)` written into the callee's frame as a use op's parameter
    /// binds it, by the parameter its own INTERFACE declares under that
    /// name (any case), a set copied whole; a parameter left out reads 0,
    /// nothing or an empty set. After the body returns, each of `returns`
    /// is read from the callee's frame before it resets, as a caller's
    /// after-return code reads what a call returned (`None` for one the
    /// body never made). Returns the ops executed and those values. A stop
    /// stops `placement`'s script too, as one in its own tick would: what
    /// the player loop's natives want, the call standing in for that
    /// placement's tick ([`Vm::call_for`] is the call that stops nothing).
    pub fn call_with(
        &mut self,
        placement: Option<PlacementId>,
        name: &str,
        args: &[(&str, Value)],
        returns: &[&str],
        host: &mut dyn Host,
    ) -> Result<(u32, Vec<Option<Value>>), Halt> {
        let Some(def) = self.program.macro_named(name) else {
            return Err(self.halt_outside(Reason::Unsupported(format!("no macro {name:?}"))));
        };
        let arc = Arc::clone(&self.program);
        for &(param, value) in args {
            let Some(p) = own_parameter(&arc, def, param) else {
                return Err(self.halt_outside(Reason::Unsupported(format!(
                    "{name:?} declares no parameter {param:?}"
                ))));
            };
            let cell = match self.frame_cell(def, p.name, p.decl) {
                Ok(c) => c,
                Err(_) => {
                    return Err(self.halt_outside(Reason::Unsupported(format!(
                        "{name:?}'s parameter {param:?} can't hold a value"
                    ))));
                }
            };
            if self.cells[cell as usize].kind != CellKind::Set {
                self.reset_cell(cell, 0);
            }
            self.write_cell(cell, value, 0);
        }
        self.capture = Some(Capture {
            def,
            names: returns
                .iter()
                .map(|r| own_parameter(&arc, def, r).map(|p| p.name))
                .collect(),
            values: Vec::new(),
        });
        let receiver = placement
            .and_then(|p| self.placements.get(p as usize))
            .map_or(Value::Null, |p| Value::Entity(p.handle));
        let (sid, _) = self.program.defs[def as usize].placed.unwrap_or((0, 0));
        self.begin(placement, sid, receiver);
        self.busy.insert(def);
        self.run.calls.push(Call {
            def,
            caller: None,
            returned: false,
        });
        self.run.blocks.push(Block {
            ctx: sid,
            start: 0,
            len: 0,
            op: self.program.defs[def as usize].op,
            kind: BlockKind::Root,
        });
        let result = match self.enter(&arc, def) {
            Ok(()) => self.execute(host),
            Err(f) => Err(f),
        };
        let ops = self.run.ops;
        let finished = self.finish(result);
        let captured = self.capture.take().map(|c| c.values).unwrap_or_default();
        match finished? {
            None => {
                let mut values = captured;
                values.resize(returns.len(), None);
                Ok((ops, values))
            }
            Some(halt) => Err(halt),
        }
    }

    /// [`Vm::call_with`] in `placement`'s name for work of the embedder's
    /// own, not a stretch of that placement's tick (the join's calls on the
    /// portal manager's behalf, openspec AH.105; stand-in ledger: `join`): a
    /// stop is returned and logged as `call_with` returns one, and the
    /// placement runs on, a stop it had before kept. A character's macro
    /// stopping inside his join or deactivation so leaves the portal
    /// manager's tick, and the combat it runs, going for the rest of the
    /// level (openspec AH.165).
    pub fn call_for(
        &mut self,
        placement: PlacementId,
        name: &str,
        args: &[(&str, Value)],
        returns: &[&str],
        host: &mut dyn Host,
    ) -> Result<(u32, Vec<Option<Value>>), Halt> {
        let before = self
            .placements
            .get(placement as usize)
            .map(|p| p.stopped.clone());
        let out = self.call_with(Some(placement), name, args, returns, host);
        if out.is_err()
            && let Some(before) = before
            && let Some(p) = self.placements.get_mut(placement as usize)
        {
            p.stopped = before;
        }
        out
    }

    /// An operand's value read outside any placement, as a value read on
    /// the right of a `set` reads it (an expression computed, a path read):
    /// what a test or a tool asks of a script's data. A path through
    /// nothing reads none.
    pub fn eval(&mut self, operand: OperandId, host: &mut dyn Host) -> Result<Value, Halt> {
        let arc = Arc::clone(&self.program);
        self.begin(None, 0, Value::Null);
        match self.rhs(&arc, Some(operand), host, 0) {
            Ok(v) => {
                self.finish(Ok(()))?;
                Ok(v)
            }
            Err(Fault::Nothing) => {
                self.finish(Ok(()))?;
                Ok(Value::Null)
            }
            Err(f) => match self.finish(Err(f)) {
                Err(h) | Ok(Some(h)) => Err(h),
                Ok(None) => Ok(Value::Null),
            },
        }
    }

    fn begin(&mut self, placement: Option<PlacementId>, ctx: ScriptId, receiver: Value) {
        self.run = Run {
            placement,
            ctx,
            pc: 0,
            blocks: Vec::new(),
            calls: Vec::new(),
            frame: None,
            receiver,
            its: Value::Null,
            other_point: None,
            ops: 0,
            at: 0,
            at_op: None,
            stop: None,
        };
    }

    /// Ends a tick: closes any call still open and turns a fault into a stop.
    fn finish(&mut self, result: Result<(), Fault>) -> Result<Option<Halt>, Halt> {
        while let Some(call) = self.run.calls.pop() {
            self.close_call(call.def);
        }
        self.run.blocks.clear();
        let Err(fault) = result else {
            return Ok(None);
        };
        let reason = match fault {
            Fault::Nothing => return Ok(None),
            Fault::Member(m) => Reason::UnmodelledMember(self.config.members.name(m)),
            Fault::Op(c) => Reason::UnmodelledOp(c),
            Fault::Unsupported(s) => Reason::Unsupported(s),
            Fault::Budget => Reason::Budget(self.config.budget),
        };
        let halt = self.halt(reason);
        if let Some(id) = self.run.placement
            && let Some(p) = self.placements.get_mut(id as usize)
        {
            p.stopped = Some(halt.clone());
        }
        self.log.push(LogLine {
            placement: halt.placement,
            text: halt.to_string(),
        });
        match self.config.mode {
            Mode::Strict => Err(halt),
            Mode::Play => Ok(Some(halt)),
        }
    }

    fn halt(&self, reason: Reason) -> Halt {
        let p = self
            .run
            .placement
            .and_then(|id| self.placements.get(id as usize));
        let script = self
            .program
            .scripts
            .get(self.run.ctx as usize)
            .map_or(String::new(), |s| s.name.clone());
        Halt {
            placement: p.map(|p| p.handle),
            placement_name: p.map_or("(no placement)".to_owned(), |p| p.name.clone()),
            script,
            position: self.run.at,
            op: self.run.at_op.and_then(|o| self.program.class(o)),
            reason,
        }
    }

    fn halt_outside(&self, reason: Reason) -> Halt {
        Halt {
            placement: None,
            placement_name: "(no placement)".to_owned(),
            script: String::new(),
            position: 0,
            op: None,
            reason,
        }
    }

    // ---- the loop ----

    fn execute(&mut self, host: &mut dyn Host) -> Result<(), Fault> {
        let arc = Arc::clone(&self.program);
        let program = &*arc;
        loop {
            let Some(script) = program.scripts.get(self.run.ctx as usize) else {
                return Ok(());
            };
            let Some(&op) = script.ops.get(self.run.pc as usize) else {
                return Ok(());
            };
            self.run.ops += 1;
            self.executed += 1;
            if self.run.ops > self.config.budget {
                return Err(Fault::Budget);
            }
            self.run.at = self.run.pc;
            self.run.at_op = Some(op);
            if let Some((cap, ops)) = self.trace.as_mut()
                && ops.len() < *cap
            {
                ops.push((self.run.ctx, self.run.pc));
            }
            self.run.pc += 1;
            match self.exec(program, op, host) {
                Ok(()) => {}
                Err(Fault::Nothing) => {
                    // A path through nothing: a branch op skips its block,
                    // any other did nothing.
                    if program.class(op).is_some_and(Class::opens_block) {
                        self.skip(program, op);
                    }
                }
                Err(f) => return Err(f),
            }
            if self.run.pc == END && self.run.blocks.is_empty() {
                return Ok(());
            }
            if let Some(stop) = self.run.stop
                && self.run.calls.is_empty()
                && self.run.pc >= stop
            {
                // A stretch's end: every block it opened has closed, unless
                // a skip carried the counter past it (a stretch cut through
                // a statement).
                self.close(program)?;
                if self
                    .run
                    .blocks
                    .iter()
                    .any(|b| b.ctx == self.run.ctx && b.kind != BlockKind::Root)
                {
                    return unsupported("a stretch of a tick ended inside a block it opened");
                }
                return Ok(());
            }
        }
    }

    fn skip(&mut self, program: &Program, op: OpId) {
        self.run.pc = self.run.pc.saturating_add(program.branch(op));
    }

    fn push(&mut self, program: &Program, op: OpId, kind: BlockKind) {
        self.run.blocks.push(Block {
            ctx: self.run.ctx,
            start: self.run.pc,
            len: program.branch(op),
            op,
            kind,
        });
    }

    /// Pops every entry of the current list the counter has reached the end
    /// of, newest first, running each end rule.
    fn close(&mut self, program: &Program) -> Result<(), Fault> {
        while let Some(&b) = self.run.blocks.last() {
            if b.ctx != self.run.ctx || b.start.saturating_add(b.len) > self.run.pc {
                break;
            }
            self.run.blocks.pop();
            self.end_rule(program, b)?;
        }
        Ok(())
    }

    fn shutdown_position(&self, program: &Program) -> Option<u32> {
        let id = self.run.placement?;
        let p = self.placements.get(id as usize)?;
        if !p.shutdown {
            return None;
        }
        program.scripts.get(p.script as usize)?.shutdown
    }

    fn end_rule(&mut self, program: &Program, b: Block) -> Result<(), Fault> {
        if let BlockKind::Receiver(saved) = b.kind {
            self.run.receiver = saved;
            return Ok(());
        }
        match &program.ops[b.op as usize] {
            Ins::PreScript => {
                if b.start + b.len == self.run.pc {
                    if let Some(at) = self.shutdown_position(program) {
                        self.run.pc = at;
                    } else if let Some(at) = self
                        .run
                        .placement
                        .and_then(|id| self.placements.get(id as usize))
                        .and_then(|p| p.behaviour)
                    {
                        self.run.pc = at;
                    }
                }
            }
            Ins::Behaviour { .. } => {
                self.run.pc = self.shutdown_position(program).unwrap_or(END);
            }
            Ins::ShutDown => {
                if let Some(id) = self.run.placement
                    && let Some(p) = self.placements.get_mut(id as usize)
                {
                    p.shutdown = false;
                    p.started = false;
                }
                self.run.pc = END;
            }
            Ins::UseMacro { .. } => {
                if let Some(call) = self.run.calls.pop() {
                    self.close_call(call.def);
                    self.run.frame = call.caller;
                }
            }
            Ins::Define(_) => self.ret(program)?,
            _ => {}
        }
        Ok(())
    }

    /// A macro body's end: back to the caller, right after its INTERFACE.
    fn ret(&mut self, program: &Program) -> Result<(), Fault> {
        let Some(&top) = self.run.blocks.last() else {
            return unsupported("a macro body ended with no call open");
        };
        if top.kind == BlockKind::Root {
            self.run.blocks.pop();
            if let Some(call) = self.run.calls.pop() {
                if let Some(c) = self.capture.as_mut()
                    && c.def == call.def
                {
                    let names = c.names.clone();
                    let values = names
                        .iter()
                        .map(|n| {
                            let cell = (*n).and_then(|n| self.frames.get(&call.def)?.get(&n))?;
                            Some(self.cells[*cell as usize].value)
                        })
                        .collect();
                    if let Some(c) = self.capture.as_mut() {
                        c.values = values;
                    }
                }
                self.close_call(call.def);
            }
            self.run.pc = END;
            self.run.ctx = u32::MAX;
            return Ok(());
        }
        if !matches!(program.ops[top.op as usize], Ins::UseMacro { .. }) {
            return unsupported("a macro body ended inside something other than its call");
        }
        self.run.ctx = top.ctx;
        let iface = program
            .scripts
            .get(top.ctx as usize)
            .and_then(|s| s.ops.get(top.start as usize))
            .map_or(0, |&o| program.branch(o));
        self.run.pc = top.start + iface + 1;
        let Some(call) = self.run.calls.last_mut() else {
            return unsupported("a macro body ended with no call open");
        };
        call.returned = true;
        self.run.frame = call.caller;
        Ok(())
    }

    /// Has every call of each macro named `name` (as its definition is
    /// displayed, spaces at the ends aside; a name two files define, both)
    /// read as its use block closes,
    /// before its frame goes back to its defaults: each variable as the
    /// call left it, a structure's fields and a set's members with it
    /// ([`Vm::watched_calls`]). Nothing the scripts see changes. False for a name
    /// no definition has.
    pub fn watch_call(&mut self, name: &str) -> bool {
        let want = name.trim();
        let defs: Vec<DefId> = self
            .program
            .defs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.kind == crate::DefKind::Macro && d.display.trim() == want)
            .map(|(i, _)| i as DefId)
            .collect();
        for &d in &defs {
            self.watched.insert(d);
        }
        !defs.is_empty()
    }

    /// The watched calls' reads ([`Vm::watch_call`]), oldest first, the
    /// last [`CALLS_KEPT`] at most.
    pub fn watched_calls(&self) -> impl Iterator<Item = &CallRecord> {
        self.watched_calls.iter()
    }

    /// How many definitions [`Vm::watch_call`] has watched.
    pub fn watching(&self) -> usize {
        self.watched.len()
    }

    /// Steps begun since the VM was made.
    pub fn steps(&self) -> u64 {
        self.steps
    }

    fn record_call(&mut self, def: DefId) {
        let mut vars: Vec<(String, Recorded)> = self
            .frames
            .get(&def)
            .map(|f| f.iter().map(|(&n, &c)| (n, c)).collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .map(|(n, c)| {
                let v = self.cells[c as usize].value;
                let r = match self.peek(v) {
                    Value::Struct(_) => Recorded::Fields(
                        self.fields(v)
                            .into_iter()
                            .map(|(k, x)| (k.to_owned(), self.peek(x)))
                            .collect(),
                    ),
                    Value::Set(_) => {
                        Recorded::Members(self.set(v).map(<[Value]>::to_vec).unwrap_or_default())
                    }
                    other => Recorded::Value(other),
                };
                (self.program.sym(n).to_owned(), r)
            })
            .collect();
        vars.sort_by(|a, b| a.0.cmp(&b.0));
        if self.watched_calls.len() == CALLS_KEPT {
            self.watched_calls.pop_front();
        }
        self.watched_calls.push_back(CallRecord {
            def: self.program.defs[def as usize].display.trim().to_owned(),
            placement: self.my_handle(),
            step: self.steps,
            vars,
        });
    }

    /// The use block closed: the callee's frame back to defaults, no longer
    /// busy.
    fn close_call(&mut self, def: DefId) {
        self.busy.remove(&def);
        if self.watched.contains(&def) {
            self.record_call(def);
        }
        let cells: Vec<u32> = self
            .frames
            .get(&def)
            .map(|f| f.values().copied().collect())
            .unwrap_or_default();
        for c in cells {
            self.reset_cell(c, 0);
        }
    }

    /// Asks the host to answer a call of `def`, one of [`Config::answered`]'s:
    /// its INTERFACE's parameters in order, each as the call's binding left
    /// it in the frame (one the call left out reads 0, nothing or an empty
    /// set, as it would in the body), read as a value is.
    fn answer_call(&mut self, program: &Program, def: DefId, host: &mut dyn Host) -> bool {
        let params = interface_params(program, def);
        let mut args: Vec<(&str, Value)> = Vec::with_capacity(params.len());
        for p in params {
            let v = match self.frame_cell(def, p.name, p.decl) {
                Ok(c) => self.cells[c as usize].value,
                Err(_) => Value::Null,
            };
            args.push((program.sym(p.name), self.deref(v)));
        }
        host.answer(&program.defs[def as usize].display, &args)
    }

    /// Enters `def`'s body: its frame current, its INTERFACE skipped.
    fn enter(&mut self, program: &Program, def: DefId) -> Result<(), Fault> {
        let Some(d) = program.defs.get(def as usize) else {
            return unsupported("a call to no definition");
        };
        let Some((sid, pos)) = d.placed else {
            return unsupported(format!("a call to {:?}, which sits in no list", d.display));
        };
        self.run.ctx = sid;
        self.run.frame = Some(def);
        self.run.pc = pos + 1;
        self.run.blocks.push(Block {
            ctx: sid,
            start: pos + 1,
            len: program.branch(d.op),
            op: d.op,
            kind: BlockKind::Plain,
        });
        if let Some(&iface) = program.scripts[sid as usize].ops.get(self.run.pc as usize)
            && program.ops[iface as usize] == Ins::Interface
        {
            self.run.pc += program.branch(iface) + 1;
        }
        Ok(())
    }

    fn placement_mut(&mut self) -> Option<&mut Placement> {
        let id = self.run.placement?;
        self.placements.get_mut(id as usize)
    }

    fn exec(&mut self, program: &Program, op: OpId, host: &mut dyn Host) -> Result<(), Fault> {
        match &program.ops[op as usize] {
            Ins::PreScript => self.push(program, op, BlockKind::Plain),
            Ins::StartUp => {
                let first = program
                    .scripts
                    .get(self.run.ctx as usize)
                    .and_then(|s| s.first_behaviour);
                match self.placement_mut() {
                    // Its declared locals join its list once this first
                    // tick is done ([`Vm::tick`]).
                    Some(p) if !p.started => {
                        p.started = true;
                        p.behaviour = first;
                    }
                    _ => self.skip(program, op),
                }
            }
            Ins::ShutDown => {
                if self.placement_mut().is_some_and(|p| p.shutdown) {
                    self.push(program, op, BlockKind::Plain);
                } else {
                    self.skip(program, op);
                }
            }
            Ins::Section | Ins::Define(_) => self.skip(program, op),
            Ins::Behaviour { .. } => self.push(program, op, BlockKind::Plain),
            Ins::Continue => self.close(program)?,
            Ins::Skip | Ins::End => {
                self.skip(program, op);
                self.close(program)?;
            }
            Ins::Loop => self.flow_loop(program)?,
            Ins::EnterMacro => {
                let Some(call) = self.run.calls.last().copied() else {
                    return unsupported("flow macro with no call open");
                };
                // A call the embedder answers skips the body: the counter
                // goes on into the use block's after-return code, as a
                // return would leave it (crate docs, Left to the host).
                if self.answered.contains(&call.def) && self.answer_call(program, call.def, host) {
                    if let Some(c) = self.run.calls.last_mut() {
                        c.returned = true;
                    }
                    return Ok(());
                }
                self.enter(program, call.def)?;
            }
            Ins::Interface | Ins::Variable { .. } => {}
            Ins::Parameter(p) => self.bind(program, *p, host)?,
            Ins::UseMacro { np, index } => self.use_macro(program, op, *np, *index, host)?,
            Ins::SetValue { lhs, rhs } => {
                let spot = self.path(program, *lhs, host)?;
                let v = self.rhs(program, *rhs, host, 0)?;
                self.write(spot, v, host)?;
            }
            Ins::SetReference { lhs, rhs, index } => {
                let spot = self.path(program, *lhs, host)?;
                let v = self.rhs_ref(program, *rhs, *index, host)?;
                let v = self.typed(program, *rhs, v);
                self.write(spot, v, host)?;
            }
            Ins::Inc { lhs } | Ins::Dec { lhs } => {
                let up = matches!(program.ops[op as usize], Ins::Inc { .. });
                let spot = self.path(program, *lhs, host)?;
                let v = match self.read(spot, host)? {
                    Value::Int(i) => Value::Int(if up {
                        i.wrapping_add(1)
                    } else {
                        i.wrapping_sub(1)
                    }),
                    Value::Float(f) => Value::Float(if up { f + 1.0 } else { f - 1.0 }),
                    Value::Double(d) => Value::Double(if up { d + 1.0 } else { d - 1.0 }),
                    Value::Null => return Err(Fault::Nothing),
                    other => return unsupported(format!("inc or dec of {other:?}")),
                };
                self.write(spot, v, host)?;
            }
            Ins::Reset { np } => {
                let spot = self.path(program, *np, host)?;
                self.reset(spot, host)?;
            }
            Ins::CheckValue { lhs, relation, rhs } => {
                // A left side through `undefined` leaves the walk no object
                // to compare, so the check skips as one through nothing does
                // (crate docs, Checks and flows).
                if lhs.is_some_and(|o| starts_at_undefined(program, o)) {
                    return Err(Fault::Nothing);
                }
                let l = self
                    .path(program, *lhs, host)
                    .and_then(|s| self.read(s, host));
                let l = match l {
                    Ok(v) => self.deref_with(v, host)?,
                    Err(Fault::Nothing) => return Err(Fault::Nothing),
                    Err(f) => return Err(f),
                };
                // As a path element the check reads what its left side read.
                self.op_state.entry(op).or_default().cached = Some(l);
                let r = self.rhs(program, *rhs, host, 0)?;
                if compare(*relation, l, r) != Some(true) {
                    self.skip(program, op);
                }
            }
            Ins::CheckReference {
                lhs,
                relation,
                rhs,
                index,
            } => {
                let spot = self.path(program, *lhs, host)?;
                let l = self.read_ref(spot, host)?;
                let r = self.rhs_ref(program, *rhs, *index, host)?;
                self.op_state.entry(op).or_default().cached = Some(l);
                let holds = match relation {
                    1 => self.same(l, r),
                    5 => !self.same(l, r),
                    _ => false,
                };
                if !holds {
                    self.skip(program, op);
                }
            }
            Ins::CheckMembership { lhs, code, rhs } => {
                let spot = self.path(program, *lhs, host)?;
                // `undefined` holds no set: a check of it skips.
                if spot == Spot::Undefined {
                    return Err(Fault::Nothing);
                }
                let set = self.read(spot, host)?;
                let Value::Set(s) = self.materialize(set) else {
                    return if set == Value::Null {
                        Err(Fault::Nothing)
                    } else {
                        unsupported(format!("membership of {set:?}"))
                    };
                };
                // As a path element the check reads the set its left side
                // read, as a value check does (openspec AS.57: 214's tool
                // spawner asks the next check of its bomb's clones so).
                self.op_state.entry(op).or_default().cached = Some(Value::Set(s));
                self.note_held(s);
                let r = self.rhs_ref(program, *rhs, None, host)?;
                self.materialize(r);
                if !self.membership(s, r, *code) {
                    self.skip(program, op);
                }
            }
            Ins::ChangeMembership { lhs, code, rhs } => {
                let spot = self.path(program, *lhs, host)?;
                // Into `undefined` the change goes nowhere, as its writes do.
                if spot == Spot::Undefined {
                    return Err(Fault::Nothing);
                }
                let set = self.read(spot, host)?;
                let Value::Set(s) = self.materialize(set) else {
                    return if set == Value::Null {
                        Err(Fault::Nothing)
                    } else {
                        unsupported(format!("set combine into {set:?}"))
                    };
                };
                let r = self.rhs_ref(program, *rhs, None, host)?;
                self.combine(s, r, *code)?;
            }
            Ins::LoopValue { rhs } => {
                let n = self.rhs(program, *rhs, host, 0)?;
                let Some(n) = n.as_i32() else {
                    return unsupported(format!("loop count {n:?}"));
                };
                if n <= 0 {
                    self.skip(program, op);
                } else {
                    let st = self.op_state.entry(op).or_default();
                    st.index = 0;
                    st.count = n;
                    self.push(program, op, BlockKind::Plain);
                }
            }
            Ins::ForEach { lhs, dir, rhs } => self.for_each(program, op, *lhs, *dir, *rhs, host)?,
            Ins::FindSubSet { lhs, relation, rhs } => {
                if self.find_subset(program, op, *lhs, *relation, *rhs, host)? {
                    self.push(program, op, BlockKind::Plain);
                } else {
                    self.skip(program, op);
                }
            }
            Ins::SetBehavior { np, index } => self.set_behavior(program, *np, *index, host)?,
            Ins::FindVariable {
                name,
                decl,
                filter,
                owner,
                index,
                skip,
            } => {
                if self.find_variable(*name, *decl, *filter, *owner, *index, *skip, op, host)? {
                    self.push(program, op, BlockKind::Plain);
                } else {
                    self.skip(program, op);
                }
            }
            Ins::World { operands, words } => self.world(program, op, operands, words, host)?,
        }
        Ok(())
    }

    /// `find variable`: whether its block runs. The variable is the op's
    /// result as a path element.
    #[allow(clippy::too_many_arguments)]
    fn find_variable(
        &mut self,
        name: Sym,
        decl: Decl,
        filter: u32,
        owner: Option<OperandId>,
        index: Option<OperandId>,
        skip: Option<OperandId>,
        op: OpId,
        host: &mut dyn Host,
    ) -> Result<bool, Fault> {
        if skip.is_some() {
            return unsupported("find variable with a skip operand");
        }
        let program = Arc::clone(&self.program);
        let owner = match self.rhs_ref(&program, owner, index, host) {
            Ok(v) => v,
            Err(Fault::Nothing) => return Ok(false),
            Err(f) => return Err(f),
        };
        let owner = self.materialize(owner);
        let owner = self.canon(owner);
        if owner == Value::Null {
            return Ok(false);
        }
        // A clone this turn spawned joins the VM at the turn's end; a find on
        // it before then adopts what the host has spawned now, in the order
        // the turn's end would, so it finds the clone's declared locals (the
        // portal manager sets its death actor's `dying actor` so, the op
        // after the spawn). Outside a step's walk the embedder adopts, or
        // asks the VM to as the walk does (`Vm::set_adopt_in_calls`).
        if (self.walking || self.adopt_in_calls)
            && let Value::Entity(h) = owner
            && !self.handles.contains_key(&h)
        {
            self.adopt(&program, host);
        }
        if let Value::Entity(h) = owner
            && let Some(&pid) = self.handles.get(&h)
        {
            // A variable on one off the list (openspec AV.1).
            self.note_reach(h, How::Found);
            let cell = self.find_local(pid, name, decl, filter, host)?;
            let st = self.op_state.entry(op).or_default();
            st.cached = cell.map(Value::Cell);
            return Ok(cell.is_some());
        }
        let key = (recv(owner), name, decl);
        // A placement of a loaded file with no script (a breakable) has its
        // tags from the start too, as a running placement's are its locals:
        // the loot system's init reads each breakable's `archetype ref`.
        let file_obj = match owner {
            Value::Entity(h) => self.named.get(&h).copied(),
            Value::Object(o) => Some(o),
            _ => None,
        };
        if !self.found.contains_key(&key)
            && filter <= 3
            && let Some(obj) = file_obj
            && self.tag(obj, name, decl).is_some()
        {
            let c = self.tag_cell(obj, name, decl, host)?;
            self.found.insert(key, c);
        }
        let cell = match (filter, self.found.get(&key).copied()) {
            (0 | 1, found) => found,
            (2, Some(c)) => Some(c),
            (2, None) => {
                let c = self.new_cell(decl, None, 0)?;
                self.found.insert(key, c);
                Some(c)
            }
            (3, found) => {
                self.found.remove(&key);
                found
            }
            (f, _) => return unsupported(format!("find variable filter {f}")),
        };
        let st = self.op_state.entry(op).or_default();
        st.cached = cell.map(Value::Cell);
        Ok(cell.is_some())
    }

    fn flow_loop(&mut self, program: &Program) -> Result<(), Fault> {
        let Some(&b) = self.run.blocks.last() else {
            return unsupported("flow with no block open");
        };
        self.run.pc = b.start;
        let past = b.start.saturating_add(b.len);
        match &program.ops[b.op as usize] {
            Ins::LoopValue { .. } => {
                let st = self.op_state.entry(b.op).or_default();
                st.index += 1;
                if st.index >= st.count {
                    self.run.pc = past;
                }
            }
            Ins::ForEach { dir, .. } => {
                let st = self.op_state.entry(b.op).or_default();
                let done = if *dir == 1 {
                    st.index -= 1;
                    st.index < 0
                } else {
                    st.index += 1;
                    st.index as usize >= st.items.len()
                };
                if done {
                    self.run.pc = past;
                }
            }
            _ => {}
        }
        self.close(program)
    }

    fn use_macro(
        &mut self,
        program: &Program,
        op: OpId,
        np: Option<OperandId>,
        index: Option<OperandId>,
        host: &mut dyn Host,
    ) -> Result<(), Fault> {
        let target = match self.rhs_ref(program, np, index, host) {
            Ok(v) => v,
            Err(Fault::Nothing) => Value::Null,
            Err(f) => return Err(f),
        };
        let def = match target {
            Value::Object(o) => program.def_of(o).and_then(|d| program.resolve(d)),
            _ => None,
        };
        let Some(def) = def.filter(|d| program.defs[*d as usize].kind != DefKind::Structure) else {
            let what = match target {
                Value::Object(o) => match program.def_of(o) {
                    Some(d) => format!(
                        "{:?}, a stub no list defines,",
                        program.defs[d as usize].display
                    ),
                    None => format!("{:?}", program.name_of(o).unwrap_or("an object")),
                },
                other => format!("{other:?}"),
            };
            self.note(format!("use macro: {what} names no macro; block skipped"));
            self.skip(program, op);
            return Ok(());
        };
        if !self.busy.insert(def) {
            self.note(format!(
                "use macro: {:?} is running; block skipped",
                program.defs[def as usize].display
            ));
            self.skip(program, op);
            return Ok(());
        }
        self.run.calls.push(Call {
            def,
            caller: self.run.frame,
            returned: false,
        });
        *self.calls.entry(def).or_default() += 1;
        *self
            .call_sites
            .entry((self.run.ctx, self.run.at))
            .or_default() += 1;
        self.push(program, op, BlockKind::Plain);
        Ok(())
    }

    /// A call's parameter: its right side in the caller's context, into the
    /// callee's frame. While it's read, `its` is the parameter itself, its
    /// variable as the frame holds it (crate docs, Macros), so `:= its`
    /// leaves the variable as it was, whatever a `find subset` left `its`
    /// at (openspec AG.171).
    fn bind(&mut self, program: &Program, p: Param, host: &mut dyn Host) -> Result<(), Fault> {
        let Some(call) = self.run.calls.last().copied() else {
            // Binding into no definition, it binds nothing (crate docs,
            // Macros; openspec AS.34: level 212's definition holds one).
            if p.def.is_none() {
                return Ok(());
            }
            return unsupported("a parameter outside a call");
        };
        let name = param_name(program, &self.frames, call.def, &p);
        let cell = self.frame_cell(call.def, name, p.decl)?;
        let Some(rhs) = p.rhs else {
            return Ok(());
        };
        let saved_its = self.run.its;
        self.run.its = self.cells[cell as usize].value;
        let bound = self.bind_cell(program, p, cell, rhs, host);
        self.run.its = saved_its;
        bound
    }

    /// [`Vm::bind`]'s write: `rhs` into the frame's `cell`.
    fn bind_cell(
        &mut self,
        program: &Program,
        p: Param,
        cell: u32,
        rhs: OperandId,
        host: &mut dyn Host,
    ) -> Result<(), Fault> {
        let kind = self.cells[cell as usize].kind;
        match kind {
            CellKind::Set => {
                let v = self.rhs_ref(program, Some(rhs), None, host)?;
                let Value::Set(dst) = self.cells[cell as usize].value else {
                    return unsupported("a set parameter with no set");
                };
                self.combine(dst, v, p.combine)?;
            }
            CellKind::Value => {
                let v = self.rhs(program, Some(rhs), host, 0)?;
                self.reset_cell(cell, 0);
                self.write_cell(cell, v, 0);
            }
            _ => {
                let v = self.rhs_ref(program, Some(rhs), p.index, host)?;
                self.reset_cell(cell, 0);
                self.write_cell(cell, v, 0);
            }
        }
        Ok(())
    }

    fn set_behavior(
        &mut self,
        program: &Program,
        np: Option<OperandId>,
        index: Option<OperandId>,
        host: &mut dyn Host,
    ) -> Result<(), Fault> {
        let target = self.rhs_ref(program, np, index, host)?;
        let Value::Object(o) = target else {
            return unsupported(format!("set behavior to {target:?}"));
        };
        let name = match program.op_of(o).map(|op| &program.ops[op as usize]) {
            Some(Ins::Behaviour { name }) => *name,
            _ => return unsupported("set behavior to something that isn't a behaviour"),
        };
        let Some(id) = self.run.placement else {
            return unsupported("set behavior outside a placement");
        };
        let script = self.placements[id as usize].script;
        match program.scripts[script as usize].behaviours.get(&name) {
            Some(&pos) => self.placements[id as usize].behaviour = Some(pos),
            None => self.note(format!(
                "set behavior: {:?} isn't in this placement's script",
                program.sym(name)
            )),
        }
        Ok(())
    }

    fn for_each(
        &mut self,
        program: &Program,
        op: OpId,
        lhs: Option<OperandId>,
        dir: u32,
        rhs: Option<OperandId>,
        host: &mut dyn Host,
    ) -> Result<(), Fault> {
        let spot = self.path(program, lhs, host)?;
        // `undefined` holds no set: it skips as an empty set does (openspec
        // AS.28: the spike floors' controller walks it).
        if spot == Spot::Undefined {
            return Err(Fault::Nothing);
        }
        let set = self.read(spot, host)?;
        let Value::Set(s) = self.materialize(set) else {
            return if set == Value::Null {
                Err(Fault::Nothing)
            } else {
                unsupported(format!("for each over {set:?}"))
            };
        };
        self.note_held(s);
        let elems = self.sets[s as usize].elems.clone();
        if elems.is_empty() {
            self.skip(program, op);
            return Ok(());
        }
        let offset = match rhs {
            Some(_) => self.rhs(program, rhs, host, 0)?.as_i32().unwrap_or(0),
            None => 0,
        };
        let n = elems.len();
        let k = offset.rem_euclid(n as i32) as usize;
        let mut items: Vec<Value> = elems[k..].iter().chain(&elems[..k]).copied().collect();
        if dir == 2 {
            // The original orders by generator keys; the order itself isn't
            // modelled yet, only that every member comes once.
            for i in (1..items.len()).rev() {
                let j = host.draw() as usize % (i + 1);
                items.swap(i, j);
            }
        }
        let st = self.op_state.entry(op).or_default();
        st.index = if dir == 1 { n as i32 - 1 } else { 0 };
        st.items = items;
        self.push(program, op, BlockKind::Plain);
        Ok(())
    }

    /// `find subset`: whether any member matched.
    fn find_subset(
        &mut self,
        program: &Program,
        op: OpId,
        lhs: Option<OperandId>,
        relation: u32,
        rhs: Option<OperandId>,
        host: &mut dyn Host,
    ) -> Result<bool, Fault> {
        let Some(Operand::Path { elems, other, .. }) =
            lhs.and_then(|l| program.operands.get(l as usize))
        else {
            return unsupported("find subset without a path");
        };
        let Some(slot) = elems.iter().position(|e| *e == Elem::Null) else {
            return unsupported("find subset's path has no empty slot");
        };
        let set = self.walk(program, &elems[..slot], host)?;
        // `undefined` holds no set: nothing matches (AH.19: the enemy
        // system's way round obstacles searches it).
        if set == Spot::Undefined {
            return Err(Fault::Nothing);
        }
        let set = self.read(set, host)?;
        let Value::Set(s) = self.materialize(set) else {
            return if set == Value::Null {
                Err(Fault::Nothing)
            } else {
                unsupported(format!("find subset over {set:?}"))
            };
        };
        self.note_held(s);
        let names_its = rhs.is_some_and(|r| reads_its(program, r));
        let me = self.run.receiver_placement(&self.placements);
        let members = self.sets[s as usize].elems.clone();
        let saved_its = self.run.its;
        let mut once = None;
        let mut hits: Vec<(f32, usize, Value)> = Vec::new();
        for (i, &m) in members.iter().enumerate() {
            if Some(m) == me {
                continue;
            }
            self.run.its = m;
            let mut spot = Spot::Const(m);
            let mut ok = true;
            // The path's other point, what a measurement on it is taken
            // from, read with this member under test.
            let saved_other = self.run.other_point;
            if other.is_some() {
                match self.rhs_ref(program, *other, None, host) {
                    Ok(p) => self.run.other_point = Some(p),
                    Err(Fault::Nothing) => ok = false,
                    Err(f) => {
                        self.run.its = saved_its;
                        return Err(f);
                    }
                }
            }
            for &e in &elems[slot + 1..] {
                if !ok {
                    break;
                }
                match self.next_spot(program, spot, e, host) {
                    Ok(next) => spot = next,
                    Err(Fault::Nothing) => {
                        ok = false;
                        break;
                    }
                    Err(f) => {
                        self.run.its = saved_its;
                        self.run.other_point = saved_other;
                        return Err(f);
                    }
                }
            }
            self.run.other_point = saved_other;
            if !ok {
                continue;
            }
            let v = match self.read(spot, host).and_then(|v| self.deref_with(v, host)) {
                Ok(v) => v,
                Err(Fault::Nothing) => continue,
                Err(f) => {
                    self.run.its = saved_its;
                    return Err(f);
                }
            };
            let r = match (names_its, once) {
                (false, Some(r)) => r,
                _ => {
                    let r = self.rhs(program, rhs, host, 0)?;
                    once = Some(r);
                    r
                }
            };
            if compare(relation, v, r) == Some(true) {
                hits.push((v.as_f32().unwrap_or(0.0), i, m));
            }
        }
        self.run.its = saved_its;
        hits.sort_by(|a, b| {
            a.0.partial_cmp(&b.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.cmp(&b.1))
        });
        let st_set = self.op_state.get(&op).and_then(|s| s.set);
        let set = match st_set {
            Some(s) => s,
            None => {
                self.sets.push(SetObj::default());
                let s = (self.sets.len() - 1) as u32;
                self.query_sets.insert(s);
                s
            }
        };
        self.sets[set as usize].elems = hits.iter().map(|h| h.2).collect();
        let st = self.op_state.entry(op).or_default();
        st.set = Some(set);
        st.cached = Some(Value::Set(set));
        Ok(!hits.is_empty())
    }

    fn world(
        &mut self,
        program: &Program,
        op: OpId,
        operands: &[(&'static str, Option<OperandId>)],
        words: &[(&'static str, u32)],
        host: &mut dyn Host,
    ) -> Result<(), Fault> {
        let class = program.class(op).unwrap_or(Class::Remove);
        if class == Class::SlideValue {
            return self.begin_slide(program, op, operands, host);
        }
        let mut read = Vec::with_capacity(operands.len());
        for &(name, o) in operands {
            let v = match o {
                None => None,
                // An empty stack with no literal names nothing: the op does
                // without it (a structure's clone needs no place).
                Some(id)
                    if matches!(
                        program.operands.get(id as usize),
                        Some(Operand::Path { elems, literal: None, .. }) if elems.is_empty()
                    ) =>
                {
                    None
                }
                Some(id) => Some(match program.operands.get(id as usize) {
                    Some(Operand::Path {
                        class: StackClass::RhsValue,
                        ..
                    })
                    | Some(Operand::Expr { .. }) => self.rhs(program, o, host, 0)?,
                    _ => self.rhs_ref(program, o, None, host)?,
                }),
            };
            read.push((name, v));
        }
        match class {
            // Each object a set names goes to the host on its own; a
            // placement already taken off doesn't go again.
            Class::Remove | Class::StopSequence => {
                let Some((name, Some(v))) = read.first().copied() else {
                    return Ok(());
                };
                let targets = self.targets(v);
                for t in targets {
                    if class == Class::Remove && !self.take_off(t) {
                        continue;
                    }
                    // A slider is the VM's own: stopped, its place stays
                    // where it stands.
                    if let Value::Slider(id) = t {
                        if class == Class::StopSequence {
                            self.stop_slider(id);
                        }
                        continue;
                    }
                    let call = OpCall {
                        placement: self.my_handle(),
                        receiver: self.run.receiver,
                        class,
                        operands: vec![(name, Some(t))],
                        words: words.to_vec(),
                        sets: Vec::new(),
                    };
                    match host.op(&call) {
                        Ok(_) | Err(HostFault::Nothing) => {}
                        Err(HostFault::Unmodelled) => return Err(Fault::Op(class)),
                    }
                }
                return Ok(());
            }
            // A clone of the VM's own: a structure or a set is copied here,
            // and the block runs with the copy as its receiver.
            Class::Spawn => {
                let template = read.first().and_then(|(_, v)| *v).map(|v| self.peek(v));
                let copy = match template {
                    Some(Value::Struct(s)) => Some(Value::Struct(self.clone_struct(s, 0)?)),
                    Some(Value::Set(s)) => Some(Value::Set(self.clone_set(s, 0)?)),
                    _ => None,
                };
                if let Some(c) = copy {
                    self.op_state.entry(op).or_default().cached = Some(c);
                    let saved = self.run.receiver;
                    self.push(program, op, BlockKind::Receiver(saved));
                    self.run.receiver = c;
                    return Ok(());
                }
            }
            Class::Control => {
                // A placement taken off can't be told again.
                if let Some((_, Some(Value::Entity(h)))) = read.first()
                    && self
                        .handles
                        .get(h)
                        .is_some_and(|&id| self.placements[id as usize].removed)
                {
                    self.skip(program, op);
                    return Ok(());
                }
                // One off the list told (openspec AV.1).
                let told = match read.first() {
                    Some((_, Some(Value::Entity(h)))) => Some(*h),
                    Some((_, Some(Value::Object(o)))) => self.objects.get(o).copied(),
                    _ => None,
                };
                if let Some(h) = told {
                    self.note_reach(h, How::Told);
                }
            }
            _ => {}
        }
        let sets = read
            .iter()
            .filter_map(|&(name, v)| match self.peek(v?) {
                Value::Set(s) => Some((name, self.targets(Value::Set(s)))),
                _ => None,
            })
            .collect();
        let call = OpCall {
            placement: self.my_handle(),
            receiver: self.run.receiver,
            class,
            operands: read,
            words: words.to_vec(),
            sets,
        };
        let answer = match host.op(&call) {
            Ok(a) => a,
            Err(HostFault::Nothing) => return Err(Fault::Nothing),
            Err(HostFault::Unmodelled) => return Err(Fault::Op(class)),
        };
        let branch = class.opens_block();
        // Whose clone it is, for one added inert (openspec AV.1).
        if class == Class::Spawn
            && let Answer::Run {
                result: Some(Value::Entity(clone)),
                ..
            } = answer
            && !self.handles.contains_key(&clone)
        {
            self.spawned_by.insert(clone, self.my_handle());
        }
        match answer {
            Answer::Run { receiver, result } => {
                if let Some(r) = result {
                    self.op_state.entry(op).or_default().cached = Some(r);
                }
                if branch {
                    match receiver {
                        Some(r) => {
                            let saved = self.run.receiver;
                            self.push(program, op, BlockKind::Receiver(saved));
                            self.run.receiver = r;
                        }
                        None => self.push(program, op, BlockKind::Plain),
                    }
                }
            }
            Answer::Done | Answer::Skip => {
                // A start that started nothing reads as nothing after, not
                // as the last one it started (crate docs, Left to the host).
                if class == Class::StartSequence
                    && let Some(st) = self.op_state.get_mut(&op)
                {
                    st.cached = None;
                }
                if branch {
                    self.skip(program, op);
                }
            }
            Answer::Found(found) => {
                if found.is_empty() {
                    if branch {
                        self.skip(program, op);
                    }
                } else {
                    self.sets.push(SetObj {
                        elems: found,
                        elem: None,
                        next: 0,
                    });
                    let set = (self.sets.len() - 1) as u32;
                    self.query_sets.insert(set);
                    self.op_state.entry(op).or_default().cached = Some(Value::Set(set));
                    if branch {
                        self.push(program, op, BlockKind::Plain);
                    }
                }
            }
        }
        Ok(())
    }

    /// The tag `name` `obj`'s file gives it, when its declaration holds
    /// what `decl`'s container does.
    fn tag(&self, obj: Obj, name: Sym, decl: Decl) -> Option<Tag> {
        self.program
            .tags
            .get(&obj)?
            .iter()
            .find(|t| t.name == name)
            .copied()
            .filter(|t| cell_kind(t.decl.container) == cell_kind(decl.container))
    }

    /// A new cell holding the tag `name` `obj`'s file gives it ([`Vm::tag`]).
    fn tag_cell(
        &mut self,
        obj: Obj,
        name: Sym,
        decl: Decl,
        host: &mut dyn Host,
    ) -> Result<u32, Fault> {
        let Some(tag) = self.tag(obj, name, decl) else {
            return unsupported("no such tag");
        };
        let value = match tag.value {
            None => Value::Int(0),
            Some(o) => match tag_value(&self.program, o) {
                Some(v) => v,
                // A reference tag names an object of its file (a
                // breakable's `archetype ref`, AH.20): that object.
                None => match tag_object(&self.program, o) {
                    Some(obj) => self.canon(Value::Object(obj)),
                    // A tag naming a file variable holds what that variable
                    // does: a set reference tag, the file's set itself
                    // (openspec AG.60: a Titan boulder's pebbles).
                    None => match tag_global(&self.program, o) {
                        Some(g) => {
                            let c = self.global_cell(g)?;
                            self.cells[c as usize].value
                        }
                        // A tag naming `null` holds nothing: a set
                        // reference to no set (the spike gate's `close_set`).
                        None if tag_names_nothing(&self.program, o) => Value::Null,
                        // A value of literals alone reads as it does on a
                        // right side, a roll drawn now (openspec AS.33:
                        // challenge 49's clocks' `random(30)`).
                        None if of_literals(&self.program, o, 0) => {
                            let program = Arc::clone(&self.program);
                            self.rhs(&program, Some(o), host, 0)?
                        }
                        None => return unsupported("a tag whose value reads a path"),
                    },
                },
            },
        };
        // A set reference tag naming one object holds a set of it alone
        // (openspec AH.28: the spike gate's `open_set`, the one placement
        // whose removal opens it, counted and checked as a set).
        let value = match (cell_kind(tag.decl.container), value) {
            (
                Some(CellKind::Set | CellKind::SetReference),
                v @ (Value::Entity(_) | Value::Object(_)),
            ) => {
                self.sets.push(SetObj {
                    elems: vec![v],
                    elem: None,
                    next: 0,
                });
                Value::Set((self.sets.len() - 1) as u32)
            }
            (_, v) => v,
        };
        let c = self.new_cell(decl, None, 0)?;
        self.write_cell(c, value, 0);
        Ok(c)
    }

    /// `find variable` on a placement the VM runs: among its locals, the
    /// ones its script declares made as they're first reached.
    fn find_local(
        &mut self,
        pid: PlacementId,
        name: Sym,
        decl: Decl,
        filter: u32,
        host: &mut dyn Host,
    ) -> Result<Option<u32>, Fault> {
        let p = &self.placements[pid as usize];
        let kind = cell_kind(decl.container);
        let mut existing = p
            .locals
            .get(&name)
            .copied()
            .filter(|&c| Some(self.cells[c as usize].kind) == kind)
            .or_else(|| {
                p.others
                    .iter()
                    .find(|(n, k, _)| *n == name && Some(*k) == kind)
                    .map(|(_, _, c)| *c)
            });
        // A tag its file gives the placement is one of its variables from
        // the start, holding the tag's value.
        let is_tag = p.obj.is_some_and(|o| self.tag(o, name, decl).is_some());
        if existing.is_none()
            && is_tag
            && let Some(obj) = p.obj
        {
            let c = self.tag_cell(obj, name, decl, host)?;
            self.keep_local(pid, name, c);
            existing = Some(c);
        }
        let p = &self.placements[pid as usize];
        // A structure type named through a stub is the structure it
        // resolves to.
        let same = |a: &Decl, b: &Decl| {
            let def = |c: Contents| match c {
                Contents::Def(d) => Contents::Def(self.program.resolve(d).unwrap_or(d)),
                other => other,
            };
            a.container == b.container && def(a.contents) == def(b.contents)
        };
        let declared = self
            .program
            .scripts
            .get(p.script as usize)
            .and_then(|s| s.declared.get(&name))
            .is_some_and(|d| same(d, &decl));
        // One its script doesn't declare (a tag, or made by another
        // script's find) sits on the placement itself, list or none: a
        // sleeper keeps those (AS.233) though its list went with its sleep.
        let on_it = p.slept_list
            && existing.is_some()
            && !self
                .program
                .scripts
                .get(p.script as usize)
                .is_some_and(|s| s.declared.contains_key(&name));
        let listed = p.listed || on_it;
        let make = |vm: &mut Self| -> Result<u32, Fault> {
            let c = vm.new_cell(decl, None, 0)?;
            vm.keep_local(pid, name, c);
            vm.placements[pid as usize].listed = true;
            Ok(c)
        };
        Ok(match filter {
            // Filter 0 asks the owner for its variable list, made if it has
            // none yet: a declared local is there before the placement's
            // own STARTUP has run (the portal manager's STARTUP finds the
            // portal control's `portal data` so, ticking before it).
            0 => {
                self.placements[pid as usize].listed = true;
                match existing {
                    Some(c) => Some(c),
                    None if declared => Some(make(self)?),
                    None => None,
                }
            }
            // Filter 1 finds in a list the owner already has: its tags from
            // the start, its declared locals once its STARTUP's tick is done
            // (AH.18: a Chompy's own STARTUP finds `communicate range` so
            // and gets its script's default, 10, as the live game holds it,
            // where its script declares the local).
            1 => match existing {
                Some(c) if listed || is_tag => Some(c),
                None if listed && declared => Some(make(self)?),
                _ => None,
            },
            2 => match existing {
                Some(c) => Some(c),
                None => Some(make(self)?),
            },
            3 => {
                let found = match existing {
                    Some(c) if listed => Some(c),
                    None if listed && declared => Some(make(self)?),
                    _ => None,
                };
                if let Some(c) = found {
                    let p = &mut self.placements[pid as usize];
                    p.others.retain(|(_, _, o)| *o != c);
                    if p.locals.get(&name) == Some(&c) {
                        p.locals.remove(&name);
                        // One of another container left by the name takes
                        // its key, so its script still reads it.
                        if let Some(k) = p.others.iter().position(|(n, _, _)| *n == name) {
                            let (_, _, o) = p.others.remove(k);
                            p.locals.insert(name, o);
                        }
                    }
                }
                found
            }
            f => return unsupported(format!("find variable filter {f}")),
        })
    }

    /// `slide value` (crate docs, Slides): its place eased from what it
    /// holds now to its target over its seconds by a slider of the pool,
    /// the op's result, its block run; with every slider running, a time
    /// that isn't over 0 or values that don't slide (not numbers, colours
    /// or screen positions alike), it lands on its target at once and
    /// skips its block, as the original does when its pool is full
    /// (aj-vm).
    fn begin_slide(
        &mut self,
        program: &Program,
        op: OpId,
        operands: &[(&'static str, Option<OperandId>)],
        host: &mut dyn Host,
    ) -> Result<(), Fault> {
        let operand = |name: &str| {
            operands
                .iter()
                .find(|(n, _)| *n == name)
                .and_then(|(_, o)| *o)
        };
        let to = self.rhs(program, operand("_RHS"), host, 0)?;
        let mut number = |vm: &mut Self, name: &str| match vm.rhs(program, operand(name), host, 0) {
            Ok(v) => Ok(v.as_f32().unwrap_or(0.0)),
            Err(Fault::Nothing) => Ok(0.0),
            Err(f) => Err(f),
        };
        let time = number(self, "_secondsRHS")?;
        let out = number(self, "_easeOutRHS")? * 0.02;
        let in_ = number(self, "_easeInRHS")? * 0.02;
        let spot = self.path(program, operand("_LHS"), host)?;
        let from = self.read(spot, host)?;
        let from = self.deref_with(from, host)?;
        let slides = time.is_finite()
            && time > 0.0
            && self.running < SLIDERS
            && between(from, to, 0.5).is_some()
            && !matches!(spot, Spot::Const(_) | Spot::Undefined);
        if !slides {
            self.write(spot, to, host)?;
            self.skip(program, op);
            return Ok(());
        }
        // A slide begun on a place one already runs on takes over from it.
        self.end_slides_on(spot);
        self.sliders.push(Slider {
            spot,
            placement: self.run.placement,
            ctx: self.run.ctx,
            receiver: self.run.receiver,
            from,
            to,
            time,
            out,
            in_,
            elapsed: 0.0,
            rate: 100.0,
            looping: false,
            ping_pong: false,
            ignores_time_scales: false,
            allow_restart: false,
            back: false,
            // Begun ahead of this frame's slides (a native call before
            // them), it belongs to the frame they're about to begin.
            begun: if self.slid {
                self.frame
            } else {
                self.frame + 1
            },
            running: true,
        });
        self.running += 1;
        let id = (self.sliders.len() - 1) as u32;
        self.live.push(id);
        self.slid_places
            .entry(slid_place(spot))
            .or_default()
            .push(id);
        self.op_state.entry(op).or_default().cached = Some(Value::Slider(id));
        self.push(program, op, BlockKind::Plain);
        Ok(())
    }

    /// Ends every running slide on `spot`: a script's own write to a place
    /// a slide is easing takes it over (AH.19's reading of AH.10's pushes:
    /// his hurt reaction writes his deceleration back to its default while
    /// the push's slide eases it, and the default holds).
    fn end_slides_on(&mut self, spot: Spot) {
        if self.running == 0 {
            return;
        }
        let Some(ids) = self.slid_places.get(&slid_place(spot)) else {
            return;
        };
        let k = slide_key(spot);
        #[cfg(test)]
        {
            self.slides_compared += ids.len() as u64;
        }
        let ending: Vec<u32> = ids
            .iter()
            .copied()
            .filter(|&i| slide_key(self.sliders[i as usize].spot) == k)
            .collect();
        if ending.is_empty() {
            return;
        }
        for i in ending {
            self.stop_slider(i);
        }
        let sliders = &self.sliders;
        self.live.retain(|&i| sliders[i as usize].running);
    }

    /// Whether what a slide eases has left play (crate docs, Slides): the
    /// receiver of its member, an actor taken off or a sprite removed as the
    /// host tells it, or a placement here taken off; or a local of its own
    /// placement once that placement is taken off. Nothing reads such a
    /// place again, and a looping slide on one would hold a slider of the
    /// pool for good (openspec AS.920).
    fn slid_gone(&self, spot: Spot, placement: Option<PlacementId>, host: &mut dyn Host) -> bool {
        let receiver = match spot {
            Spot::Member { receiver, .. }
            | Spot::Packed {
                base: Base::Member { receiver, .. },
                ..
            } => receiver,
            Spot::Cell(c) => {
                return placement
                    .and_then(|p| self.placements.get(p as usize))
                    .is_some_and(|p| p.removed && p.locals.values().any(|&l| l == c));
            }
            _ => None,
        };
        let Some(r) = receiver else {
            return false;
        };
        if let Value::Entity(h) = r
            && let Some(&id) = self.handles.get(&h)
            && self.placements[id as usize].removed
        {
            return true;
        }
        host.left_play(r)
    }

    /// Ends slider `id` if it runs: off the running count and the index of
    /// slid places. It leaves [`Vm::live`] at the next scan.
    fn stop_slider(&mut self, id: u32) {
        let Some(s) = self.sliders.get_mut(id as usize) else {
            return;
        };
        if !s.running {
            return;
        }
        s.running = false;
        self.running -= 1;
        let place = slid_place(s.spot);
        if let Some(ids) = self.slid_places.get_mut(&place) {
            ids.retain(|&i| i != id);
            if ids.is_empty() {
                self.slid_places.remove(&place);
            }
        }
    }

    /// A slider's `sequence` members and `slider.ignores time scales`
    /// ([`SliderPart`]); any other member of one is unmodelled.
    fn slider_member(&mut self, id: u32, m: MemberId) -> Result<Spot, Fault> {
        if self.sliders.get(id as usize).is_none() {
            return Err(Fault::Nothing);
        }
        match SliderPart::of(m) {
            Some(part) => {
                self.uses.entry(m).or_default().0 += 1;
                Ok(Spot::Slider { id, part })
            }
            None => Err(Fault::Member(m)),
        }
    }

    /// The objects a world op acts on: a set's members one by one, or the
    /// one named, each a placement's handle where it names one.
    fn targets(&self, v: Value) -> Vec<Value> {
        let all = match self.peek(v) {
            Value::Set(s) => self.sets[s as usize].elems.clone(),
            other => vec![other],
        };
        all.into_iter()
            .map(|t| self.canon(self.peek(t)))
            .filter(|t| *t != Value::Null)
            .collect()
    }

    /// `remove` on one object: a placement the VM runs is taken off, its
    /// script stopped for good. One that has started, whose script has a
    /// SHUTDOWN and that runs (not inert, held or stopped), has its SHUTDOWN
    /// left to run (crate docs, The tick): pending, so one taking itself off
    /// runs it at its own tick's end, and queued for [`Vm::shut_down`]
    /// otherwise. False for one already off, which stays as it is.
    fn take_off(&mut self, t: Value) -> bool {
        if let Value::Entity(h) = t
            && let Some(&id) = self.handles.get(&h)
        {
            let p = &self.placements[id as usize];
            if p.removed {
                return false;
            }
            let has_shutdown = self
                .program
                .scripts
                .get(p.script as usize)
                .is_some_and(|s| s.shutdown.is_some());
            let runs = p.started && has_shutdown && !p.inert && !p.held && p.stopped.is_none();
            let p = &mut self.placements[id as usize];
            p.removed = true;
            p.behaviour = None;
            if runs {
                p.shutdown = true;
                self.shutting.push(id);
            } else {
                p.started = false;
                p.shutdown = false;
            }
        }
        true
    }

    /// A file object that names a placement, as that placement's handle; a
    /// definition stub, as the definition it resolves to (crate docs,
    /// Programs and placements), so two files naming one macro name one
    /// object (AH.19: Eruptor's file names `State - On Fire` through a stub,
    /// and the Chompy's state list holds `global.bld`'s definition).
    fn canon(&self, v: Value) -> Value {
        match v {
            Value::Object(o) => {
                if let Some(&h) = self.objects.get(&o) {
                    return Value::Entity(h);
                }
                match self.program.def_of(o) {
                    Some(d) => match self.program.resolve(d) {
                        Some(r) if r != d => Value::Object(self.program.defs[r as usize].obj),
                        _ => v,
                    },
                    None => v,
                }
            }
            other => other,
        }
    }

    // ---- paths ----

    fn my_handle(&self) -> u64 {
        self.run
            .placement
            .and_then(|id| self.placements.get(id as usize))
            .map_or(0, |p| p.handle)
    }

    fn note(&mut self, text: String) {
        let placement = self
            .run
            .placement
            .and_then(|id| self.placements.get(id as usize))
            .map(|p| p.handle);
        self.log.push(LogLine { placement, text });
    }

    /// The spot an operand's path ends at.
    fn path(
        &mut self,
        program: &Program,
        operand: Option<OperandId>,
        host: &mut dyn Host,
    ) -> Result<Spot, Fault> {
        let Some(o) = operand else {
            return Err(Fault::Nothing);
        };
        match program.operands.get(o as usize) {
            Some(Operand::Path { elems, other, .. }) => {
                let saved = self.run.other_point;
                if other.is_some() {
                    self.run.other_point = Some(self.rhs_ref(program, *other, None, host)?);
                }
                let r = self.walk(program, elems, host);
                self.run.other_point = saved;
                r
            }
            Some(Operand::Expr { .. }) => unsupported("an expression where a place belongs"),
            None => unsupported("an operand past the program"),
        }
    }

    fn walk(
        &mut self,
        program: &Program,
        elems: &[Elem],
        host: &mut dyn Host,
    ) -> Result<Spot, Fault> {
        let Some((&head, rest)) = elems.split_first() else {
            return Err(Fault::Nothing);
        };
        let mut spot = self.head(program, head)?;
        for &e in rest {
            spot = self.next_spot(program, spot, e, host)?;
        }
        Ok(spot)
    }

    fn head(&mut self, program: &Program, e: Elem) -> Result<Spot, Fault> {
        match e {
            Elem::Null => Err(Fault::Nothing),
            Elem::Op(op) => match &program.ops[op as usize] {
                Ins::Variable { name, decl } => {
                    let c = match self.run.frame {
                        Some(def) => self.frame_cell(def, *name, *decl)?,
                        None => self.local_cell(*name, *decl)?,
                    };
                    Ok(Spot::Cell(c))
                }
                Ins::Parameter(p) => {
                    let def = self.param_frame(program, op, p);
                    let c = match def {
                        Some(def) => {
                            let name = param_name(program, &self.frames, def, p);
                            self.frame_cell(def, name, p.decl)?
                        }
                        None => self.local_cell(p.name, p.decl)?,
                    };
                    Ok(Spot::Cell(c))
                }
                Ins::LoopValue { .. } => Ok(Spot::Const(Value::Int(
                    self.op_state.get(&op).map_or(0, |s| s.index),
                ))),
                Ins::ForEach { .. } => Ok(Spot::Const(
                    self.op_state
                        .get(&op)
                        .and_then(|s| s.items.get(s.index.max(0) as usize).copied())
                        .unwrap_or(Value::Null),
                )),
                Ins::FindVariable { .. } => match self.op_state.get(&op).and_then(|s| s.cached) {
                    Some(Value::Cell(c)) => Ok(Spot::Cell(c)),
                    _ => Err(Fault::Nothing),
                },
                Ins::FindSubSet { .. }
                | Ins::CheckValue { .. }
                | Ins::CheckReference { .. }
                | Ins::CheckMembership { .. }
                | Ins::World { .. } => Ok(Spot::Const(
                    self.op_state
                        .get(&op)
                        .and_then(|s| s.cached)
                        .unwrap_or(Value::Null),
                )),
                Ins::Define(_) | Ins::Behaviour { .. } => Ok(Spot::Const(
                    self.canon(Value::Object(program.op_info[op as usize].obj)),
                )),
                _ => unsupported(format!(
                    "{} as a path element",
                    program.class(op).map_or("?", Class::type_name)
                )),
            },
            Elem::Global(g) => Ok(Spot::Cell(self.global_cell(g)?)),
            Elem::Object(o) => Ok(Spot::Const(self.canon(Value::Object(o)))),
            Elem::Named(a, b) => Ok(Spot::Const(Value::Named(a, b))),
            Elem::Member(m) => {
                self.reached.insert(m);
                match Builtin::of(m) {
                    Some(Builtin::My) => Ok(Spot::Const(match self.run.placement {
                        Some(_) => Value::Entity(self.my_handle()),
                        None => Value::Null,
                    })),
                    Some(Builtin::Null) => Ok(Spot::Const(Value::Null)),
                    Some(Builtin::Undefined) => Ok(Spot::Undefined),
                    Some(Builtin::Its) => Ok(Spot::Const(self.run.its)),
                    Some(Builtin::CastToInteger) => Ok(Spot::CastToInteger),
                    Some(Builtin::FrameRateScale) => {
                        Ok(Spot::Const(Value::Float(self.config.tick_seconds * 60.0)))
                    }
                    Some(Builtin::ScriptTimer) => Ok(Spot::Const(Value::Float(
                        self.run
                            .placement
                            .and_then(|id| self.placements.get(id as usize))
                            .map_or(0.0, |p| p.active),
                    ))),
                    Some(Builtin::Behaviour) => Ok(Spot::Const(self.current_behaviour())),
                    Some(b) => unsupported(format!("{} heading a path", b.name())),
                    None => self.member(None, m, Recv::Head),
                }
            }
            Elem::Unresolved(s) => unsupported(program.sym(s).to_owned()),
        }
    }

    /// The frame a parameter on a path reads. In a call's after-return code,
    /// one naming the callee's definition or its base reads the callee's.
    /// Otherwise a definition's own parameter reads the running
    /// definition's frame: in its body, while it binds a nested call's
    /// arguments and in a nested call's after-return code (a
    /// specialization's own parameters name the base). Any other reads the
    /// definition it binds into (a stub followed), or the open call's
    /// specialization of it, the nearest down the open calls: an after-return
    /// read of what a call returned, while a nested call binds its arguments
    /// among them (openspec AS.139: `System - Check Level Objective
    /// Completed` hands its check macro's parameter on to the on-complete
    /// macro from the check's after-return code, the check's use still open
    /// under the new one's).
    fn param_frame(&self, program: &Program, op: OpId, p: &Param) -> Option<DefId> {
        let base_of = |d: DefId| {
            program.defs[d as usize]
                .base
                .and_then(|b| program.resolve(b))
        };
        // A family shares its parameter ops, so the caller may declare the
        // one it reads back (AH.60: `Calc - Tangent` reading `Calc - Sin`).
        if let Some(top) = self.run.calls.last()
            && top.returned
            && let Some(def) = p.def.and_then(|d| program.resolve(d))
            && (top.def == def || base_of(top.def) == Some(def))
        {
            return Some(top.def);
        }
        if let Some(running) = self.run.frame
            && declares(program, running, op)
        {
            return Some(running);
        }
        let def = p.def.and_then(|d| program.resolve(d))?;
        let open = self
            .run
            .calls
            .iter()
            .rev()
            .find(|c| c.def == def || base_of(c.def) == Some(def));
        Some(open.map_or(def, |c| c.def))
    }

    fn next_spot(
        &mut self,
        program: &Program,
        prev: Spot,
        e: Elem,
        host: &mut dyn Host,
    ) -> Result<Spot, Fault> {
        match e {
            Elem::Member(m) => {
                self.reached.insert(m);
                // A placement's flag the walk reads (crate docs, The tick):
                // on one the VM runs, the VM's; anything else holds none.
                if m == suspended_member() {
                    let v = self.read(prev, host)?;
                    return match self.materialize(v) {
                        Value::Entity(h) => match self.handles.get(&h) {
                            Some(&id) => Ok(Spot::Suspended(id)),
                            None => Err(Fault::Nothing),
                        },
                        _ => Err(Fault::Nothing),
                    };
                }
                if let Some(part) = Packed::of(m) {
                    let base = match prev {
                        Spot::Cell(c) => Base::Cell(c),
                        Spot::Member {
                            receiver,
                            member,
                            cell,
                            other,
                            via,
                        } => Base::Member {
                            receiver,
                            member,
                            cell,
                            other,
                            via,
                        },
                        other => match self.read(other, host)? {
                            Value::Cell(c) => Base::Cell(c),
                            Value::Null => return Err(Fault::Nothing),
                            v => Base::Const(v),
                        },
                    };
                    // A set's element names its cell.
                    let base = match base {
                        Base::Cell(c) => match self.cells[c as usize].value {
                            Value::Cell(inner) => Base::Cell(inner),
                            _ => base,
                        },
                        other => other,
                    };
                    return Ok(Spot::Packed { base, part });
                }
                match Builtin::of(m) {
                    Some(Builtin::ValueDereferencer) => self.dereferencer(prev, host),
                    Some(
                        b @ (Builtin::Count
                        | Builtin::First
                        | Builtin::Last
                        | Builtin::Random
                        | Builtin::Next),
                    ) => {
                        // `undefined` holds no set (crate docs): its count
                        // reads 0 and its elements none, as an empty set's
                        // (openspec AH.28: the cannon's rubble plays
                        // `undefined.setvariant.next` as it lands).
                        // Its count is `undefined` itself, reading 0 and
                        // taking a write nowhere (openspec AS.34: challenge
                        // 49's trees raise it).
                        if prev == Spot::Undefined {
                            return Ok(match b {
                                Builtin::Count => Spot::Undefined,
                                _ => Spot::Const(Value::Null),
                            });
                        }
                        let v = self.read(prev, host)?;
                        let Value::Set(s) = self.materialize(v) else {
                            return match (v, b) {
                                (Value::Null, _) => Err(Fault::Nothing),
                                // One object where a set is read (openspec
                                // AU.2: Cynder's scorch plays the `next` of
                                // a variable holding one sound): a set of
                                // one, each element read the object itself
                                // (crate docs, Variables, structures and
                                // sets).
                                (
                                    Value::Object(_),
                                    Builtin::First
                                    | Builtin::Last
                                    | Builtin::Next
                                    | Builtin::Random,
                                ) => Ok(Spot::Const(v)),
                                _ => unsupported(format!("{} of {v:?}", b.name())),
                            };
                        };
                        let elems = &self.sets[s as usize].elems;
                        Ok(match b {
                            Builtin::Count => Spot::Count(s),
                            Builtin::First => {
                                Spot::Const(elems.first().copied().unwrap_or(Value::Null))
                            }
                            Builtin::Last => {
                                Spot::Const(elems.last().copied().unwrap_or(Value::Null))
                            }
                            Builtin::Next => {
                                let set = &mut self.sets[s as usize];
                                if set.elems.is_empty() {
                                    Spot::Const(Value::Null)
                                } else {
                                    let i = set.next % set.elems.len();
                                    set.next = i + 1;
                                    Spot::Const(set.elems[i])
                                }
                            }
                            _ => {
                                if elems.is_empty() {
                                    Spot::Const(Value::Null)
                                } else {
                                    let n = elems.len();
                                    let i = host.draw() as usize % n;
                                    Spot::Const(self.sets[s as usize].elems[i])
                                }
                            }
                        })
                    }
                    Some(b) => unsupported(format!("{} after a path's head", b.name())),
                    None => {
                        let key = match prev {
                            Spot::Member { cell: Some(c), .. } => Recv::ValueCell(c),
                            _ => Recv::Head,
                        };
                        let v = self.read(prev, host)?;
                        let v = self.materialize(v);
                        if v == Value::Null {
                            // An object value cell reading nothing on an
                            // owner stands for that owner's own object the
                            // host doesn't hand over (a viewport's effect): a
                            // value-cell member beneath it is kept on it. One
                            // heading its path has no owner, one cell for the
                            // whole VM, and keeps nothing (crate docs,
                            // Members; openspec AS.3070).
                            if let (
                                Spot::Member {
                                    receiver: Some(_),
                                    cell: Some(_),
                                    ..
                                },
                                Some((_, Place::ValueCell)),
                            ) = (prev, self.config.members.get(m))
                            {
                                return self.member(None, m, key);
                            }
                            // A reference naming nothing still keeps its own
                            // point (crate docs, Variables, structures and
                            // sets): the reference is the receiver.
                            if let Spot::Cell(c) = prev
                                && self.cells[c as usize].kind == CellKind::Reference
                                && m == MemberId::named("placementreference", "remembered")
                            {
                                return self.member(Some(Value::Cell(c)), m, Recv::ValueCell(c));
                            }
                            return Err(Fault::Nothing);
                        }
                        if let Value::Slider(id) = v {
                            return self.slider_member(id, m);
                        }
                        let key = if key == Recv::Head { recv(v) } else { key };
                        // A reference keeps its own remembered point, apart
                        // from any other reference to the same actor (crate
                        // docs, Variables, structures and sets).
                        let via = match prev {
                            Spot::Cell(c)
                                if self.cells[c as usize].kind == CellKind::Reference
                                    && m == MemberId::named("placementreference", "remembered") =>
                            {
                                Some(c)
                            }
                            _ => None,
                        };
                        self.member_via(Some(v), m, key, via)
                    }
                }
            }
            Elem::Op(op) => match &program.ops[op as usize] {
                Ins::Variable { name, decl } => {
                    let v = self.read(prev, host)?;
                    match self.materialize(v) {
                        Value::Struct(s) => Ok(Spot::Cell(self.field_cell(s, *name, *decl, 0)?)),
                        Value::Null => Err(Fault::Nothing),
                        other => {
                            unsupported(format!("field {:?} of {other:?}", program.sym(*name)))
                        }
                    }
                }
                _ => unsupported(format!(
                    "{} after a path's head",
                    program.class(op).map_or("?", Class::type_name)
                )),
            },
            Elem::Null => Err(Fault::Nothing),
            other => unsupported(format!("{other:?} after a path's head")),
        }
    }

    /// `valuedereferencer`: the object a reference names, as the place.
    fn dereferencer(&mut self, prev: Spot, host: &mut dyn Host) -> Result<Spot, Fault> {
        if let Spot::Cell(c) = prev
            && self.cells[c as usize].kind == CellKind::Value
        {
            return Ok(Spot::Cell(c));
        }
        match self.read(prev, host)? {
            Value::Cell(c) => Ok(Spot::Cell(c)),
            Value::Bound(b) => Ok(self.bound[b as usize]),
            Value::Object(o) => match self.program.global_of(o) {
                Some(g) => Ok(Spot::Cell(self.global_cell(g)?)),
                None => unsupported("value dereferencer on an object that holds no value"),
            },
            Value::Null => Err(Fault::Nothing),
            // A reference set to a number, not a variable (a macro's
            // reference parameter its caller left at its literal 0): it
            // names a value of its own holding that number, made the first
            // time it's written or read through, so a write stays there and
            // reaches no one else's (crate docs, Variables, structures and
            // sets; openspec AU.2).
            v @ (Value::Int(_) | Value::Float(_)) => match prev {
                Spot::Cell(r) if self.cells[r as usize].kind == CellKind::Reference => {
                    self.cells.push(Cell {
                        kind: CellKind::Value,
                        value: v,
                        origin: None,
                    });
                    let own = (self.cells.len() - 1) as u32;
                    self.cells[r as usize].value = Value::Cell(own);
                    Ok(Spot::Cell(own))
                }
                _ => unsupported(format!("value dereferencer on {v:?}")),
            },
            other => unsupported(format!("value dereferencer on {other:?}")),
        }
    }

    /// A member that isn't the VM's own.
    fn member(&mut self, receiver: Option<Value>, m: MemberId, key: Recv) -> Result<Spot, Fault> {
        self.member_via(receiver, m, key, None)
    }

    /// [`Vm::member`] read through the reference cell `via`.
    fn member_via(
        &mut self,
        receiver: Option<Value>,
        m: MemberId,
        key: Recv,
        via: Option<u32>,
    ) -> Result<Spot, Fault> {
        let Some((spec, place)) = self.config.members.get(m) else {
            return Err(Fault::Member(m));
        };
        let cell = match place {
            Place::Host if spec.kind != Kind::SetRef => None,
            // A set reference the host copies is the VM's cell (openspec
            // AT.9).
            Place::Host | Place::ValueCell => {
                let default = spec.default;
                let slot = *self.value_cells.entry((key, m)).or_insert_with(|| {
                    self.value_cell_values.push(default);
                    (self.value_cell_values.len() - 1) as u32
                });
                Some(slot)
            }
        };
        Ok(Spot::Member {
            receiver,
            member: m,
            cell,
            other: self.run.other_point,
            via,
        })
    }

    fn access(
        &self,
        receiver: Option<Value>,
        member: MemberId,
        other: Option<Value>,
        via: Option<u32>,
    ) -> Access {
        Access {
            placement: self.my_handle(),
            receiver,
            member,
            other_point: other,
            via,
            op: self.run.at_op,
        }
    }

    fn read(&mut self, spot: Spot, host: &mut dyn Host) -> Result<Value, Fault> {
        Ok(match spot {
            Spot::Cell(c) => self.cells[c as usize].value,
            Spot::Const(v) => v,
            Spot::Count(s) => {
                self.note_held(s);
                Value::Int(self.sets[s as usize].elems.len() as i32)
            }
            Spot::CastToInteger => self.cast,
            Spot::Undefined => Value::Int(0),
            Spot::Suspended(id) => Value::Int(i32::from(self.placements[id as usize].suspended)),
            Spot::Slider { id, part } => {
                let s = &self.sliders[id as usize];
                let left = if s.running {
                    (s.time - s.elapsed).max(0.0)
                } else {
                    0.0
                };
                match part {
                    SliderPart::Left => Value::Float(left),
                    SliderPart::Percent => Value::Float(100.0 * left / s.time),
                    SliderPart::Rate => Value::Float(s.rate),
                    SliderPart::Mode => Value::Int(i32::from(s.ping_pong)),
                    SliderPart::Looping => Value::Int(i32::from(s.looping)),
                    SliderPart::Duration => Value::Float(s.time),
                    SliderPart::IgnoresTimeScales => Value::Int(i32::from(s.ignores_time_scales)),
                    SliderPart::AllowRestart => Value::Int(i32::from(s.allow_restart)),
                }
            }
            Spot::Member {
                receiver,
                member,
                cell: Some(slot),
                other,
                via,
            } => {
                self.uses.entry(member).or_default().0 += 1;
                // A set reference the host copies: a set the host changed
                // since read as a fresh one (openspec AT.9).
                if self
                    .config
                    .members
                    .get(member)
                    .is_some_and(|(s, _)| s.kind == Kind::SetRef)
                    && let Some(elements) = host.set_ref(&self.access(receiver, member, other, via))
                {
                    let set = self.set_of(&elements)?;
                    self.value_cell_values[slot as usize] = Value::Set(set);
                }
                self.value_cell_values[slot as usize]
            }
            Spot::Member {
                receiver,
                member,
                cell: None,
                other,
                via,
            } => {
                self.uses.entry(member).or_default().0 += 1;
                if self.config.reach_members
                    && let Some(Value::Entity(h)) = receiver
                {
                    self.note_reach(h, How::Read);
                }
                let at = self.access(receiver, member, other, via);
                if receiver.is_none() {
                    host.told(self.run.receiver);
                }
                if self
                    .config
                    .members
                    .get(member)
                    .is_some_and(|(s, _)| s.kind == Kind::Set)
                {
                    let elems = match host.elements(&at) {
                        Ok(e) => e,
                        Err(HostFault::Nothing) => return Err(Fault::Nothing),
                        Err(HostFault::Unmodelled) => return Err(Fault::Member(member)),
                    };
                    let key = (receiver.map_or(Recv::Head, recv), member);
                    let set = match self.engine_sets.get(&key) {
                        Some(&s) => s,
                        None => {
                            self.sets.push(SetObj::default());
                            let s = (self.sets.len() - 1) as u32;
                            self.engine_sets.insert(key, s);
                            self.query_sets.insert(s);
                            s
                        }
                    };
                    self.sets[set as usize].elems = elems;
                    return Ok(Value::Set(set));
                }
                match host.get(&at) {
                    Ok(v) => v,
                    Err(HostFault::Nothing) => return Err(Fault::Nothing),
                    Err(HostFault::Unmodelled) => return Err(Fault::Member(member)),
                }
            }
            Spot::Packed { base, part } => {
                let whole = self.read(base.spot(), host)?;
                let whole = self.deref(whole);
                match part.word(whole) {
                    Some(w) => part.get(w),
                    None => return Err(Fault::Nothing),
                }
            }
        })
    }

    /// A read for a reference: a number variable reads as itself (the file's
    /// object, or its cell), anything else as its value.
    fn read_ref(&mut self, spot: Spot, host: &mut dyn Host) -> Result<Value, Fault> {
        // `undefined` reads 0, which as an object is none.
        if spot == Spot::Undefined {
            return Ok(Value::Null);
        }
        if let Spot::Cell(c) = spot
            && self.cells[c as usize].kind == CellKind::Value
        {
            return Ok(match self.cells[c as usize].origin {
                Some(o) => Value::Object(o),
                None => Value::Cell(c),
            });
        }
        // A part of a packed value the VM keeps, a number a member holds
        // (a value cell's or the host's), or a set's count: the place
        // itself, so a write through it lands there and a read reads it
        // there, the count as the set stands then (openspec AS.53: the
        // stream loader's update runs while its queue's count, handed by
        // reference, reads over 0).
        let bindable = match spot {
            Spot::Count(_) => true,
            // A host member's packed part (a clone's `placement.tint`'s
            // alpha handed to a slide macro, openspec AS.690) is a place as
            // the host's own number is: read and written through the host.
            Spot::Packed {
                base: Base::Member {
                    cell: None, member, ..
                },
                ..
            } => self.config.members.get(member).is_some(),
            Spot::Packed { .. } => true,
            Spot::Member { member, .. } => self.config.members.get(member).is_some_and(|(s, _)| {
                matches!(s.kind, Kind::Int | Kind::Float | Kind::Color | Kind::Screen)
            }),
            _ => false,
        };
        if bindable {
            self.bound.push(spot);
            return Ok(Value::Bound((self.bound.len() - 1) as u32));
        }
        self.read(spot, host)
    }

    fn write(&mut self, spot: Spot, v: Value, host: &mut dyn Host) -> Result<(), Fault> {
        if !self.sliding {
            self.end_slides_on(spot);
        }
        match spot {
            Spot::Cell(c) => {
                // A reference set to name something tells the host, which
                // remembers where an actor it names stands, the one it
                // named already again (crate docs, Variables, structures
                // and sets).
                let named = self.cells[c as usize].kind == CellKind::Reference
                    && matches!(v, Value::Entity(_) | Value::Object(_));
                self.write_cell(c, v, 0);
                if named {
                    host.referenced(c, v);
                }
                Ok(())
            }
            Spot::Count(s) => {
                let Some(n) = self.deref(v).as_i32() else {
                    return unsupported(format!("count set to {v:?}"));
                };
                self.resize(s, n.max(0) as usize, host)
            }
            Spot::CastToInteger => {
                if let Some(i) = self.deref(v).as_i32() {
                    self.cast = Value::Int(i);
                }
                Ok(())
            }
            Spot::Undefined => Ok(()),
            // 0 or 1, as an enum of two takes it; one that won't convert drops.
            Spot::Suspended(id) => {
                let spec = MemberSpec::new(Kind::Int, 0.0, 1.0);
                if let Some(Value::Int(on)) = convert(&spec, self.deref(v)) {
                    self.placements[id as usize].suspended = on != 0;
                }
                Ok(())
            }
            // Time left set on a slider: it carries on from there, and with
            // none left it lands on its target in the next frame's step.
            Spot::Slider { id, part } => {
                let Some(n) = self.deref(v).as_f32() else {
                    return Ok(());
                };
                let s = &mut self.sliders[id as usize];
                match part {
                    SliderPart::Left => s.elapsed = (s.time - n).clamp(0.0, s.time),
                    SliderPart::Percent => {
                        s.elapsed = (s.time - n / 100.0 * s.time).clamp(0.0, s.time);
                    }
                    SliderPart::Rate => s.rate = n,
                    SliderPart::Mode => s.ping_pong = n as i32 == 1,
                    SliderPart::Looping => s.looping = n as i32 == 1,
                    SliderPart::Duration => return unsupported("a slider's raw duration written"),
                    SliderPart::IgnoresTimeScales => s.ignores_time_scales = n as i32 == 1,
                    SliderPart::AllowRestart => s.allow_restart = n as i32 == 1,
                }
                Ok(())
            }
            Spot::Packed { base, part } => {
                let whole = self.read(base.spot(), host)?;
                let whole = self.deref(whole);
                let (Some(w), Some(v)) = (part.word(whole), part.convert(self.deref(v))) else {
                    return Ok(());
                };
                self.write(base.spot(), part.set(w, v), host)
            }
            // An object named by namespace and name holds nothing to write
            // into (crate docs, Variables, structures and sets).
            Spot::Const(Value::Named(..)) => Err(Fault::Nothing),
            Spot::Const(_) => unsupported("a write to a constant"),
            Spot::Member {
                receiver,
                member,
                cell,
                other,
                via,
            } => {
                let Some((spec, _)) = self.config.members.get(member) else {
                    return Err(Fault::Member(member));
                };
                let spec = *spec;
                self.uses.entry(member).or_default().1 += 1;
                if self.config.reach_members
                    && let Some(Value::Entity(h)) = receiver
                {
                    self.note_reach(h, How::Wrote);
                }
                let v = if matches!(spec.kind, Kind::Reference | Kind::SetRef) {
                    v
                } else {
                    self.deref(v)
                };
                let Some(v) = convert(&spec, v) else {
                    return Ok(());
                };
                match cell {
                    // A set reference the host copies (openspec AT.9): the
                    // set kept, its elements handed over as they read, a
                    // number a set holds in a cell of its own as the number.
                    Some(slot) if spec.kind == Kind::SetRef => {
                        self.value_cell_values[slot as usize] = v;
                        let elements: Vec<Value> = match self.materialize(v) {
                            Value::Set(s) => self.sets[s as usize]
                                .elems
                                .iter()
                                .map(|&e| self.peek(e))
                                .collect(),
                            _ => Vec::new(),
                        };
                        let at = self.access(receiver, member, other, via);
                        match host.set_elements(&at, &elements) {
                            Ok(()) | Err(HostFault::Nothing) => Ok(()),
                            Err(HostFault::Unmodelled) => Err(Fault::Member(member)),
                        }
                    }
                    Some(slot) => {
                        self.value_cell_values[slot as usize] = v;
                        Ok(())
                    }
                    None => match host.set(&self.access(receiver, member, other, via), v) {
                        Ok(()) | Err(HostFault::Nothing) => Ok(()),
                        Err(HostFault::Unmodelled) => Err(Fault::Member(member)),
                    },
                }
            }
        }
    }

    fn reset(&mut self, spot: Spot, host: &mut dyn Host) -> Result<(), Fault> {
        match spot {
            // A reference resets what it names, the reference kept.
            Spot::Cell(c) if self.cells[c as usize].kind == CellKind::Reference => {
                let named = self.cells[c as usize].value;
                self.reset_named(named, host, 0)
            }
            // A set, or a set reference, resets what it holds, the set and
            // the reference kept (crate docs; openspec AS.77).
            Spot::Cell(c)
                if matches!(
                    self.cells[c as usize].kind,
                    CellKind::Set | CellKind::SetReference
                ) =>
            {
                let held = self.cells[c as usize].value;
                match self.materialize(held) {
                    Value::Set(s) => self.reset_members(s, host, 0),
                    _ => Ok(()),
                }
            }
            Spot::Cell(c) => {
                self.reset_cell(c, 0);
                Ok(())
            }
            Spot::Member {
                receiver,
                member,
                cell,
                other,
                via,
            } => match cell {
                Some(slot) => {
                    let (default, kind) = self
                        .config
                        .members
                        .get(member)
                        .map_or((Value::Null, Kind::Any), |(s, _)| (s.default, s.kind));
                    self.value_cell_values[slot as usize] = default;
                    // The host's copy goes back with it (openspec AT.9).
                    if kind == Kind::SetRef {
                        return match host.reset(&self.access(receiver, member, other, via)) {
                            Ok(()) | Err(HostFault::Nothing) => Ok(()),
                            Err(HostFault::Unmodelled) => Err(Fault::Member(member)),
                        };
                    }
                    Ok(())
                }
                None => match host.reset(&self.access(receiver, member, other, via)) {
                    Ok(()) | Err(HostFault::Nothing) => Ok(()),
                    Err(HostFault::Unmodelled) => Err(Fault::Member(member)),
                },
            },
            Spot::CastToInteger => {
                self.cast = Value::Int(0);
                Ok(())
            }
            Spot::Undefined | Spot::Slider { .. } => Ok(()),
            // Back to its reset template's flag: clear in every file.
            Spot::Suspended(id) => {
                self.placements[id as usize].suspended = false;
                Ok(())
            }
            // A structure a reference names, back to its defaults as a
            // variable holding it would be; a set, what it holds reset.
            Spot::Const(Value::Struct(st)) => {
                let fields: Vec<u32> = self.structs[st as usize]
                    .fields
                    .iter()
                    .map(|f| f.1)
                    .collect();
                for f in fields {
                    self.reset_cell(f, 1);
                }
                Ok(())
            }
            Spot::Const(Value::Set(set)) => self.reset_members(set, host, 0),
            // A placement (or any engine object) reset whole: back to how
            // it was loaded, which is the engine's to do.
            Spot::Const(v @ (Value::Object(_) | Value::Entity(_))) => {
                let call = OpCall {
                    placement: self.my_handle(),
                    receiver: self.run.receiver,
                    class: Class::Reset,
                    operands: vec![("_NP", Some(v))],
                    words: Vec::new(),
                    sets: Vec::new(),
                };
                match host.op(&call) {
                    Ok(_) => {
                        // Its reset of itself sends it round (crate docs,
                        // The tick; openspec AS.67).
                        if let Some(id) = self.run.placement
                            && self.canon(v) == Value::Entity(self.my_handle())
                        {
                            self.go_round(id);
                        }
                        Ok(())
                    }
                    Err(HostFault::Nothing) => Err(Fault::Nothing),
                    Err(HostFault::Unmodelled) => Err(Fault::Op(Class::Reset)),
                }
            }
            other => unsupported(format!("reset of {other:?}")),
        }
    }

    /// What a reference, or a set's element (`depth` past 0), names, reset:
    /// a number (a run-time cell, or a file variable's) as a reset of the
    /// variable itself puts it, a structure's fields back, a set's own
    /// members, a placement by the host. A number a set holds as itself has
    /// nothing to put back.
    fn reset_named(&mut self, named: Value, host: &mut dyn Host, depth: u32) -> Result<(), Fault> {
        let number = match named {
            Value::Cell(v) if self.cells[v as usize].kind == CellKind::Value => {
                match self.cells[v as usize].value {
                    // A set's element: the cell it names.
                    Value::Cell(_) => None,
                    _ => Some(v),
                }
            }
            Value::Object(o) => match self.program.global_of(o) {
                Some(g) if matches!(self.program.globals[g as usize].1, Global::Number(_)) => {
                    Some(self.global_cell(g)?)
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(v) = number {
            self.reset_cell(v, 0);
            return Ok(());
        }
        match self.materialize(named) {
            Value::Null => Ok(()),
            Value::Cell(v) => {
                self.reset_cell(v, 0);
                Ok(())
            }
            Value::Set(s) => self.reset_members(s, host, depth + 1),
            v @ (Value::Struct(_) | Value::Object(_) | Value::Entity(_)) => {
                self.reset(Spot::Const(v), host)
            }
            _ if depth > 0 => Ok(()),
            other => self.reset(Spot::Const(other), host),
        }
    }

    /// A set's reset (crate docs; openspec AS.77): each thing it holds
    /// reset once as a reset of that thing would be ([`Vm::reset_named`]),
    /// in its order, the set kept; one that reads nothing passes.
    fn reset_members(&mut self, s: u32, host: &mut dyn Host, depth: u32) -> Result<(), Fault> {
        if depth > MAX_DEPTH {
            return Ok(());
        }
        let held = self.sets[s as usize].elems.clone();
        let mut done: Vec<Value> = Vec::with_capacity(held.len());
        for e in held {
            if done.contains(&e) {
                continue;
            }
            done.push(e);
            match self.reset_named(e, host, depth + 1) {
                Ok(()) | Err(Fault::Nothing) => {}
                Err(f) => return Err(f),
            }
        }
        Ok(())
    }

    /// A value read: an expression computed, a literal, or a path read with
    /// a reference to a number read as the number.
    fn rhs(
        &mut self,
        program: &Program,
        operand: Option<OperandId>,
        host: &mut dyn Host,
        depth: u32,
    ) -> Result<Value, Fault> {
        if depth > MAX_DEPTH {
            return unsupported(format!("expressions nested past {MAX_DEPTH}"));
        }
        let Some(o) = operand else {
            return Err(Fault::Nothing);
        };
        match program.operands.get(o as usize) {
            Some(Operand::Expr { a, op, b }) => {
                let x = self.rhs(program, *a, host, depth + 1)?;
                let Some(op) = op else {
                    return Ok(x);
                };
                let y = self.rhs(program, *b, host, depth + 1)?;
                match arith_in(self.config.precision, *op, x, y) {
                    Ok(v) => Ok(v),
                    // The original's evaluator fails a division by 0: the
                    // write drops, the check skips.
                    Err(ArithFault::ByZero) => Err(Fault::Nothing),
                    Err(ArithFault::Unsupported) => {
                        unsupported(format!("arithmetic {op} on {x:?} and {y:?}"))
                    }
                }
            }
            Some(Operand::Path { elems, literal, .. }) => {
                if elems.is_empty() {
                    let Some(l) = literal else {
                        return Err(Fault::Nothing);
                    };
                    if !l.random {
                        return Ok(l.value());
                    }
                    // A colour rolls each byte (crate docs, Literals and
                    // rolls; openspec AS.34).
                    if let Value::Color(c) = l.value() {
                        return Ok(Value::Color(random_colour(c, || host.draw())));
                    }
                    let word = host.draw();
                    return match random_literal(l.value(), word) {
                        Some(v) => Ok(v),
                        None => unsupported(format!("a random literal of {:?}", l.class)),
                    };
                }
                let spot = self.path(program, Some(o), host)?;
                let v = self.read(spot, host)?;
                let v = self.deref_with(v, host)?;
                match literal {
                    // `random(Enemy_DMG_Rand_Small)`: a roll up to the
                    // path's value, a fraction when the literal's class says
                    // so or the value is one. An integer literal over a
                    // fraction rolls a fraction: the coins' sparkle waits
                    // `random(treasure sparkle spawn rate time)`, 0.5, and
                    // the oracle's timers sat 0.013-0.280 s past the clock
                    // (AG.176), where a whole roll of 0.5 would hold them on
                    // it.
                    Some(l) if l.random => {
                        let n = match (l.class, v.as_f32()) {
                            (LiteralClass::Float, Some(f)) => Value::Float(f),
                            (_, Some(f)) if matches!(v, Value::Float(_) | Value::Double(_)) => {
                                Value::Float(f)
                            }
                            (_, Some(_)) => Value::Int(v.as_i32().unwrap_or(0)),
                            (_, None) => {
                                return unsupported(format!("a roll up to {v:?}"));
                            }
                        };
                        let word = host.draw();
                        match random_literal(n, word) {
                            Some(r) => Ok(r),
                            None => unsupported(format!("a roll up to {n:?}")),
                        }
                    }
                    _ => Ok(v),
                }
            }
            None => unsupported("an operand past the program"),
        }
    }

    /// A reference read, at `index` into a set when there is one (modulo its
    /// count, negatives wrapping).
    fn rhs_ref(
        &mut self,
        program: &Program,
        operand: Option<OperandId>,
        index: Option<OperandId>,
        host: &mut dyn Host,
    ) -> Result<Value, Fault> {
        let Some(o) = operand else {
            return Err(Fault::Nothing);
        };
        let v = match program.operands.get(o as usize) {
            Some(Operand::Path { elems, .. }) if !elems.is_empty() => {
                let spot = self.path(program, Some(o), host)?;
                self.read_ref(spot, host)?
            }
            _ => self.rhs(program, Some(o), host, 0)?,
        };
        let Some(ix) = index else {
            return Ok(v);
        };
        let i = self.rhs(program, Some(ix), host, 0)?;
        let Some(i) = i.as_i32() else {
            return unsupported(format!("index {i:?}"));
        };
        match self.materialize(v) {
            Value::Set(s) => {
                let elems = &self.sets[s as usize].elems;
                if elems.is_empty() {
                    Ok(Value::Null)
                } else {
                    Ok(elems[i.rem_euclid(elems.len() as i32) as usize])
                }
            }
            Value::Null => Err(Fault::Nothing),
            other => unsupported(format!("indexing {other:?}")),
        }
    }

    /// What a `set reference` takes from its right side: `v`, or nothing
    /// for a structure of another definition than the side's edit type
    /// names, by name when they aren't the same one (the module docs,
    /// Variables, structures and sets).
    fn typed(&self, program: &Program, operand: Option<OperandId>, v: Value) -> Value {
        let Some(Operand::Path {
            edit: Contents::Def(e),
            ..
        }) = operand.and_then(|o| program.operands.get(o as usize))
        else {
            return v;
        };
        let Some(want) = program.resolve(*e) else {
            return v;
        };
        if program.defs[want as usize].kind != DefKind::Structure {
            return v;
        }
        match self.peek(v) {
            // Names are interned lower-cased: the original's compare ignores
            // case.
            Value::Struct(s) => match self.structs[s as usize].def {
                Some(d)
                    if d != want
                        && program.defs[d as usize].name != program.defs[want as usize].name =>
                {
                    Value::Null
                }
                _ => v,
            },
            _ => v,
        }
    }

    /// A reference to a number (a variable's cell, a file's `ValueInfo`)
    /// read as the number.
    fn deref(&mut self, v: Value) -> Value {
        match v {
            Value::Cell(c) if self.cells[c as usize].kind == CellKind::Value => {
                self.cells[c as usize].value
            }
            Value::Bound(b) => self.peek_bound(b).unwrap_or(Value::Null),
            Value::Object(o) => match self.program.global_of(o) {
                Some(g) if matches!(self.program.globals[g as usize].1, Global::Number(_)) => {
                    match self.global_cell(g) {
                        Ok(c) => self.cells[c as usize].value,
                        Err(_) => v,
                    }
                }
                _ => v,
            },
            other => other,
        }
    }

    /// [`Vm::deref`], a bound host member, or a packed part of one, read
    /// through the host.
    fn deref_with(&mut self, v: Value, host: &mut dyn Host) -> Result<Value, Fault> {
        if let Value::Bound(b) = v
            && let Some(
                &spot @ (Spot::Member { cell: None, .. }
                | Spot::Packed {
                    base: Base::Member { cell: None, .. },
                    ..
                }),
            ) = self.bound.get(b as usize)
        {
            let v = self.read(spot, host)?;
            return Ok(self.deref(v));
        }
        Ok(self.deref(v))
    }

    /// What a bound place holds, read without the host (a bound place the
    /// VM keeps; a host member's reads none here, [`Vm::deref_with`]'s).
    fn peek_bound(&self, b: u32) -> Option<Value> {
        let whole = |base: Base| -> Option<Value> {
            let v = match base {
                Base::Cell(c) => self.cells.get(c as usize)?.value,
                Base::Const(v) => v,
                Base::Member { cell: Some(s), .. } => *self.value_cell_values.get(s as usize)?,
                Base::Member { cell: None, .. } => return None,
            };
            Some(match v {
                Value::Cell(c) => self.cells.get(c as usize)?.value,
                other => other,
            })
        };
        match *self.bound.get(b as usize)? {
            Spot::Count(s) => Some(Value::Int(self.sets.get(s as usize)?.elems.len() as i32)),
            Spot::Packed { base, part } => Some(part.get(part.word(whole(base)?)?)),
            Spot::Member { cell: Some(s), .. } => self.value_cell_values.get(s as usize).copied(),
            _ => None,
        }
    }

    /// A reference followed to what it holds: a file's set, structure or
    /// reference by its cell's value (the cell made on first use), a
    /// run-time cell by its value.
    fn materialize(&mut self, v: Value) -> Value {
        if let Value::Object(o) = v
            && let Some(g) = self.program.global_of(o)
        {
            let _ = self.global_cell(g);
        }
        self.peek(v)
    }

    /// [`Vm::materialize`] without making a cell.
    fn peek(&self, v: Value) -> Value {
        match v {
            Value::Cell(c) => self.cells.get(c as usize).map_or(v, |c| c.value),
            Value::Object(o) => match self.program.global_of(o) {
                Some(g) => match self.globals.get(g as usize).copied().flatten() {
                    Some(c) => self.cells[c as usize].value,
                    None => v,
                },
                None => v,
            },
            other => other,
        }
    }

    /// `if reference` codes 1 and 5: the same object, a file variable and
    /// its cell counting as one.
    fn same(&mut self, a: Value, b: Value) -> bool {
        if let (Value::Bound(x), Value::Bound(y)) = (a, b) {
            // Bound places compare by what they name (aj-vm: a bound value
            // compares by its fields).
            return self.bound.get(x as usize) == self.bound.get(y as usize);
        }
        if a == b {
            return true;
        }
        // Two run-time value cells are two places however alike they read:
        // `shake x` and `shake y` both at 0 are not one value to a keyframer
        // looking for the one it runs (openspec AG.28).
        if let (Value::Cell(x), Value::Cell(y)) = (a, b)
            && self.cells.get(x as usize).map(|c| c.kind) == Some(CellKind::Value)
            && self.cells.get(y as usize).map(|c| c.kind) == Some(CellKind::Value)
        {
            return false;
        }
        !a.is_number() && self.materialize(a) == self.materialize(b)
    }

    // ---- cells, structures and sets ----

    fn new_cell(&mut self, decl: Decl, origin: Option<Obj>, depth: u32) -> Result<u32, Fault> {
        let kind = match decl.container {
            Container::Value => CellKind::Value,
            Container::Reference => CellKind::Reference,
            Container::Set => CellKind::Set,
            Container::SetReference => CellKind::SetReference,
            Container::Structure => CellKind::Structure,
            Container::Unknown(s) => {
                return unsupported(format!("a variable of class {:?}", self.program.sym(s)));
            }
        };
        let value = self.default_value(kind, decl.contents, depth)?;
        self.cells.push(Cell {
            kind,
            value,
            origin,
        });
        Ok((self.cells.len() - 1) as u32)
    }

    fn default_value(
        &mut self,
        kind: CellKind,
        contents: Contents,
        depth: u32,
    ) -> Result<Value, Fault> {
        Ok(match kind {
            CellKind::Value => match contents {
                Contents::Class(c) => match self.program.sym(c) {
                    "screenmeasurement" => Value::Screen(0),
                    "colormeasurement" => Value::Color(0),
                    _ => Value::Int(0),
                },
                _ => Value::Int(0),
            },
            CellKind::Reference | CellKind::SetReference => Value::Null,
            CellKind::Set => {
                self.sets.push(SetObj {
                    elems: Vec::new(),
                    elem: Some(contents),
                    next: 0,
                });
                Value::Set((self.sets.len() - 1) as u32)
            }
            CellKind::Structure => match contents {
                Contents::Def(d) => match self.new_struct(d, depth + 1)? {
                    Some(s) => Value::Struct(s),
                    None => Value::Null,
                },
                _ => Value::Null,
            },
        })
    }

    fn new_struct(&mut self, def: DefId, depth: u32) -> Result<Option<u32>, Fault> {
        if depth > MAX_DEPTH {
            return unsupported(format!("structures nested past {MAX_DEPTH}"));
        }
        // Rare (a structure's first use): the clone isn't on the hot path.
        let program = Arc::clone(&self.program);
        let Some(d) = program.resolve(def) else {
            return Ok(None);
        };
        if program.defs[d as usize].kind != DefKind::Structure {
            return Ok(None);
        }
        let mut fields = Vec::new();
        for &f in &program.defs[d as usize].fields {
            if let Ins::Variable { name, decl } = &program.ops[f as usize] {
                let c = self.new_cell(*decl, None, depth)?;
                fields.push((*name, c));
            }
        }
        self.structs.push(StructObj {
            fields,
            def: Some(d),
        });
        Ok(Some((self.structs.len() - 1) as u32))
    }

    fn field_cell(&mut self, s: u32, name: Sym, decl: Decl, depth: u32) -> Result<u32, Fault> {
        if let Some((_, c)) = self.structs[s as usize]
            .fields
            .iter()
            .find(|(n, _)| *n == name)
        {
            return Ok(*c);
        }
        let c = self.new_cell(decl, None, depth)?;
        self.structs[s as usize].fields.push((name, c));
        Ok(c)
    }

    fn frame_cell(&mut self, def: DefId, name: Sym, decl: Decl) -> Result<u32, Fault> {
        if let Some(&c) = self.frames.get(&def).and_then(|f| f.get(&name)) {
            return Ok(c);
        }
        let c = self.new_cell(decl, None, 0)?;
        self.frames.entry(def).or_default().insert(name, c);
        Ok(c)
    }

    fn local_cell(&mut self, name: Sym, decl: Decl) -> Result<u32, Fault> {
        let Some(id) = self.run.placement else {
            return unsupported("a placement's variable outside any placement");
        };
        let kind = cell_kind(decl.container);
        let p = &self.placements[id as usize];
        if let Some(&c) = p.locals.get(&name) {
            // Its own, unless a find made one of this name under another
            // declaration first: then the declaration picks.
            if kind.is_none() || Some(self.cells[c as usize].kind) == kind {
                return Ok(c);
            }
            if let Some(&(_, _, c)) = p
                .others
                .iter()
                .find(|(n, k, _)| *n == name && Some(*k) == kind)
            {
                return Ok(c);
            }
        }
        let c = self.new_cell(decl, None, 0)?;
        self.keep_local(id, name, c);
        Ok(c)
    }

    /// `c` kept as the placement's variable `name`: in its locals, or beside
    /// them when they hold `name` under another kind already.
    fn keep_local(&mut self, id: PlacementId, name: Sym, c: u32) {
        let kind = self.cells[c as usize].kind;
        let p = &mut self.placements[id as usize];
        match p.locals.get(&name) {
            Some(&old) if old != c && self.cells[old as usize].kind != kind => {
                p.others.retain(|(n, k, _)| !(*n == name && *k == kind));
                p.others.push((name, kind, c));
            }
            _ => {
                p.locals.insert(name, c);
            }
        }
    }

    fn global_cell(&mut self, g: GlobalId) -> Result<u32, Fault> {
        if let Some(Some(c)) = self.globals.get(g as usize) {
            return Ok(*c);
        }
        // Once per file variable: the clone isn't on the hot path.
        let program = Arc::clone(&self.program);
        let Some((obj, global)) = program.globals.get(g as usize) else {
            return unsupported("a file variable past the program");
        };
        let (kind, value) = match global {
            Global::Number(v) => (CellKind::Value, *v),
            Global::Reference(e) => (CellKind::Reference, self.constant(*e)),
            Global::Set { members, elem } => {
                let elems = members.iter().map(|&e| self.constant(e)).collect();
                self.sets.push(SetObj {
                    elems,
                    elem: Some(*elem),
                    next: 0,
                });
                (CellKind::Set, Value::Set((self.sets.len() - 1) as u32))
            }
            Global::Structure { def } => {
                let s = match def {
                    Some(d) => self.new_struct(*d, 0)?,
                    None => None,
                };
                (CellKind::Structure, s.map_or(Value::Null, Value::Struct))
            }
        };
        self.cells.push(Cell {
            kind,
            value,
            origin: Some(*obj),
        });
        let c = (self.cells.len() - 1) as u32;
        self.globals[g as usize] = Some(c);
        Ok(c)
    }

    /// A set member or a reference's target in a file, as a value.
    fn constant(&self, e: Elem) -> Value {
        match e {
            Elem::Op(op) => Value::Object(self.program.op_info[op as usize].obj),
            Elem::Global(g) => Value::Object(self.program.globals[g as usize].0),
            Elem::Object(o) => self.canon(Value::Object(o)),
            Elem::Named(a, b) => Value::Named(a, b),
            Elem::Null | Elem::Member(_) | Elem::Unresolved(_) => Value::Null,
        }
    }

    fn write_cell(&mut self, c: u32, v: Value, depth: u32) {
        let (kind, current) = (self.cells[c as usize].kind, self.cells[c as usize].value);
        match kind {
            CellKind::Value => {
                let v = match v {
                    Value::Cell(_) | Value::Object(_) => self.deref(v),
                    other => other,
                };
                if matches!(
                    v,
                    Value::Int(_)
                        | Value::Float(_)
                        | Value::Double(_)
                        | Value::Color(_)
                        | Value::Screen(_)
                ) {
                    self.cells[c as usize].value = v;
                }
            }
            CellKind::Reference => self.cells[c as usize].value = v,
            CellKind::SetReference => {
                // A number variable by reference reads as a set of it, the
                // variable its element (crate docs, Variables, structures
                // and sets; openspec AT.47).
                if let Some(one) = self.set_of_number(v) {
                    self.cells[c as usize].value = Value::Set(one);
                    return;
                }
                let m = self.materialize(v);
                if matches!(m, Value::Set(_)) {
                    self.cells[c as usize].value = m;
                } else if v == Value::Null {
                    self.cells[c as usize].value = v;
                } else if let Some(one) = self.set_of_one(m) {
                    // A lone object read as a set of one (crate docs,
                    // Variables, structures and sets; openspec AT.44).
                    self.cells[c as usize].value = Value::Set(one);
                }
            }
            CellKind::Set => {
                if let (Value::Set(dst), Value::Set(src)) = (current, self.materialize(v))
                    && dst != src
                {
                    self.sets[dst as usize].elems = self.sets[src as usize].elems.clone();
                }
            }
            CellKind::Structure => {
                if let (Value::Struct(dst), Value::Struct(src)) = (current, self.materialize(v)) {
                    self.copy_struct(src, dst, depth);
                }
            }
        }
    }

    /// The set of one a lone object written into a set reference reads
    /// as (crate docs, Variables, structures and sets): an object of a file
    /// or of the host, the same set again while it holds that object alone,
    /// so a script handing the same object round every tick makes one set,
    /// not one a tick. Anything else (a number, a structure) makes none.
    fn set_of_one(&mut self, v: Value) -> Option<u32> {
        let key = match v {
            Value::Object(o) => Lone::Object(o),
            Value::Entity(e) => Lone::Entity(e),
            _ => return None,
        };
        if let Some(&s) = self.lone.get(&key)
            && self.sets[s as usize].elems.as_slice() == [v]
        {
            return Some(s);
        }
        self.sets.push(SetObj {
            elems: vec![v],
            elem: None,
            next: 0,
        });
        let s = (self.sets.len() - 1) as u32;
        self.lone.insert(key, s);
        Some(s)
    }

    /// The set of one a number variable by reference written into a set
    /// reference reads as (crate docs, Variables, structures and sets;
    /// openspec AT.47): its element the place itself (a run-time value
    /// cell, a file's number, a number a member or a packed value holds),
    /// so a reference read off it at an index reads the number and a write
    /// through that reference lands in the variable. The same set again
    /// while it holds that place alone, as [`Vm::set_of_one`]'s; a member's
    /// or a packed value's place is a fresh set each write, as its
    /// reference read is a fresh place. Anything else makes none.
    fn set_of_number(&mut self, v: Value) -> Option<u32> {
        let key = match v {
            Value::Cell(c) if self.cells.get(c as usize)?.kind == CellKind::Value => {
                Some(Lone::Cell(c))
            }
            Value::Object(o)
                if self.program.global_of(o).is_some_and(|g| {
                    matches!(self.program.globals[g as usize].1, Global::Number(_))
                }) =>
            {
                Some(Lone::Object(o))
            }
            Value::Bound(_) => None,
            _ => return None,
        };
        if let Some(key) = key
            && let Some(&s) = self.lone.get(&key)
            && self.sets[s as usize].elems.as_slice() == [v]
        {
            return Some(s);
        }
        let elem = self.program.find_sym("valueinfo").map(Contents::Class);
        self.sets.push(SetObj {
            elems: vec![v],
            elem,
            next: 0,
        });
        let s = (self.sets.len() - 1) as u32;
        if let Some(key) = key {
            self.lone.insert(key, s);
        }
        Some(s)
    }

    fn copy_struct(&mut self, src: u32, dst: u32, depth: u32) {
        if src == dst || depth > MAX_DEPTH {
            return;
        }
        let pairs: Vec<(u32, u32)> = self.structs[src as usize]
            .fields
            .iter()
            .filter_map(|(n, c)| {
                self.structs[dst as usize]
                    .fields
                    .iter()
                    .find(|(m, _)| m == n)
                    .map(|(_, d)| (*c, *d))
            })
            .collect();
        for (from, to) in pairs {
            let v = self.cells[from as usize].value;
            self.write_cell(to, v, depth + 1);
        }
    }

    /// A variable back to its declaration's default, in place.
    fn reset_cell(&mut self, c: u32, depth: u32) {
        if depth > MAX_DEPTH {
            return;
        }
        match (self.cells[c as usize].kind, self.cells[c as usize].value) {
            (CellKind::Set, Value::Set(s)) => self.sets[s as usize].elems.clear(),
            (CellKind::Structure, Value::Struct(s)) => {
                let fields: Vec<u32> = self.structs[s as usize]
                    .fields
                    .iter()
                    .map(|f| f.1)
                    .collect();
                for f in fields {
                    self.reset_cell(f, depth + 1);
                }
            }
            (CellKind::Value, _) => self.cells[c as usize].value = Value::Int(0),
            (CellKind::Reference | CellKind::SetReference, _) => {
                self.cells[c as usize].value = Value::Null
            }
            _ => {}
        }
    }

    /// A structure copied whole: its own cells, its structures and sets
    /// copied too.
    fn clone_struct(&mut self, src: u32, depth: u32) -> Result<u32, Fault> {
        if depth > MAX_DEPTH {
            return unsupported(format!("structures nested past {MAX_DEPTH}"));
        }
        let fields = self.structs[src as usize].fields.clone();
        let def = self.structs[src as usize].def;
        let mut copied = Vec::with_capacity(fields.len());
        for (name, c) in fields {
            let cell = self.cells[c as usize].clone();
            let value = match (cell.kind, cell.value) {
                (CellKind::Structure, Value::Struct(s)) => {
                    Value::Struct(self.clone_struct(s, depth + 1)?)
                }
                (CellKind::Set, Value::Set(s)) => Value::Set(self.clone_set(s, depth + 1)?),
                (_, v) => v,
            };
            self.cells.push(Cell {
                kind: cell.kind,
                value,
                origin: None,
            });
            copied.push((name, (self.cells.len() - 1) as u32));
        }
        self.structs.push(StructObj {
            fields: copied,
            def,
        });
        Ok((self.structs.len() - 1) as u32)
    }

    /// A set copied: its members as they are (references stay references).
    fn clone_set(&mut self, src: u32, depth: u32) -> Result<u32, Fault> {
        if depth > MAX_DEPTH {
            return unsupported(format!("sets nested past {MAX_DEPTH}"));
        }
        let set = self.sets[src as usize].clone();
        self.sets.push(set);
        Ok((self.sets.len() - 1) as u32)
    }

    /// A fresh set of `elements`, each number, colour or screen position
    /// in a value cell of its own (as a set of numbers a script grows holds
    /// them), anything else as itself; a set of `ValueInfo`, so a script
    /// growing it (`Text - String Concatenate` grows `value set`) gets
    /// number cells it can write through, not nulls, and one writing a
    /// letter's colour through a reference to an element of a text colour
    /// converter's `color set` (`UI.ai`'s text keyframers) writes its cell
    /// (openspec AT.44: held raw, the write stopped).
    fn set_of(&mut self, elements: &[Value]) -> Result<u32, Fault> {
        let mut elems = Vec::with_capacity(elements.len());
        for &e in elements {
            elems.push(
                if e.is_number() || matches!(e, Value::Color(_) | Value::Screen(_)) {
                    let cell = self.new_cell(
                        Decl {
                            container: Container::Value,
                            contents: Contents::None,
                        },
                        None,
                        0,
                    )?;
                    self.cells[cell as usize].value = e;
                    Value::Cell(cell)
                } else {
                    e
                },
            );
        }
        let elem = self.program.find_sym("valueinfo").map(Contents::Class);
        self.sets.push(SetObj {
            elems,
            elem,
            next: 0,
        });
        Ok((self.sets.len() - 1) as u32)
    }

    /// `count` written: shorter drops the tail, longer appends fresh default
    /// elements of the set's element type.
    fn resize(&mut self, s: u32, n: usize, host: &mut dyn Host) -> Result<(), Fault> {
        let len = self.sets[s as usize].elems.len();
        if n <= len {
            self.sets[s as usize].elems.truncate(n);
            return Ok(());
        }
        if n - len > self.config.budget as usize {
            return unsupported(format!("count grown by {} in one write", n - len));
        }
        let elem = self.sets[s as usize].elem.unwrap_or(Contents::None);
        for _ in len..n {
            let v = match elem {
                Contents::Def(d) => self.new_struct(d, 0)?.map_or(Value::Null, Value::Struct),
                Contents::Class(c) => {
                    let container = match self.program.sym(c) {
                        "valueinfo" | "scriptscreeninfo" | "scriptcolorinfo" => {
                            Some(Container::Value)
                        }
                        "scriptreference" | "placementreference" => Some(Container::Reference),
                        _ => None,
                    };
                    match container {
                        Some(container) => {
                            let cell = self.new_cell(
                                Decl {
                                    container,
                                    contents: Contents::None,
                                },
                                None,
                                0,
                            )?;
                            match self.program.sym(c) {
                                "scriptscreeninfo" => {
                                    self.cells[cell as usize].value = Value::Screen(0)
                                }
                                "scriptcolorinfo" => {
                                    self.cells[cell as usize].value = Value::Color(0)
                                }
                                _ => {}
                            }
                            Value::Cell(cell)
                        }
                        // An engine object: a fresh one from the host.
                        None => {
                            let class = self.program.sym(c).to_owned();
                            host.make(&class).unwrap_or(Value::Null)
                        }
                    }
                }
                _ => Value::Null,
            };
            self.sets[s as usize].elems.push(v);
        }
        Ok(())
    }

    /// Combine codes 0-5 (crate docs, Variables, structures and sets).
    fn combine(&mut self, dst: u32, v: Value, code: u32) -> Result<(), Fault> {
        if code > 5 {
            return unsupported(format!("set combine code {code}"));
        }
        let src = match self.materialize(v) {
            Value::Null => return Ok(()),
            Value::Set(src) => Some(src),
            _ => None,
        };
        match src {
            Some(src) => {
                let from = self.sets[src as usize].elems.clone();
                let to = &mut self.sets[dst as usize].elems;
                match code {
                    0 if to.is_empty() => *to = from,
                    0 => {
                        for e in from {
                            if !to.contains(&e) {
                                to.push(e);
                            }
                        }
                    }
                    1 | 5 if src == dst => to.clear(),
                    1 => {
                        for e in from.iter().rev() {
                            if let Some(p) = to.iter().rposition(|x| x == e) {
                                to.remove(p);
                            }
                        }
                    }
                    5 => to.retain(|x| !from.contains(x)),
                    2 => to.retain(|x| from.contains(x)),
                    3 => *to = from,
                    _ => to.extend(from),
                }
            }
            None => {
                let to = &mut self.sets[dst as usize].elems;
                match code {
                    0 => {
                        if !to.contains(&v) {
                            to.push(v);
                        }
                    }
                    1 => {
                        if let Some(p) = to.iter().position(|x| *x == v) {
                            to.remove(p);
                        }
                    }
                    5 => to.retain(|x| *x != v),
                    2 => {
                        let had = to.contains(&v);
                        to.clear();
                        if had {
                            to.push(v);
                        }
                    }
                    3 => {
                        to.clear();
                        to.push(v);
                    }
                    _ => to.push(v),
                }
            }
        }
        Ok(())
    }

    /// `if member`: one value, codes 0, 2 and 3 a member and 1 not; a set,
    /// 0 all, 1 none, 2 any, 3 all counting repeats.
    fn membership(&self, s: u32, v: Value, code: u32) -> bool {
        let set = &self.sets[s as usize].elems;
        match self.peek(v) {
            Value::Set(r) => {
                let rs = &self.sets[r as usize].elems;
                match code {
                    // An empty set is in no set (openspec AS.57, a reading):
                    // level 214's tool spawner fills a set from the two
                    // players' carried-object references and spawns its bomb
                    // only once no bomb is among them, which an empty set
                    // passing an all-check would stop for good.
                    0 => !rs.is_empty() && rs.iter().all(|x| set.contains(x)),
                    1 => !rs.is_empty() && !rs.iter().any(|x| set.contains(x)),
                    2 => rs.iter().any(|x| set.contains(x)),
                    3 => {
                        !rs.is_empty()
                            && rs.iter().all(|x| {
                                set.iter().filter(|y| *y == x).count()
                                    >= rs.iter().filter(|y| *y == x).count()
                            })
                    }
                    _ => false,
                }
            }
            _ => {
                let member = set.contains(&v);
                match code {
                    0 | 2 | 3 => member,
                    1 => !member,
                    _ => false,
                }
            }
        }
    }
}

/// A part of a packed value, the members that read and write one (aj-vm's
/// member table and the EBOOT's accessors as read): a screen position is two
/// 12.4 fixed-point halves, x the high one (a word off the disc swapped into
/// this order as it's read, `program::file_screen`); a colour is RGBA, red
/// the high byte and alpha the low one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Packed {
    ScreenX,
    ScreenY,
    Red,
    Green,
    Blue,
    Alpha,
}

impl Packed {
    const ALL: [(&'static str, &'static str, Packed); 6] = [
        ("screenmeasurement", "x", Packed::ScreenX),
        ("screenmeasurement", "y", Packed::ScreenY),
        ("colormeasurement", "red", Packed::Red),
        ("colormeasurement", "green", Packed::Green),
        ("colormeasurement", "blue", Packed::Blue),
        ("colormeasurement", "alpha", Packed::Alpha),
    ];

    fn of(m: MemberId) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(ns, n, _)| MemberId::named(ns, n) == m)
            .map(|(.., p)| *p)
    }

    fn screen(self) -> bool {
        matches!(self, Packed::ScreenX | Packed::ScreenY)
    }

    /// The packed word `whole` holds: its own kind, or a number cell not
    /// yet written (0).
    fn word(self, whole: Value) -> Option<u32> {
        match (self.screen(), whole) {
            (true, Value::Screen(w)) | (false, Value::Color(w)) => Some(w),
            (_, Value::Int(0)) => Some(0),
            _ => None,
        }
    }

    fn shift(self) -> u32 {
        match self {
            Packed::ScreenX => 16,
            Packed::ScreenY => 0,
            Packed::Red => 24,
            Packed::Green => 16,
            Packed::Blue => 8,
            Packed::Alpha => 0,
        }
    }

    fn get(self, w: u32) -> Value {
        if self.screen() {
            let half = (w >> self.shift()) as u16 as i16;
            Value::Float(f32::from(half) * 0.0625)
        } else {
            Value::Int(((w >> self.shift()) & 0xFF) as i32)
        }
    }

    /// A write's number for this part: a screen half in sixteenths,
    /// truncated; a colour byte clamped to 0-255 (its registered range).
    fn convert(self, v: Value) -> Option<u32> {
        if self.screen() {
            let f = v.as_f32()?;
            Some(u32::from(crate::value::truncate(f * 16.0) as i16 as u16))
        } else {
            Some(v.as_i32()?.clamp(0, 255) as u32)
        }
    }

    fn set(self, w: u32, part: u32) -> Value {
        let mask = if self.screen() { 0xFFFF } else { 0xFF } << self.shift();
        let w = (w & !mask) | ((part << self.shift()) & mask);
        if self.screen() {
            Value::Screen(w)
        } else {
            Value::Color(w)
        }
    }
}

/// Whether `op` sits in `def`'s own INTERFACE: the block of the op right
/// after the definition's position, as every definition on the disc lays
/// it out. A stub (no position) declares nothing.
fn declares(program: &Program, def: DefId, op: OpId) -> bool {
    let Some((sid, pos)) = program.defs.get(def as usize).and_then(|d| d.placed) else {
        return false;
    };
    let Some(ops) = program.scripts.get(sid as usize).map(|s| &s.ops) else {
        return false;
    };
    let pos = pos as usize;
    let Some(&iface) = ops.get(pos + 1) else {
        return false;
    };
    if program.ops[iface as usize] != Ins::Interface {
        return false;
    }
    let n = program.branch(iface) as usize;
    ops.get(pos + 2..=pos + 1 + n)
        .is_some_and(|params| params.contains(&op))
}

/// The parameter `def`'s own INTERFACE declares under `name`, any case.
/// The parameters `def`'s own INTERFACE declares, in order: none for a
/// definition no list places or one without an INTERFACE.
fn interface_params(program: &Program, def: DefId) -> Vec<Param> {
    let Some((sid, pos)) = program.defs.get(def as usize).and_then(|d| d.placed) else {
        return Vec::new();
    };
    let Some(ops) = program.scripts.get(sid as usize).map(|s| &s.ops) else {
        return Vec::new();
    };
    let pos = pos as usize;
    let Some(&iface) = ops.get(pos + 1) else {
        return Vec::new();
    };
    if program.ops[iface as usize] != Ins::Interface {
        return Vec::new();
    }
    let n = program.branch(iface) as usize;
    ops.get(pos + 2..=pos + 1 + n)
        .unwrap_or_default()
        .iter()
        .filter_map(|&o| match &program.ops[o as usize] {
            Ins::Parameter(p) => Some(*p),
            _ => None,
        })
        .collect()
}

fn own_parameter(program: &Program, def: DefId, name: &str) -> Option<Param> {
    let (sid, pos) = program.defs.get(def as usize)?.placed?;
    let ops = &program.scripts.get(sid as usize)?.ops;
    let pos = pos as usize;
    let &iface = ops.get(pos + 1)?;
    if program.ops[iface as usize] != Ins::Interface {
        return None;
    }
    let n = program.branch(iface) as usize;
    ops.get(pos + 2..=pos + 1 + n)?
        .iter()
        .find_map(|&o| match &program.ops[o as usize] {
            Ins::Parameter(p) if program.sym(p.name).eq_ignore_ascii_case(name) => Some(*p),
            _ => None,
        })
}

/// The callee's name for a parameter: its own, else the one the callee's
/// INTERFACE gives the same id.
fn param_name(
    program: &Program,
    frames: &IdMap<DefId, IdMap<Sym, u32>>,
    def: DefId,
    p: &Param,
) -> Sym {
    if frames.get(&def).is_some_and(|f| f.contains_key(&p.name)) || p.id == 0 {
        return p.name;
    }
    let Some((sid, pos)) = program.defs[def as usize].placed else {
        return p.name;
    };
    let ops = &program.scripts[sid as usize].ops;
    let Some(&iface) = ops.get(pos as usize + 1) else {
        return p.name;
    };
    let n = program.branch(iface) as usize;
    let mut by_id = None;
    for q in pos as usize + 2..=pos as usize + 1 + n {
        if let Some(&o) = ops.get(q)
            && let Ins::Parameter(own) = &program.ops[o as usize]
        {
            if own.name == p.name {
                return p.name;
            }
            if own.id == p.id {
                by_id = Some(own.name);
            }
        }
    }
    by_id.unwrap_or(p.name)
}

impl Run {
    /// The running placement as a value, which `find subset` leaves out.
    fn receiver_placement(&self, placements: &[Placement]) -> Option<Value> {
        let id = self.placement?;
        placements.get(id as usize).map(|p| Value::Entity(p.handle))
    }
}
