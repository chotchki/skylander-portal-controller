//! The interpreter's unit tests (AH.14), on scripts built in code with
//! AH.13's op-graph writer: every flow rule, the comparison codes through
//! the VM, a cast, single-precision order, strict and play mode, value
//! cells, the budget, macros, sets and the whitelist. The stall detector's
//! are in `stall`, the pure arithmetic's in `value`.

use std::sync::Arc;

use guac_formats::igz::builder::IgzBuilder;
use guac_formats::igz::{Igz, Location};
use guac_formats::script::builder::{El, Writer};
use guac_formats::script::{Class, Graph, StackClass};

use crate::*;

mod creatures;
mod embed;
mod hero;
mod init;
mod levels;
mod loot;
mod order;
mod reach;
mod route;
mod shutdown;
mod slides;
mod span;

const INT: &str = "IntMeasurement";
const HANDLE: Handle = 0x51;

fn program(build: impl FnOnce(&mut Writer<'_>)) -> Arc<Program> {
    let mut b = IgzBuilder::new();
    build(&mut Writer::new(&mut b));
    let bytes = b.build();
    let igz = Igz::parse(&bytes).expect("parse");
    let graph = Graph::read(&igz).expect("graph");
    let unit = Unit {
        name: "test",
        role: Role::Other,
        igz: &igz,
        graph: &graph,
    };
    Arc::new(Program::link(&[unit]).expect("link"))
}

fn var(w: &mut Writer<'_>, name: &str) -> Location {
    w.variable(name, "ValueInfo", Some(INT))
}

fn read(w: &mut Writer<'_>, v: Location) -> Location {
    w.rhs(INT, &[El::Local(v)])
}

/// A script: PRESCRIPT holding STARTUP, SHUTDOWN, MACROS and then its own
/// ops, then the behaviours. Returns its info, which [`Writer::declare`]
/// gives the locals its `_masterVarList` declares.
fn frame(
    w: &mut Writer<'_>,
    startup: impl FnOnce(&mut Writer<'_>),
    shutdown: impl FnOnce(&mut Writer<'_>),
    macros: impl FnOnce(&mut Writer<'_>),
    prescript: impl FnOnce(&mut Writer<'_>),
    behaviours: impl FnOnce(&mut Writer<'_>),
) -> Location {
    let (pre, _) = w.open(Class::PreScript, "PRESCRIPT");
    let (start, _) = w.open(Class::StartUp, "STARTUP");
    startup(w);
    w.end_block(start);
    let (shut, _) = w.open(Class::ShutDown, "SHUTDOWN");
    shutdown(w);
    w.end_block(shut);
    let (section, _) = w.open(Class::MacroSection, "MACROS");
    macros(w);
    w.end_block(section);
    prescript(w);
    w.end_block(pre);
    behaviours(w);
    w.end("C:/tfb/Content/Levels/Synthetic/Test.ai")
}

/// A script that is one behaviour, `idle`, after an empty frame. Returns its
/// info ([`frame`]).
fn idle(
    w: &mut Writer<'_>,
    startup: impl FnOnce(&mut Writer<'_>),
    body: impl FnOnce(&mut Writer<'_>),
) -> Location {
    frame(
        w,
        startup,
        |_| {},
        |_| {},
        |_| {},
        |w| {
            let b = w.behaviour("idle");
            body(w);
            w.end_block(b);
        },
    )
}

/// `if <var> <relation> <rhs>`, its block left open: position and op.
fn check(w: &mut Writer<'_>, v: Location, relation: u32, rhs: Location) -> (usize, Location) {
    let lhs = w.value(&[El::Local(v)]);
    let (p, o) = w.open(Class::CheckValue, "if");
    w.refer(o, 0x1C, lhs);
    w.word(o, 0x20, relation);
    w.refer(o, 0x24, rhs);
    (p, o)
}

fn branch(w: &mut Writer<'_>, op: Location, n: u16) {
    w.half(op, 0x1A, n);
}

/// `use macro <def>` with `args`, then `after` as its after-return code.
fn call_then(
    w: &mut Writer<'_>,
    def: Location,
    args: &[(&str, Location)],
    after: impl FnOnce(&mut Writer<'_>),
) {
    let np = w.group(&[El::Local(def)], None);
    let (p, o) = w.open(Class::UseMacro, "use macro");
    w.refer(o, 0x1C, np);
    let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
    for (name, rhs) in args {
        let param = parameter(w, name, def);
        w.refer(param, 0x30, *rhs);
        w.push(param);
    }
    let enter = w.flow(Class::FlowMacro);
    w.push(enter);
    w.close(iface);
    after(w);
    w.end_block(p);
}

/// A number parameter named `name` binding into `def`, at no position.
fn parameter(w: &mut Writer<'_>, name: &str, def: Location) -> Location {
    let o = w.op(Class::MacroParameter, "parameter");
    w.text(o, 0x1C, name);
    w.class_word(o, 0x20, "ValueInfo");
    w.word(o, 0x28, u32::MAX);
    w.refer(o, 0x38, def);
    o
}

fn reset(w: &mut Writer<'_>, path: &[El<'_>]) {
    let np = w.group(path, None);
    let o = w.op(Class::Reset, "reset");
    w.refer(o, 0x1C, np);
    w.push(o);
}

fn int_cell() -> MemberSpec {
    MemberSpec::new(Kind::Int, 0.0, 0.0)
}

fn config(mode: Mode, cells: &[&str]) -> Config {
    let mut c = Config::new(mode);
    for name in cells {
        c.members.value_cell("test", name, int_cell());
    }
    c
}

fn cell(vm: &Vm, name: &str) -> Option<Value> {
    vm.value_cell(None, MemberId::named("test", name))
}

/// A host modelling no member and answering every world op "no target".
struct Bare;

impl Host for Bare {
    fn get(&mut self, _: &Access) -> Result<Value, HostFault> {
        Err(HostFault::Unmodelled)
    }
    fn set(&mut self, _: &Access, _: Value) -> Result<(), HostFault> {
        Err(HostFault::Unmodelled)
    }
    fn reset(&mut self, _: &Access) -> Result<(), HostFault> {
        Err(HostFault::Unmodelled)
    }
    fn draw(&mut self) -> u32 {
        0
    }
}

/// [`Bare`], drawing from a seeded generator.
struct Rolling(Generator);

impl Host for Rolling {
    fn get(&mut self, _: &Access) -> Result<Value, HostFault> {
        Err(HostFault::Unmodelled)
    }
    fn set(&mut self, _: &Access, _: Value) -> Result<(), HostFault> {
        Err(HostFault::Unmodelled)
    }
    fn reset(&mut self, _: &Access) -> Result<(), HostFault> {
        Err(HostFault::Unmodelled)
    }
    fn draw(&mut self) -> u32 {
        self.0.next_u32()
    }
}

fn run(program: &Arc<Program>, config: Config, ticks: usize) -> (Vm, PlacementId) {
    let mut vm = Vm::new(program.clone(), config);
    let id = vm.add(HANDLE, "Thing", 0);
    for _ in 0..ticks {
        vm.tick(id, &mut Bare).unwrap_or_else(|h| panic!("{h}"));
    }
    (vm, id)
}

#[test]
fn an_else_if_chain_whose_inner_check_crosses_its_blocks_end() {
    for (x, want) in [(1, 10), (2, 20), (3, 30)] {
        let p = program(|w| {
            let xv = var(w, "x");
            let r = var(w, "r");
            let after = var(w, "after");
            idle(
                w,
                |w| {
                    let lit = w.int(x);
                    w.set(&[El::Local(xv)], lit);
                },
                |w| {
                    // 1: if x == 1 [2]   2: r = 10   3: else [2]
                    // 4: if x == 2 [2]   5: r = 20   6: else [1]
                    // 7: r = 30          8: inc after
                    // The inner check's block (5-6) runs past the outer
                    // else's (4-5): only a counter stepping the list gets it
                    // right.
                    let one = w.int(1);
                    let (_, c1) = check(w, xv, 1, one);
                    let ten = w.int(10);
                    w.set(&[El::Local(r)], ten);
                    let (_, e1) = w.open(Class::Skip, "else");
                    let two = w.int(2);
                    let (_, c2) = check(w, xv, 1, two);
                    let twenty = w.int(20);
                    w.set(&[El::Local(r)], twenty);
                    let (_, e2) = w.open(Class::Skip, "else");
                    let thirty = w.int(30);
                    w.set(&[El::Local(r)], thirty);
                    w.inc(&[El::Local(after)]);
                    branch(w, c1, 2);
                    branch(w, e1, 2);
                    branch(w, c2, 2);
                    branch(w, e2, 1);
                },
            );
        });
        let (mut vm, id) = run(&p, Config::new(Mode::Strict), 1);
        assert_eq!(vm.local(id, "r"), Some(Value::Int(want)), "x = {x}");
        assert_eq!(vm.local(id, "after"), Some(Value::Int(1)));
        // The blocks it left behind are gone: the next tick is whole.
        vm.tick(id, &mut Bare).unwrap();
        assert_eq!(vm.local(id, "after"), Some(Value::Int(2)));
    }
}

#[test]
fn a_skip_out_of_a_loop_breaks_it() {
    let p = program(|w| {
        let count = var(w, "count");
        let after = var(w, "after");
        idle(
            w,
            |_| {},
            |w| {
                // 1: loop 5 [4]  2: inc count  3: if count >= 3 [1]
                // 4: skip [1] (past the loop's flow)  5: flow  6: inc after
                let five = w.int(5);
                let (_, l) = w.open(Class::LoopValue, "loop value|||loop index");
                w.refer(l, 0x20, five);
                w.inc(&[El::Local(count)]);
                let three = w.int(3);
                let (_, c) = check(w, count, 2, three);
                let (_, s) = w.open(Class::Skip, "else");
                let flow = w.flow(Class::FlowLoop);
                w.push(flow);
                w.inc(&[El::Local(after)]);
                branch(w, l, 4);
                branch(w, c, 1);
                branch(w, s, 1);
            },
        );
    });
    let (mut vm, id) = run(&p, Config::new(Mode::Strict), 1);
    assert_eq!(vm.local(id, "count"), Some(Value::Int(3)));
    assert_eq!(vm.local(id, "after"), Some(Value::Int(1)));
    // Next tick count is already 3: one pass, then the break.
    vm.tick(id, &mut Bare).unwrap();
    assert_eq!(vm.local(id, "count"), Some(Value::Int(4)));
    assert_eq!(vm.local(id, "after"), Some(Value::Int(2)));
}

#[test]
fn a_macro_called_while_it_runs_is_skipped_whole() {
    let p = program(|w| {
        let m = w.op(Class::DefineMacro, "Recurse");
        let n = w.op(Class::DefineMacro, "Other");
        frame(
            w,
            |_| {},
            |_| {},
            |w| {
                // M: inc entries; call M (after: inc inner); call N; inc outer
                let at = w.push(m);
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                w.inc(&[El::Member("test", "entries")]);
                call_then(w, m, &[], |w| {
                    w.inc(&[El::Member("test", "inner")]);
                });
                w.call(n, &[]);
                w.inc(&[El::Member("test", "outer")]);
                w.end_block(at);
                // N: inc n; call M (M is running: skipped)
                let at = w.push(n);
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                w.inc(&[El::Member("test", "n")]);
                w.call(m, &[]);
                w.end_block(at);
            },
            |_| {},
            |w| {
                let b = w.behaviour("idle");
                w.call(m, &[]);
                w.end_block(b);
            },
        );
    });
    let (vm, _) = run(
        &p,
        config(Mode::Strict, &["entries", "inner", "outer", "n"]),
        1,
    );
    assert_eq!(cell(&vm, "entries"), Some(Value::Int(1)));
    assert_eq!(cell(&vm, "n"), Some(Value::Int(1)));
    assert_eq!(cell(&vm, "outer"), Some(Value::Int(1)));
    assert_eq!(
        cell(&vm, "inner"),
        None,
        "the skipped call's after-return code never ran"
    );
    let skipped = vm
        .log()
        .iter()
        .filter(|l| l.text.contains("is running"))
        .count();
    assert_eq!(skipped, 2, "{:?}", vm.log());
}

#[test]
fn a_call_binds_by_name_returns_through_its_frame_and_resets_it() {
    let p = program(|w| {
        let a = var(w, "a");
        let b = var(w, "b");
        let result = var(w, "result");
        let sum = var(w, "sum");
        let def = std::cell::Cell::new(None);
        frame(
            w,
            |_| {},
            |_| {},
            |w| {
                // Add(a, b): result = a + b; flow end; result = 999
                let zero = w.int(0);
                let (at, d) = w.define("Add", &[("a", zero), ("b", zero)]);
                let ra = read(w, a);
                let rb = read(w, b);
                let plus = w.expr(ra, Some((0, rb)));
                w.set(&[El::Local(result)], plus);
                w.flow_end();
                let never = w.int(999);
                w.set(&[El::Local(result)], never);
                w.end_block(at);
                def.set(Some(d));
            },
            |_| {},
            |w| {
                let d = def.get().unwrap();
                let bh = w.behaviour("idle");
                let two = w.int(2);
                let three = w.int(3);
                // The after-return code reads the callee's result.
                let ret = parameter(w, "result", d);
                call_then(w, d, &[("a", two), ("b", three)], |w| {
                    let r = w.rhs(INT, &[El::Local(ret)]);
                    w.set(&[El::Local(sum)], r);
                });
                // b left out: it reads 0, the first call's 3 reset.
                let four = w.int(4);
                let ret2 = parameter(w, "result", d);
                call_then(w, d, &[("a", four)], |w| {
                    let r = w.rhs(INT, &[El::Local(ret2)]);
                    let s2 = w.variable("sum2", "ValueInfo", Some(INT));
                    w.set(&[El::Local(s2)], r);
                });
                w.end_block(bh);
            },
        );
    });
    let (vm, id) = run(&p, Config::new(Mode::Strict), 1);
    assert_eq!(vm.local(id, "sum"), Some(Value::Int(5)));
    assert_eq!(vm.local(id, "sum2"), Some(Value::Int(4)));
    let add = vm.program().macro_named("Add").unwrap();
    assert_eq!(
        vm.frame(add, "result"),
        Some(Value::Int(0)),
        "reset once the use block closed"
    );
    assert_eq!(vm.frame(add, "b"), Some(Value::Int(0)));
}

/// A host that answers the macro `Add` when `take` holds, keeping each
/// call's name and arguments.
struct Answering {
    take: bool,
    asked: Vec<(String, Vec<(String, Value)>)>,
}

impl Host for Answering {
    fn get(&mut self, _: &Access) -> Result<Value, HostFault> {
        Err(HostFault::Unmodelled)
    }
    fn set(&mut self, _: &Access, _: Value) -> Result<(), HostFault> {
        Err(HostFault::Unmodelled)
    }
    fn reset(&mut self, _: &Access) -> Result<(), HostFault> {
        Err(HostFault::Unmodelled)
    }
    fn draw(&mut self) -> u32 {
        0
    }
    fn answer(&mut self, name: &str, args: &[(&str, Value)]) -> bool {
        self.asked.push((
            name.to_owned(),
            args.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect(),
        ));
        self.take
    }
}

/// `Add(a, b)` writing `result = a + b`, called with a = 2 and b left out,
/// its result read back into `sum`, then `after` set.
fn answered_program() -> Arc<Program> {
    program(|w| {
        let a = var(w, "a");
        let b = var(w, "b");
        let result = var(w, "result");
        let sum = var(w, "sum");
        let after = var(w, "after");
        let def = std::cell::Cell::new(None);
        frame(
            w,
            |_| {},
            |_| {},
            |w| {
                let zero = w.int(0);
                let (at, d) = w.define("Add", &[("a", zero), ("b", zero)]);
                let ra = read(w, a);
                let rb = read(w, b);
                let plus = w.expr(ra, Some((0, rb)));
                w.set(&[El::Local(result)], plus);
                w.end_block(at);
                def.set(Some(d));
            },
            |_| {},
            |w| {
                let d = def.get().unwrap();
                let bh = w.behaviour("idle");
                let two = w.int(2);
                let ret = parameter(w, "result", d);
                call_then(w, d, &[("a", two)], |w| {
                    let r = w.rhs(INT, &[El::Local(ret)]);
                    w.set(&[El::Local(sum)], r);
                });
                let seven = w.int(7);
                w.set(&[El::Local(after)], seven);
                w.end_block(bh);
            },
        );
    })
}

#[test]
fn a_call_the_host_answers_skips_its_body_and_runs_on() {
    let p = answered_program();
    let mut config = Config::new(Mode::Strict);
    config.answered = vec!["add".to_owned()];
    let mut vm = Vm::new(p.clone(), config);
    let id = vm.add(HANDLE, "Thing", 0);
    let mut host = Answering {
        take: true,
        asked: Vec::new(),
    };
    vm.tick(id, &mut host).unwrap_or_else(|h| panic!("{h}"));
    // Asked once, by its display name, with its INTERFACE's parameters in
    // order as the call bound them (b left out reads 0).
    assert_eq!(host.asked.len(), 1, "{:?}", host.asked);
    let (name, args) = &host.asked[0];
    assert_eq!(name, "Add");
    assert_eq!(
        args,
        &vec![
            ("a".to_owned(), Value::Int(2)),
            ("b".to_owned(), Value::Int(0))
        ]
    );
    // The body never ran: the after-return code read its result at its
    // default, and the script ran on past the use block.
    assert_eq!(vm.local(id, "sum"), Some(Value::Int(0)), "the body ran");
    assert_eq!(vm.local(id, "after"), Some(Value::Int(7)));
    let add = p.macro_named("Add").unwrap();
    assert_eq!(vm.frame(add, "a"), Some(Value::Int(0)), "reset once closed");
}

#[test]
fn a_call_the_host_declines_or_isnt_asked_runs_its_body() {
    let p = answered_program();
    for (answered, take, asked) in [(true, false, 1), (false, true, 0)] {
        let mut config = Config::new(Mode::Strict);
        if answered {
            config.answered = vec!["Add".to_owned()];
        }
        let mut vm = Vm::new(p.clone(), config);
        let id = vm.add(HANDLE, "Thing", 0);
        let mut host = Answering {
            take,
            asked: Vec::new(),
        };
        vm.tick(id, &mut host).unwrap_or_else(|h| panic!("{h}"));
        assert_eq!(host.asked.len(), asked, "{answered} {take}");
        assert_eq!(vm.local(id, "sum"), Some(Value::Int(2)), "{answered}");
        assert_eq!(vm.local(id, "after"), Some(Value::Int(7)), "{answered}");
    }
}

/// `set [set] <set> add <element>` (`OpChangeMembership` code 0).
fn add_to(w: &mut Writer<'_>, set: Location, element: &[El<'_>]) {
    let lhs = w.stack(StackClass::Set, &[El::Local(set)]);
    let rhs = w.group(element, None);
    let o = w.op(Class::ChangeMembership, "set [set]||to");
    w.refer(o, 0x1C, lhs);
    w.word(o, 0x20, 0);
    w.refer(o, 0x24, rhs);
    w.push(o);
}

/// A set parameter named `name` binding into `def`, at no position.
fn set_parameter(w: &mut Writer<'_>, name: &str, def: Location) -> Location {
    let o = w.op(Class::MacroParameter, "parameter");
    w.text(o, 0x1C, name);
    w.class_word(o, 0x20, "ScriptSet");
    w.word(o, 0x28, u32::MAX);
    w.refer(o, 0x38, def);
    o
}

#[test]
fn a_parameter_bound_to_its_keeps_its_own_variable() {
    // Macros (openspec AG.171): while a parameter's right side is read,
    // `its` is that parameter. A `find subset` whose right side reads
    // through nothing leaves `its` on its candidate (a structure); a set
    // parameter bound to `its` right after still holds only what the body
    // adds (B), never the candidate (read as it, Giants' `Movement - Add
    // Mover` found a toy table row first in a joined-data lookup and two
    // heroes stood still).
    let lookup = std::cell::Cell::new(None);
    let p = program(|w| {
        let (section, _) = w.open(Class::StructureSection, "STRUCTURES");
        let (tp, thing_ty) = w.open(Class::DefineStructure, "Thing");
        let hp = var(w, "hp");
        w.push(hp);
        w.end_block(tp);
        w.end_block(section);
        w.end("C:/tfb/Synthetic/Types.ai");
        let thing = w.variable("thing", "ScriptStructure", None);
        w.refer(thing, 0x24, thing_ty);
        let candidates = w.variable("candidates", "ScriptSet", None);
        let nothing = w.variable("nothing", "ScriptReference", None);
        let got = w.variable("got", "ScriptSet", None);
        frame(
            w,
            |_| {},
            |_| {},
            |w| {
                // Lookup: B added to the set it returns.
                let (at, d) = w.open(Class::DefineMacro, "Lookup");
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                let found = set_parameter(w, "found", d);
                let zero = w.int(0);
                w.refer(found, 0x30, zero);
                w.push(found);
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                add_to(w, found, &[El::Named("SpriteInfo", "B")]);
                w.end_block(at);
                lookup.set(Some(d));
            },
            |_| {},
            |w| {
                let d = lookup.get().unwrap();
                let bh = w.behaviour("idle");
                add_to(w, candidates, &[El::Local(thing)]);
                // find subset candidates.null.hp == nothing.hp: none
                // matches, and the right side reads through nothing.
                let lhs = w.value(&[El::Local(candidates), El::Null, El::Local(hp)]);
                let through_nothing = w.rhs(INT, &[El::Local(nothing), El::Local(hp)]);
                let rhs = w.expr(through_nothing, None);
                let (at, fs) = w.open(Class::FindSubSet, "find subset|of||||subset");
                w.refer(fs, 0x1C, lhs);
                w.word(fs, 0x20, 1);
                w.refer(fs, 0x24, rhs);
                w.end_block(at);
                // Lookup(found := its), then got gets what it returned.
                let np = w.group(&[El::Local(d)], None);
                let (call, o) = w.open(Class::UseMacro, "use macro");
                w.refer(o, 0x1C, np);
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                let found = set_parameter(w, "found", d);
                let its = w.reference(&[El::Member("abstractscriptgroup", "its")], None);
                w.refer(found, 0x30, its);
                w.push(found);
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                add_to(w, got, &[El::Local(found)]);
                w.end_block(call);
                w.end_block(bh);
            },
        );
    });
    // Script 1: script 0 holds the structure.
    let mut vm = Vm::new(p, Config::new(Mode::Strict));
    let id = vm.add(HANDLE, "Thing", 1);
    vm.tick(id, &mut Bare).unwrap_or_else(|h| panic!("{h}"));
    let candidates = vm.local(id, "candidates").unwrap();
    assert_eq!(vm.set(candidates).map(<[Value]>::len), Some(1));
    let got = vm.local(id, "got").unwrap();
    let names: Vec<String> = vm
        .set(got)
        .unwrap()
        .iter()
        .map(|v| match v {
            Value::Named(_, n) => vm.program().sym(*n).to_owned(),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(names, ["b"], "what the body added, and only that");
}

#[test]
fn a_specialization_reads_its_bases_parameters_from_its_own_frame() {
    let p = program(|w| {
        let base = w.op(Class::DefineMacro, "Get Save Param");
        let spec = w.op(Class::DefineMacroSpecialization, "Set Save Param");
        frame(
            w,
            |_| {},
            |_| {},
            |w| {
                let at = w.push(base);
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                let val = parameter(w, "val", base);
                let zero = w.int(0);
                w.refer(val, 0x30, zero);
                w.push(val);
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                w.end_block(at);
                // The specialization's own parameter names the base, as
                // Giants' do; its body reads it.
                let np = w.stack(StackClass::MacroDefinitions, &[El::Local(base)]);
                w.refer(spec, 0x38, np);
                let at = w.push(spec);
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                let own = parameter(w, "val", base);
                let zero = w.int(0);
                w.refer(own, 0x30, zero);
                w.push(own);
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                let r = w.rhs(INT, &[El::Local(own)]);
                w.set(&[El::Member("test", "out")], r);
                w.end_block(at);
            },
            |_| {},
            |w| {
                let b = w.behaviour("idle");
                let five = w.int(5);
                call_then(w, spec, &[("val", five)], |_| {});
                w.end_block(b);
            },
        );
    });
    let (vm, _) = run(&p, config(Mode::Strict, &["out"]), 1);
    assert_eq!(cell(&vm, "out"), Some(Value::Int(5)));
}

#[test]
fn after_return_a_family_reads_its_callees_returned_parameter() {
    // Macros: a family (a base and its specializations) shares its
    // parameter ops, as Giants' `Calc - Sin`, `Calc - Cosine` and `Calc -
    // Tangent` do (AH.60). In a call's after-return code a parameter naming
    // the callee's definition, or the base it specializes, reads the
    // callee's frame, even where the caller declares that parameter too;
    // binding the call's arguments and the caller's own body read its own.
    let p = program(|w| {
        let base = w.op(Class::DefineMacro, "Double");
        let spec = w.op(Class::DefineMacroSpecialization, "Double Plus 100");
        let angle = parameter(w, "angle", base);
        let result = parameter(w, "result", base);
        let scratch = var(w, "scratch");
        let header = |w: &mut Writer<'_>, def: Location| {
            let at = w.push(def);
            let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
            w.push(angle);
            w.push(result);
            let enter = w.flow(Class::FlowMacro);
            w.push(enter);
            w.close(iface);
            at
        };
        frame(
            w,
            |_| {},
            |_| {},
            |w| {
                // Double(angle, result): result = angle * 2.
                let at = header(w, base);
                let a = w.rhs(INT, &[El::Local(angle)]);
                let two = w.int(2);
                let times = w.expr(a, Some((2, two)));
                w.set(&[El::Local(result)], times);
                w.end_block(at);
                // Double Plus 100(angle, result), the same parameter ops:
                // Double(angle = angle + 1), after it test.after = result
                // and scratch = result; then result = scratch + 100.
                let np = w.stack(StackClass::MacroDefinitions, &[El::Local(base)]);
                w.refer(spec, 0x38, np);
                let at = header(w, spec);
                let a = w.rhs(INT, &[El::Local(angle)]);
                let one = w.int(1);
                let plus = w.expr(a, Some((0, one)));
                call_then(w, base, &[("angle", plus)], |w| {
                    let r = w.rhs(INT, &[El::Local(result)]);
                    w.set(&[El::Member("test", "after")], r);
                    let r = w.rhs(INT, &[El::Local(result)]);
                    w.set(&[El::Local(scratch)], r);
                });
                let s = w.rhs(INT, &[El::Local(scratch)]);
                let hundred = w.int(100);
                let plus = w.expr(s, Some((0, hundred)));
                w.set(&[El::Local(result)], plus);
                w.end_block(at);
            },
            |_| {},
            |w| {
                let b = w.behaviour("idle");
                let five = w.int(5);
                call_then(w, spec, &[("angle", five)], |w| {
                    let r = w.rhs(INT, &[El::Local(result)]);
                    w.set(&[El::Member("test", "out")], r);
                });
                w.end_block(b);
            },
        );
    });
    let (vm, _) = run(&p, config(Mode::Strict, &["after", "out"]), 1);
    assert_eq!(
        cell(&vm, "after"),
        Some(Value::Int(12)),
        "the callee's result after its return, its argument bound from the caller's angle"
    );
    assert_eq!(
        cell(&vm, "out"),
        Some(Value::Int(112)),
        "the specialization's own result once the nested call closed"
    );
}

#[test]
fn an_embedder_adds_to_a_set_as_a_combine_does() {
    // Openspec AS.139: once, and only to a set.
    let p = program(|w| {
        let things = w.variable("things", "ScriptSet", None);
        idle(
            w,
            |_| {},
            |w| add_to(w, things, &[El::Named("SpriteInfo", "A")]),
        );
    });
    let mut vm = Vm::new(p, Config::new(Mode::Strict));
    let id = vm.add(HANDLE, "Thing", 0);
    vm.tick(id, &mut Bare).unwrap_or_else(|h| panic!("{h}"));
    let set = vm.local(id, "things").expect("the set");
    assert_eq!(vm.set(set).map(<[Value]>::len), Some(1));
    assert!(vm.set_add(set, Value::Int(5)));
    assert!(vm.set_add(set, Value::Int(5)));
    assert_eq!(vm.set(set).map(<[Value]>::len), Some(2));
    assert!(!vm.set_add(Value::Int(1), Value::Int(5)), "no set");
}

#[test]
fn a_nested_call_binds_what_an_open_specialization_returned() {
    // Macros (openspec AS.139): after a specialization returns, a nested
    // call's argument names the base's parameter: it reads the open
    // specialization's frame, the nested use's own call on top of it, as
    // Giants' `System - Check Level Objective Completed` hands a check's
    // objective on to its on-complete macro.
    let p = program(|w| {
        let base = w.op(Class::DefineMacro, "Check");
        let spec = w.op(Class::DefineMacroSpecialization, "Check Time");
        let then = w.op(Class::DefineMacro, "On Complete");
        let what = parameter(w, "what", base);
        let got = parameter(w, "got", then);
        frame(
            w,
            |_| {},
            |_| {},
            |w| {
                let at = w.push(base);
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                w.push(what);
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                w.end_block(at);
                let np = w.stack(StackClass::MacroDefinitions, &[El::Local(base)]);
                w.refer(spec, 0x38, np);
                let at = w.push(spec);
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                w.push(what);
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                w.end_block(at);
                let at = w.push(then);
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                w.push(got);
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                let r = w.rhs(INT, &[El::Local(got)]);
                w.set(&[El::Member("test", "out")], r);
                w.end_block(at);
            },
            |_| {},
            |w| {
                let b = w.behaviour("idle");
                let five = w.int(5);
                call_then(w, spec, &[("what", five)], |w| {
                    let r = w.rhs(INT, &[El::Local(what)]);
                    call_then(w, then, &[("got", r)], |_| {});
                });
                w.end_block(b);
            },
        );
    });
    let (vm, _) = run(&p, config(Mode::Strict, &["out"]), 1);
    assert_eq!(cell(&vm, "out"), Some(Value::Int(5)));
}

#[test]
fn a_behaviour_switch_applies_next_tick_or_this_tick_from_prescript() {
    for from_prescript in [false, true] {
        let p = program(|w| {
            let battle = w.op(Class::UserBehavior, "Battle");
            frame(
                w,
                |_| {},
                |_| {},
                |_| {},
                |w| {
                    if from_prescript {
                        w.set_behavior(battle);
                    }
                },
                |w| {
                    let idle = w.behaviour("idle");
                    w.inc(&[El::Member("test", "idle")]);
                    if !from_prescript {
                        w.set_behavior(battle);
                    }
                    w.end_block(idle);
                    let b = w.push(battle);
                    w.inc(&[El::Member("test", "battle")]);
                    w.end_block(b);
                },
            );
        });
        let mut vm = Vm::new(p, config(Mode::Strict, &["idle", "battle"]));
        let id = vm.add(HANDLE, "Thing", 0);
        vm.tick(id, &mut Bare).unwrap();
        if from_prescript {
            assert_eq!(cell(&vm, "idle"), None);
            assert_eq!(cell(&vm, "battle"), Some(Value::Int(1)));
        } else {
            assert_eq!(cell(&vm, "idle"), Some(Value::Int(1)));
            assert_eq!(
                cell(&vm, "battle"),
                None,
                "the switch waits for the next tick"
            );
        }
        assert_eq!(vm.behaviour(id), Some("battle"));
        vm.tick(id, &mut Bare).unwrap();
        vm.tick(id, &mut Bare).unwrap();
        let battles = if from_prescript { 3 } else { 2 };
        assert_eq!(cell(&vm, "battle"), Some(Value::Int(battles)));
    }
}

#[test]
fn startup_runs_once_and_a_shutdown_ends_the_tick_then_starts_again() {
    let p = program(|w| {
        frame(
            w,
            |w| {
                w.inc(&[El::Member("test", "starts")]);
            },
            |w| {
                w.inc(&[El::Member("test", "shutdowns")]);
            },
            |_| {},
            |_| {},
            |w| {
                let b = w.behaviour("idle");
                w.inc(&[El::Member("test", "ticks")]);
                w.end_block(b);
            },
        );
    });
    let mut vm = Vm::new(p, config(Mode::Strict, &["starts", "shutdowns", "ticks"]));
    let id = vm.add(HANDLE, "Thing", 0);
    vm.tick(id, &mut Bare).unwrap();
    vm.tick(id, &mut Bare).unwrap();
    assert_eq!(cell(&vm, "starts"), Some(Value::Int(1)));
    assert_eq!(cell(&vm, "ticks"), Some(Value::Int(2)));
    vm.request_shutdown(id);
    vm.tick(id, &mut Bare).unwrap();
    assert_eq!(cell(&vm, "shutdowns"), Some(Value::Int(1)));
    assert_eq!(
        cell(&vm, "ticks"),
        Some(Value::Int(2)),
        "SHUTDOWN ends the tick"
    );
    vm.tick(id, &mut Bare).unwrap();
    assert_eq!(cell(&vm, "starts"), Some(Value::Int(2)), "started again");
    assert_eq!(cell(&vm, "ticks"), Some(Value::Int(3)));
}

#[test]
fn every_comparison_code_at_and_either_side_of_the_tolerance_through_the_vm() {
    let inside = value::TOLERANCE * 0.99;
    let outside = value::TOLERANCE * 2.0;
    let lefts = [
        1.0 - outside,
        1.0 - inside,
        1.0,
        1.0 + inside,
        1.0 + outside,
    ];
    let p = program(|w| {
        let xs: Vec<Location> = (0..lefts.len()).map(|k| var(w, &format!("x{k}"))).collect();
        idle(
            w,
            |w| {
                for (k, x) in xs.iter().enumerate() {
                    let lit = w.float(lefts[k]);
                    w.set(&[El::Local(*x)], lit);
                }
            },
            |w| {
                for code in 0..6u32 {
                    for (k, x) in xs.iter().enumerate() {
                        let one = w.float(1.0);
                        let (at, _) = check(w, *x, code, one);
                        let r = w.variable(&format!("r{code}{k}"), "ValueInfo", Some(INT));
                        let yes = w.int(1);
                        w.set(&[El::Local(r)], yes);
                        w.close(at);
                    }
                }
            },
        );
    });
    let (vm, id) = run(&p, Config::new(Mode::Strict), 1);
    let table: [[bool; 5]; 6] = [
        [true, true, true, true, false],
        [false, true, true, true, false],
        [false, true, true, true, true],
        [true, false, false, false, false],
        [false, false, false, false, true],
        [true, false, false, false, true],
    ];
    for (code, row) in table.iter().enumerate() {
        for (k, held) in row.iter().enumerate() {
            let got = vm.local(id, &format!("r{code}{k}"));
            assert_eq!(got.is_some(), *held, "code {code} with {}", lefts[k]);
        }
    }
}

#[test]
fn a_cast_to_integer_truncates_toward_zero() {
    let p = program(|w| {
        let (a, b, c) = (var(w, "a"), var(w, "b"), var(w, "c"));
        idle(
            w,
            |_| {},
            |w| {
                for (target, f) in [(a, 2.99f32), (b, -2.99)] {
                    let lit = w.float(f);
                    w.set(&[El::Member("system", "cast to integer")], lit);
                    let back = w.rhs(INT, &[El::Member("system", "cast to integer")]);
                    w.set(&[El::Local(target)], back);
                }
                // `Calc - Round Number Up`'s shape: cast(x + 0.99).
                let x = w.float(0.5);
                let up = w.float(0.99);
                let sum = w.expr(x, Some((0, up)));
                w.set(&[El::Member("system", "cast to integer")], sum);
                let back = w.rhs(INT, &[El::Member("system", "cast to integer")]);
                w.set(&[El::Local(c)], back);
            },
        );
    });
    let (vm, id) = run(&p, Config::new(Mode::Strict), 1);
    assert_eq!(vm.local(id, "a"), Some(Value::Int(2)));
    assert_eq!(vm.local(id, "b"), Some(Value::Int(-2)));
    assert_eq!(vm.local(id, "c"), Some(Value::Int(1)));
}

#[test]
fn arithmetic_runs_in_single_precision_in_the_order_written() {
    let p = program(|w| {
        let (big, r, s, q, h) = (
            var(w, "big"),
            var(w, "r"),
            var(w, "s"),
            var(w, "q"),
            var(w, "h"),
        );
        idle(
            w,
            |_| {},
            |w| {
                let lit = w.float(1e8);
                w.set(&[El::Local(big)], lit);
                // (big + 1) - big: 0 in single precision, 1 in double.
                let (b1, b2) = (read(w, big), read(w, big));
                let one = w.int(1);
                let inner = w.expr(b1, Some((0, one)));
                let outer = w.expr(inner, Some((1, b2)));
                w.set(&[El::Local(r)], outer);
                // (big - big) + 1: 1 either way.
                let (b3, b4) = (read(w, big), read(w, big));
                let inner = w.expr(b3, Some((1, b4)));
                let one = w.int(1);
                let outer = w.expr(inner, Some((0, one)));
                w.set(&[El::Local(s)], outer);
                // Integers stay integers; a float makes it a float.
                let (seven, two) = (w.int(7), w.int(2));
                let div = w.expr(seven, Some((3, two)));
                w.set(&[El::Local(q)], div);
                let (seven, two) = (w.int(7), w.float(2.0));
                let div = w.expr(seven, Some((3, two)));
                w.set(&[El::Local(h)], div);
            },
        );
    });
    let (vm, id) = run(&p, Config::new(Mode::Strict), 1);
    assert_eq!(vm.local(id, "r"), Some(Value::Float(0.0)));
    assert_eq!(vm.local(id, "s"), Some(Value::Float(1.0)));
    assert_eq!(vm.local(id, "q"), Some(Value::Int(3)));
    assert_eq!(vm.local(id, "h"), Some(Value::Float(3.5)));
}

/// A division by 0 fails its expression (AH.49; crate docs, Values and
/// arithmetic): the write it feeds drops, so the place keeps what it held,
/// and the check it feeds skips its block whatever its relation; dividing
/// by anything else writes and checks as before. `$math scratch = (walk /
/// idle speed)` at rest is the locomotion's case: the scratch keeps the 0
/// it was set to, and the idle's rate goes to 100 %.
#[test]
fn a_division_by_0_drops_its_write_and_skips_its_check() {
    let p = program(|w| {
        let (q, f, skipped, ran) = (var(w, "q"), var(w, "f"), var(w, "skipped"), var(w, "ran"));
        idle(
            w,
            |_| {},
            |w| {
                let five = w.int(5);
                w.set(&[El::Local(q)], five);
                let (seven, zero) = (w.int(7), w.int(0));
                let div = w.expr(seven, Some((3, zero)));
                w.set(&[El::Local(q)], div);
                let zero = w.float(0.0);
                w.set(&[El::Local(f)], zero);
                let (rest, idle_speed) = (w.float(3.557_094e-19), w.float(0.0));
                let div = w.expr(rest, Some((3, idle_speed)));
                w.set(&[El::Local(f)], div);
                // `!=` would pass for any number: the check still skips.
                let (one, zero) = (w.int(1), w.int(0));
                let div = w.expr(one, Some((3, zero)));
                let at = w.check(&[El::Local(q)], 5, div);
                let yes = w.int(1);
                w.set(&[El::Local(skipped)], yes);
                w.end_block(at);
                let (ten, two) = (w.int(10), w.int(2));
                let div = w.expr(ten, Some((3, two)));
                let at = w.check(&[El::Local(q)], 1, div);
                let yes = w.int(1);
                w.set(&[El::Local(ran)], yes);
                w.end_block(at);
            },
        );
    });
    let (vm, id) = run(&p, Config::new(Mode::Strict), 1);
    assert_eq!(vm.local(id, "q"), Some(Value::Int(5)), "the write dropped");
    assert_eq!(vm.local(id, "f"), Some(Value::Float(0.0)));
    assert_eq!(vm.local(id, "skipped"), None, "never written");
    assert_eq!(vm.local(id, "ran"), Some(Value::Int(1)), "10 / 2 is 5");
}

/// A write through an object named by namespace and name drops, the tick
/// running on (openspec AG.160: `105_FireFeet_Alt`'s write to its base's
/// renamed file variable, which strict mode stopped on as a write to a
/// constant).
#[test]
fn a_write_through_a_named_object_drops() {
    let p = program(|w| {
        let ran = var(w, "ran");
        idle(
            w,
            |_| {},
            |w| {
                let l = w.value(&[El::Named("ParticleInfo", "*^105 fire wave par to use")]);
                let r = w.reference(&[El::Named("ParticleInfo", "105_FireWave_Interior")], None);
                let o = w.op(Class::SetReference, "set reference");
                w.refer(o, 0x1C, l);
                w.refer(o, 0x20, r);
                w.push(o);
                let five = w.int(5);
                w.set(
                    &[El::Named("ParticleInfo", "*^105 fire wave par to use")],
                    five,
                );
                let yes = w.int(1);
                w.set(&[El::Local(ran)], yes);
            },
        );
    });
    let (vm, id) = run(&p, Config::new(Mode::Strict), 1);
    assert_eq!(vm.local(id, "ran"), Some(Value::Int(1)));
}

/// AS.128: a file variable by its name is the lowest object of that name,
/// as the scan over every global found it, the index made at the link
/// answering every global by its name and nothing for a name none has.
#[test]
fn a_file_variable_by_name_is_the_first_of_its_name() {
    let p = program(|w| {
        let got = var(w, "got");
        let file = |w: &mut Writer<'_>, name: &str, value: u32| {
            let f = w.b.object(0, "ValueInfo", 0x24);
            w.text(f, 0x08, name);
            w.meta_word(f, 0x1C, INT);
            w.word(f, 0x20, value);
            f
        };
        let twin = file(w, "twin", 7);
        let later = file(w, "twin", 8);
        let other = file(w, "other", 9);
        idle(
            w,
            |_| {},
            |w| {
                for f in [later, other, twin] {
                    let v = w.rhs(INT, &[El::Local(f)]);
                    w.set(&[El::Local(got)], v);
                }
            },
        );
    });
    let value = |g: Option<GlobalId>| match g.map(|g| &p.globals[g as usize].1) {
        Some(Global::Number(v)) => Some(*v),
        _ => None,
    };
    let twins = p
        .globals
        .iter()
        .filter(|(o, _)| p.name_of(*o) == Some("twin"))
        .count();
    assert_eq!(twins, 2, "both linked");
    assert_eq!(
        value(p.global_named("twin")),
        Some(Value::Int(7)),
        "the first"
    );
    assert_eq!(value(p.global_named("other")), Some(Value::Int(9)));
    assert_eq!(p.global_named("absent"), None);
    // The scan it stands for, over every global.
    for (o, _) in &p.globals {
        let Some(name) = p.name_of(*o) else {
            continue;
        };
        let first = p
            .globals
            .iter()
            .enumerate()
            .filter(|(_, (q, _))| p.name_of(*q) == Some(name))
            .map(|(i, (q, _))| (*q, i as GlobalId))
            .min()
            .map(|(_, g)| g);
        assert_eq!(p.global_named(name), first, "{name}");
    }
}

/// AS.128: every built-in member is known by its id, hashed once, and an
/// id none has is none of them.
#[test]
fn a_builtin_is_known_by_its_id() {
    use crate::Builtin;
    for b in [
        Builtin::My,
        Builtin::Null,
        Builtin::Undefined,
        Builtin::Its,
        Builtin::ValueDereferencer,
        Builtin::Count,
        Builtin::First,
        Builtin::Last,
        Builtin::Random,
        Builtin::CastToInteger,
        Builtin::ScriptTimer,
        Builtin::FrameRateScale,
        Builtin::Behaviour,
        Builtin::Next,
    ] {
        assert_eq!(Builtin::of(b.id()), Some(b), "{}", b.name());
        let (ns, name) = b.name().split_once('.').unwrap();
        assert_eq!(Builtin::of(MemberId::named(ns, name)), Some(b));
    }
    assert_eq!(Builtin::of(MemberId::named("test", "count")), None);
    assert_eq!(Builtin::of(MemberId::named("setvariant", "middle")), None);
}

fn hurts() -> Arc<Program> {
    program(|w| {
        let count = var(w, "count");
        idle(
            w,
            |_| {},
            |w| {
                w.inc(&[El::Local(count)]);
                let five = w.int(5);
                w.set(&[El::Member("actorinfo", "health")], five);
                w.inc(&[El::Local(count)]);
            },
        );
    })
}

#[test]
fn strict_mode_halts_naming_the_unmodelled_member() {
    let mut c = Config::new(Mode::Strict);
    c.members.known("actorinfo", "health");
    let mut vm = Vm::new(hurts(), c);
    let id = vm.add(HANDLE, "Enemy_Chompy(1)", 0);
    let halt = vm.tick(id, &mut Bare).unwrap_err();
    assert_eq!(
        halt.reason,
        Reason::UnmodelledMember("actorinfo.health".into())
    );
    assert_eq!(halt.placement, Some(HANDLE));
    assert_eq!(halt.placement_name, "Enemy_Chompy(1)");
    assert_eq!(halt.op, Some(Class::SetValue));
    assert!(halt.script.ends_with("Test.ai"));
    let text = halt.to_string();
    assert!(
        text.contains("actorinfo.health") && text.contains("Enemy_Chompy(1)"),
        "{text}"
    );
    assert_eq!(
        vm.local(id, "count"),
        Some(Value::Int(1)),
        "it stopped mid-tick"
    );
}

/// A member taken out of the registry (`Members::without`, the disc tests'
/// switch for the stop at `Minion.ai` #842) stops a script exactly where and
/// as one never registered stops it, the halt naming its two hashes;
/// registered, the script runs on.
#[test]
fn a_member_taken_out_stops_as_one_never_registered() {
    let run = |c: Config| {
        let mut vm = Vm::new(hurts(), c);
        let id = vm.add(HANDLE, "Enemy_Chompy(1)", 0);
        vm.step(&mut Bare).unwrap();
        (vm.stopped(id).cloned(), vm.local(id, "count"))
    };
    let registered = || {
        let mut c = Config::new(Mode::Play);
        c.members
            .value_cell("actorinfo", "health", MemberSpec::new(Kind::Int, 0.0, 0.0));
        c
    };
    let (never, at) = run(Config::new(Mode::Play));
    let never = never.expect("never registered, it stops");
    assert_eq!(at, Some(Value::Int(1)), "at the member");
    let id = MemberId::named("actorinfo", "health");
    assert_eq!(
        never.reason,
        Reason::UnmodelledMember(format!("{:08x}.{:08x}", id.namespace, id.name))
    );
    assert_eq!(run(registered()), (None, Some(Value::Int(2))));
    let mut c = registered();
    assert!(c.members.without("actorinfo", "health"));
    assert!(!c.members.without("actorinfo", "health"), "gone already");
    assert!(c.members.get(id).is_none());
    assert_eq!(run(c), (Some(never), Some(Value::Int(1))));
}

#[test]
fn play_mode_stops_one_placements_script_and_runs_the_rest() {
    let healthy = program(|w| {
        let count = var(w, "count");
        idle(
            w,
            |_| {},
            |w| {
                w.inc(&[El::Local(count)]);
            },
        );
    });
    // One program: the healthy script first, the hurting one second.
    let p = program(|w| {
        let count = var(w, "count");
        idle(
            w,
            |_| {},
            |w| {
                w.inc(&[El::Local(count)]);
            },
        );
        let count = var(w, "count");
        idle(
            w,
            |_| {},
            |w| {
                w.inc(&[El::Local(count)]);
                let five = w.int(5);
                w.set(&[El::Member("actorinfo", "health")], five);
                w.inc(&[El::Local(count)]);
            },
        );
    });
    assert_eq!(healthy.scripts.len(), 1);
    assert_eq!(p.scripts.len(), 2);
    let mut c = Config::new(Mode::Play);
    c.members.known("actorinfo", "health");
    let mut vm = Vm::new(p, c);
    let a = vm.add(1, "A", 0);
    let b = vm.add(2, "B", 1);
    let c = vm.add(3, "C", 0);
    let report = vm.step(&mut Bare).unwrap();
    assert_eq!(report.ticked, 3);
    assert_eq!(report.stopped.len(), 1);
    assert_eq!(report.stopped[0].placement_name, "B");
    let report = vm.step(&mut Bare).unwrap();
    assert_eq!(report.ticked, 2, "B's script stays stopped");
    assert!(report.stopped.is_empty());
    assert_eq!(vm.local(a, "count"), Some(Value::Int(2)));
    assert_eq!(vm.local(c, "count"), Some(Value::Int(2)));
    assert_eq!(vm.local(b, "count"), Some(Value::Int(1)));
    let stop = vm.stopped(b).unwrap();
    assert_eq!(
        stop.reason,
        Reason::UnmodelledMember("actorinfo.health".into())
    );
    assert!(
        vm.log()
            .iter()
            .any(|l| l.placement == Some(2) && l.text.contains("actorinfo.health"))
    );
}

#[test]
fn a_value_cell_reads_its_default_keeps_what_is_written_and_clamps() {
    let p = program(|w| {
        let (r0, r1, r2, r3, mine) = (
            var(w, "r0"),
            var(w, "r1"),
            var(w, "r2"),
            var(w, "r3"),
            var(w, "mine"),
        );
        idle(
            w,
            |_| {},
            |w| {
                let alpha = [El::Member("test", "alpha")];
                let read_alpha = |w: &mut Writer<'_>| w.rhs(INT, &alpha);
                let v = read_alpha(w);
                w.set(&[El::Local(r0)], v);
                let seven = w.int(7);
                w.set(&alpha, seven);
                let v = read_alpha(w);
                w.set(&[El::Local(r1)], v);
                let big = w.int(300);
                w.set(&alpha, big);
                let v = read_alpha(w);
                w.set(&[El::Local(r2)], v);
                reset(w, &alpha);
                let v = read_alpha(w);
                w.set(&[El::Local(r3)], v);
                // Per object: the placement's own alpha is another cell.
                let mine_alpha = [
                    El::Member("optoplevelbehavior", "my"),
                    El::Member("test", "alpha"),
                ];
                let nine = w.int(9);
                w.set(&mine_alpha, nine);
                let v = w.rhs(INT, &mine_alpha);
                w.set(&[El::Local(mine)], v);
            },
        );
    });
    let mut c = Config::new(Mode::Strict);
    c.members.value_cell(
        "test",
        "alpha",
        MemberSpec::new(Kind::Int, 0.0, 255.0).with_default(Value::Int(255)),
    );
    let (vm, id) = run(&p, c, 1);
    assert_eq!(
        vm.local(id, "r0"),
        Some(Value::Int(255)),
        "the registered default"
    );
    assert_eq!(vm.local(id, "r1"), Some(Value::Int(7)), "kept");
    assert_eq!(vm.local(id, "r2"), Some(Value::Int(255)), "clamped");
    assert_eq!(vm.local(id, "r3"), Some(Value::Int(255)), "reset");
    assert_eq!(vm.local(id, "mine"), Some(Value::Int(9)));
    let alpha = MemberId::named("test", "alpha");
    assert_eq!(vm.value_cell(None, alpha), Some(Value::Int(255)));
    assert_eq!(
        vm.value_cell(Some(Value::Entity(HANDLE)), alpha),
        Some(Value::Int(9))
    );
}

/// `test.effect` an object value cell reading nothing, `testeffect.level` a
/// float value cell beneath it.
fn effect_config() -> Config {
    let mut c = Config::new(Mode::Strict);
    c.members
        .value_cell("test", "effect", MemberSpec::new(Kind::Reference, 0.0, 0.0))
        .value_cell(
            "testeffect",
            "level",
            MemberSpec::new(Kind::Float, 0.0, 100.0),
        );
    c
}

/// A script writing 60 to `level` beneath `effect` on `head`, reading it back
/// into `back`, writing an unregistered member beneath it and then 7 to
/// `other` (it ran on past the drop).
fn effect_program(head: &'static [El<'static>]) -> Arc<Program> {
    program(|w| {
        let (back, other) = (var(w, "back"), var(w, "other"));
        idle(
            w,
            |_| {},
            |w| {
                let path = |m: El<'static>| {
                    let mut p = head.to_vec();
                    p.push(El::Member("test", "effect"));
                    p.push(m);
                    p
                };
                let level = path(El::Member("testeffect", "level"));
                let sixty = w.int(60);
                w.set(&level, sixty);
                let v = w.rhs(INT, &level);
                w.set(&[El::Local(back)], v);
                let unknown = path(El::Member("testeffect", "unknown"));
                let one = w.int(1);
                w.set(&unknown, one);
                let seven = w.int(7);
                w.set(&[El::Local(other)], seven);
            },
        );
    })
}

/// openspec AS.2847: an object value cell reading nothing on an owner (a
/// viewport's effect the host never hands over) keeps a value-cell member
/// written through it, per owner, read back by the script and by
/// `value_cell_beneath`; an unregistered member beneath it still drops.
#[test]
fn a_value_cell_beneath_an_owners_empty_object_cell_is_kept() {
    let p = effect_program(&[El::Member("optoplevelbehavior", "my")]);
    let (vm, id) = run(&p, effect_config(), 1);
    assert_eq!(vm.local(id, "back"), Some(Value::Float(60.0)), "read back");
    assert_eq!(
        vm.local(id, "other"),
        Some(Value::Int(7)),
        "ran on past the drop"
    );
    let (effect, level) = (
        MemberId::named("test", "effect"),
        MemberId::named("testeffect", "level"),
    );
    assert_eq!(
        vm.value_cell_beneath(effect, level),
        Some(Value::Float(60.0))
    );
    assert_eq!(
        vm.value_cell(Some(Value::Entity(HANDLE)), effect),
        Some(Value::Null),
        "the effect still names nothing"
    );
}

/// openspec AS.3070: an object value cell heading its path has no owner (one
/// cell for the whole VM, every script's), so a write beneath it drops as
/// through any other nothing and a read of it skips: the string converters'
/// text kept there crossed from one script to another and parted level 213's
/// Chompies from AH.10's record.
#[test]
fn a_value_cell_beneath_an_ownerless_empty_object_cell_drops() {
    let p = effect_program(&[]);
    let (vm, id) = run(&p, effect_config(), 1);
    assert_eq!(
        vm.local(id, "back"),
        Some(Value::Int(0)),
        "its default: the read skipped, nothing kept"
    );
    assert_eq!(
        vm.local(id, "other"),
        Some(Value::Int(7)),
        "ran on past the drops"
    );
    assert_eq!(
        vm.value_cell_beneath(
            MemberId::named("test", "effect"),
            MemberId::named("testeffect", "level")
        ),
        None
    );
}

/// A script reading `level` beneath `my.effect` into `back`, then writing 60
/// to it.
fn read_then_write_program() -> Arc<Program> {
    program(|w| {
        let back = var(w, "back");
        idle(
            w,
            |_| {},
            |w| {
                let level = [
                    El::Member("optoplevelbehavior", "my"),
                    El::Member("test", "effect"),
                    El::Member("testeffect", "level"),
                ];
                let v = w.rhs(INT, &level);
                w.set(&[El::Local(back)], v);
                let sixty = w.int(60);
                w.set(&level, sixty);
            },
        );
    })
}

/// openspec AS.3070 (the as-210-look2 review): what is kept beneath an
/// owner's empty object cell is that owner's. A second placement reads its
/// own default through its own `my`, not the first's write, and each reads
/// back its own.
#[test]
fn a_value_cell_kept_beneath_one_owner_is_not_read_by_another() {
    let p = read_then_write_program();
    let mut vm = Vm::new(p, effect_config());
    let a = vm.add(HANDLE, "Thing", 0);
    let b = vm.add(HANDLE + 1, "Other", 0);
    vm.tick(a, &mut Bare).unwrap_or_else(|h| panic!("{h}"));
    assert_eq!(vm.local(a, "back"), Some(Value::Float(0.0)), "a's default");
    vm.tick(b, &mut Bare).unwrap_or_else(|h| panic!("{h}"));
    assert_eq!(
        vm.local(b, "back"),
        Some(Value::Float(0.0)),
        "b reads its own default, not a's 60"
    );
    vm.tick(a, &mut Bare).unwrap_or_else(|h| panic!("{h}"));
    assert_eq!(vm.local(a, "back"), Some(Value::Float(60.0)), "a's own");
}

/// [`Bare`], answering every member with nothing.
struct Nothing;

impl Host for Nothing {
    fn get(&mut self, _: &Access) -> Result<Value, HostFault> {
        Ok(Value::Null)
    }
    fn set(&mut self, _: &Access, _: Value) -> Result<(), HostFault> {
        Err(HostFault::Unmodelled)
    }
    fn reset(&mut self, _: &Access) -> Result<(), HostFault> {
        Err(HostFault::Unmodelled)
    }
    fn draw(&mut self) -> u32 {
        0
    }
}

/// openspec AS.3070 (the as-210-look2 review): only an object VALUE cell
/// reading nothing keeps a member beneath it. A host member the host answers
/// with nothing, on an owner, is a path through nothing as any other: the
/// write beneath it drops and the read skips.
#[test]
fn a_value_cell_beneath_a_host_member_reading_nothing_drops() {
    let p = read_then_write_program();
    let mut c = Config::new(Mode::Strict);
    c.members
        .host("test", "effect", MemberSpec::new(Kind::Reference, 0.0, 0.0))
        .value_cell(
            "testeffect",
            "level",
            MemberSpec::new(Kind::Float, 0.0, 100.0),
        );
    let mut vm = Vm::new(p, c);
    let a = vm.add(HANDLE, "Thing", 0);
    let b = vm.add(HANDLE + 1, "Other", 0);
    for id in [a, b, a] {
        vm.tick(id, &mut Nothing).unwrap_or_else(|h| panic!("{h}"));
    }
    assert_eq!(vm.local(a, "back"), Some(Value::Int(0)), "skipped");
    assert_eq!(vm.local(b, "back"), Some(Value::Int(0)), "skipped");
    assert_eq!(
        vm.value_cell_beneath(
            MemberId::named("test", "effect"),
            MemberId::named("testeffect", "level")
        ),
        None
    );
}

#[test]
fn the_budget_stops_a_long_loop_and_a_loop_that_never_ends() {
    let long = program(|w| {
        let x = var(w, "x");
        idle(
            w,
            |_| {},
            |w| {
                let n = w.int(1_000_000);
                let at = w.loop_value(n);
                w.inc(&[El::Local(x)]);
                w.end_loop(at);
            },
        );
    });
    let mut c = Config::new(Mode::Strict);
    c.budget = 1_000;
    let mut vm = Vm::new(long, c);
    let id = vm.add(HANDLE, "Spinner", 0);
    let halt = vm.tick(id, &mut Bare).unwrap_err();
    assert_eq!(halt.reason, Reason::Budget(1_000));
    // The budget's 1,000 ran; the 1,001st, counted, stopped it.
    assert_eq!(vm.executed(), 1_001);
    // `flow` on a behaviour's block runs it again: forever, but for the
    // budget. In play mode it stops that script and the next tick skips it.
    let forever = program(|w| {
        let x = var(w, "x");
        idle(
            w,
            |_| {},
            |w| {
                w.inc(&[El::Local(x)]);
                let flow = w.flow(Class::FlowLoop);
                w.push(flow);
            },
        );
    });
    let mut c = Config::new(Mode::Play);
    c.budget = 500;
    let mut vm = Vm::new(forever, c);
    let id = vm.add(HANDLE, "Spinner", 0);
    let stop = vm.tick(id, &mut Bare).unwrap().expect("stopped");
    assert_eq!(stop.reason, Reason::Budget(500));
    let before = vm.executed();
    assert_eq!(vm.tick(id, &mut Bare).unwrap(), None);
    assert_eq!(vm.executed(), before);
}

#[test]
fn sets_combine_grow_iterate_and_filter() {
    let p = program(|w| {
        let s = w.variable("s", "ScriptSet", Some("ValueInfo"));
        let names = w.variable("names", "ScriptSet", None);
        let total = var(w, "total");
        let seen = var(w, "seen");
        let low = var(w, "low");
        let high = var(w, "high");
        let combine = |w: &mut Writer<'_>, code: u32, name: &str| {
            let lhs = w.stack(StackClass::Set, &[El::Local(names)]);
            let rhs = w.reference(&[El::Named("SpriteInfo", name)], None);
            let o = w.op(Class::ChangeMembership, "set [set]||to");
            w.refer(o, 0x1C, lhs);
            w.word(o, 0x20, code);
            w.refer(o, 0x24, rhs);
            w.push(o);
        };
        idle(
            w,
            |_| {},
            |w| {
                // names: add A, add A again (no duplicate), append B twice,
                // remove one B, add C: A B C.
                combine(w, 0, "A");
                combine(w, 0, "A");
                combine(w, 4, "B");
                combine(w, 4, "B");
                combine(w, 1, "B");
                combine(w, 0, "C");
                // s: count set to 3 grows three number cells; write 7, 3, 5.
                let three = w.int(3);
                w.set(&[El::Local(s), El::Member("setvariant", "count")], three);
                for (i, v) in [7, 3, 5].into_iter().enumerate() {
                    let set_ref = w.reference(&[El::Local(s)], None);
                    let lit = w.int(v);
                    let idx = w.int(i as i32);
                    let elem = w.variable(&format!("e{i}"), "ScriptReference", None);
                    let o = w.op(Class::SetReference, "set *reference||to");
                    let lhs = w.stack(StackClass::Reference, &[El::Local(elem)]);
                    w.refer(o, 0x1C, lhs);
                    w.refer(o, 0x20, set_ref);
                    w.refer(o, 0x24, idx);
                    w.push(o);
                    w.set(
                        &[
                            El::Local(elem),
                            El::Member("abstractscriptgroup", "valuedereferencer"),
                        ],
                        lit,
                    );
                }
                // for each e in s: total += e; inc seen
                let lhs = w.stack(StackClass::Set, &[El::Local(s)]);
                let zero = w.int(0);
                let (at, fe) = w.open(Class::ForEach, "for each");
                w.refer(fe, 0x20, lhs);
                w.refer(fe, 0x28, zero);
                let item = w.rhs(INT, &[El::Local(fe)]);
                let t = read(w, total);
                let sum = w.expr(t, Some((0, item)));
                w.set(&[El::Local(total)], sum);
                w.inc(&[El::Local(seen)]);
                w.end_loop(at);
                // find subset of s whose value > 4: 5 then 7, ascending.
                let path = w.stack(StackClass::Value, &[El::Local(s), El::Null]);
                let four = w.int(4);
                let (at, fs) = w.open(Class::FindSubSet, "find subset|of||||subset");
                w.refer(fs, 0x1C, path);
                w.word(fs, 0x20, 4);
                w.refer(fs, 0x24, four);
                let first = w.rhs(INT, &[El::Local(fs), El::Member("setvariant", "first")]);
                w.set(&[El::Local(low)], first);
                let last = w.rhs(INT, &[El::Local(fs), El::Member("setvariant", "last")]);
                w.set(&[El::Local(high)], last);
                w.end_block(at);
            },
        );
    });
    let (vm, id) = run(&p, Config::new(Mode::Strict), 1);
    let names = vm.local(id, "names").unwrap();
    let named: Vec<String> = vm
        .set(names)
        .unwrap()
        .iter()
        .map(|v| match v {
            Value::Named(_, n) => vm.program().sym(*n).to_owned(),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(named, ["a", "b", "c"]);
    assert_eq!(vm.local(id, "total"), Some(Value::Int(15)));
    assert_eq!(vm.local(id, "seen"), Some(Value::Int(3)));
    assert_eq!(vm.local(id, "low"), Some(Value::Int(5)));
    assert_eq!(vm.local(id, "high"), Some(Value::Int(7)));
}

/// A set-reference parameter named `name` binding into `def`, at no
/// position.
fn set_reference_parameter(w: &mut Writer<'_>, name: &str, def: Location) -> Location {
    let o = w.op(Class::MacroParameter, "parameter");
    w.text(o, 0x1C, name);
    w.class_word(o, 0x20, "ScriptSetReference");
    w.word(o, 0x28, u32::MAX);
    w.refer(o, 0x38, def);
    o
}

#[test]
fn a_lone_object_in_a_set_reference_reads_as_a_set_of_one() {
    // Variables, structures and sets (openspec AT.44): Giants' cutscenes
    // hand `Add Dialogue` one string and one sound for its set-reference
    // parameters, and the music controller's transition plane macro sets
    // its trigger set to the one actor it was given and walks it. A lone
    // object written into a set reference reads as a set of one, by a
    // parameter or a `set reference`; the same object again while that set
    // holds it alone is the same set; a number makes none.
    let callee = std::cell::Cell::new(None);
    let p = program(|w| {
        let lone = w.b.object(0, "tfbActorInfo", 0xF8);
        let them = w.variable("them", "ScriptSetReference", None);
        let old = w.variable("old", "ScriptSetReference", None);
        let numbered = w.variable("numbered", "ScriptSetReference", None);
        let got = w.variable("got", "ScriptSet", None);
        let count = var(w, "count");
        let visits = var(w, "visits");
        let same = var(w, "same");
        let after_growing = var(w, "after growing");
        let nulled = var(w, "nulled");
        let set_ref = |w: &mut Writer<'_>, to: Location, rhs: Location| {
            let lhs = w.stack(StackClass::Reference, &[El::Local(to)]);
            let o = w.op(Class::SetReference, "set *reference||to");
            w.refer(o, 0x1C, lhs);
            w.refer(o, 0x20, rhs);
            w.push(o);
        };
        frame(
            w,
            |_| {},
            |_| {},
            |w| {
                // Count Them: one visit a member of its set reference.
                let (at, d) = w.open(Class::DefineMacro, "Count Them");
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                let given = set_reference_parameter(w, "given", d);
                let none = w.reference(&[El::Member("abstractscriptgroup", "null")], None);
                w.refer(given, 0x30, none);
                w.push(given);
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                let lhs = w.stack(StackClass::Set, &[El::Local(given)]);
                let zero = w.int(0);
                let (fe_at, fe) = w.open(Class::ForEach, "for each");
                w.refer(fe, 0x20, lhs);
                w.refer(fe, 0x28, zero);
                // A value cell: the macro's own variables reset as it returns.
                w.inc(&[El::Member("test", "called")]);
                w.end_loop(fe_at);
                w.end_block(at);
                callee.set(Some(d));
            },
            |_| {},
            |w| {
                let d = callee.get().unwrap();
                let bh = w.behaviour("idle");
                // them := the lone object; its count and a walk over it.
                let rhs = w.reference(&[El::Local(lone)], None);
                set_ref(w, them, rhs);
                let n = w.rhs(INT, &[El::Local(them), El::Member("setvariant", "count")]);
                w.set(&[El::Local(count)], n);
                let lhs = w.stack(StackClass::Set, &[El::Local(them)]);
                let zero = w.int(0);
                let (fe_at, fe) = w.open(Class::ForEach, "for each");
                w.refer(fe, 0x20, lhs);
                w.refer(fe, 0x28, zero);
                w.inc(&[El::Local(visits)]);
                w.end_loop(fe_at);
                // got += them: the object, combined in.
                add_to(w, got, &[El::Local(them)]);
                // Count Them(given := the lone object).
                let np = w.group(&[El::Local(d)], None);
                let (call, o) = w.open(Class::UseMacro, "use macro");
                w.refer(o, 0x1C, np);
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                let given = set_reference_parameter(w, "given", d);
                let arg = w.reference(&[El::Local(lone)], None);
                w.refer(given, 0x30, arg);
                w.push(given);
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                w.end_block(call);
                // old := them; them := the object again: the same set.
                let rhs = w.reference(&[El::Local(them)], None);
                set_ref(w, old, rhs);
                let rhs = w.reference(&[El::Local(lone)], None);
                set_ref(w, them, rhs);
                let p = w.check_ref(&[El::Local(old)], 1, &[El::Local(them)]);
                w.inc(&[El::Local(same)]);
                w.end_block(p);
                // Grown past the object, the next write makes a set anew.
                add_to(w, them, &[El::Named("SpriteInfo", "B")]);
                let rhs = w.reference(&[El::Local(lone)], None);
                set_ref(w, them, rhs);
                let n = w.rhs(INT, &[El::Local(them), El::Member("setvariant", "count")]);
                w.set(&[El::Local(after_growing)], n);
                // numbered := 5: no set, still nothing.
                let five = w.int(5);
                set_ref(w, numbered, five);
                let p = w.check_ref(
                    &[El::Local(numbered)],
                    1,
                    &[El::Member("abstractscriptgroup", "null")],
                );
                w.inc(&[El::Local(nulled)]);
                w.end_block(p);
                w.end_block(bh);
            },
        );
    });
    let mut vm = Vm::new(p, config(Mode::Strict, &["called"]));
    let id = vm.add(HANDLE, "Thing", 0);
    vm.tick(id, &mut Bare).unwrap_or_else(|h| panic!("{h}"));
    assert_eq!(vm.local(id, "count"), Some(Value::Int(1)), "a set of one");
    assert_eq!(vm.local(id, "visits"), Some(Value::Int(1)), "walked once");
    let got = vm.local(id, "got").unwrap();
    let elems = vm.set(got).unwrap().to_vec();
    assert_eq!(elems.len(), 1, "combined in");
    assert!(matches!(elems[0], Value::Object(_)), "{elems:?}");
    assert_eq!(cell(&vm, "called"), Some(Value::Int(1)), "by a parameter");
    assert_eq!(
        vm.local(id, "same"),
        Some(Value::Int(1)),
        "the same set again"
    );
    assert_eq!(
        vm.local(id, "after growing"),
        Some(Value::Int(1)),
        "a set grown past the object isn't the object's"
    );
    assert_eq!(
        vm.local(id, "nulled"),
        Some(Value::Int(1)),
        "a number makes none"
    );
}

#[test]
fn a_number_variable_in_a_set_reference_is_read_and_written_through_its_element() {
    // Variables, structures and sets (openspec AT.47): Giants' bit-field
    // macros take `values in` by set reference and read and write
    // `values in[set index]` through a reference; their callers hand one
    // number variable. A run-time number, a file's and a member's each read
    // as a set of it: the reference off it reads the number, a write
    // through that reference lands in the variable, and the same variable
    // again is the same set.
    let callee = std::cell::Cell::new(None);
    let p = program(|w| {
        let bits = var(w, "bits");
        let f = w.b.object(0, "ValueInfo", 0x24);
        w.text(f, 0x08, "file bits");
        w.meta_word(f, 0x1C, INT);
        w.word(f, 0x20, 9);
        let r = w.variable("r", "ScriptReference", None);
        let held = w.variable("held", "ScriptSetReference", None);
        let again = w.variable("again", "ScriptSetReference", None);
        let gots = [
            var(w, "got local"),
            var(w, "got file"),
            var(w, "got member"),
        ];
        let same = var(w, "same");
        frame(
            w,
            |_| {},
            |_| {},
            |w| {
                // Bump: last := values in[set index]; through it, + 1.
                let (at, d) = w.open(Class::DefineMacro, "Bump");
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                let values = set_reference_parameter(w, "values in", d);
                let none = w.reference(&[El::Member("abstractscriptgroup", "null")], None);
                w.refer(values, 0x30, none);
                w.push(values);
                let index = parameter(w, "set index", d);
                let zero = w.int(0);
                w.refer(index, 0x30, zero);
                w.push(index);
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                let set_ref = w.reference(&[El::Local(values)], None);
                let ix = w.rhs(INT, &[El::Local(index)]);
                let o = w.op(Class::SetReference, "set *reference||to");
                let lhs = w.stack(StackClass::Reference, &[El::Local(r)]);
                w.refer(o, 0x1C, lhs);
                w.refer(o, 0x20, set_ref);
                w.refer(o, 0x24, ix);
                w.push(o);
                let n = w.rhs(INT, &[El::Local(values), El::Member("setvariant", "count")]);
                w.set(&[El::Member("test", "count")], n);
                let got = w.rhs(INT, &[El::Local(r)]);
                w.set(&[El::Member("test", "last")], got);
                let got = w.rhs(INT, &[El::Local(r)]);
                let one = w.int(1);
                let bumped = w.expr(got, Some((0, one)));
                w.set(
                    &[
                        El::Local(r),
                        El::Member("abstractscriptgroup", "valuedereferencer"),
                    ],
                    bumped,
                );
                w.end_block(at);
                callee.set(Some(d));
            },
            |_| {},
            |w| {
                let d = callee.get().unwrap();
                let bh = w.behaviour("idle");
                let five = w.int(5);
                w.set(&[El::Local(bits)], five);
                let three = w.int(3);
                w.set(&[El::Member("test", "bits")], three);
                let targets: [&[El<'_>]; 3] = [
                    &[El::Local(bits)],
                    &[El::Local(f)],
                    &[El::Member("test", "bits")],
                ];
                for (target, got) in targets.into_iter().zip(gots) {
                    // Bump(values in := the variable, set index := 0).
                    let np = w.group(&[El::Local(d)], None);
                    let (call, o) = w.open(Class::UseMacro, "use macro");
                    w.refer(o, 0x1C, np);
                    let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                    let values = set_reference_parameter(w, "values in", d);
                    let arg = w.reference(target, None);
                    w.refer(values, 0x30, arg);
                    w.push(values);
                    let index = parameter(w, "set index", d);
                    let zero = w.int(0);
                    w.refer(index, 0x30, zero);
                    w.push(index);
                    let enter = w.flow(Class::FlowMacro);
                    w.push(enter);
                    w.close(iface);
                    w.end_block(call);
                    let last = w.rhs(INT, &[El::Member("test", "last")]);
                    w.set(&[El::Local(got)], last);
                }
                // held := bits; again := bits: the same set.
                for to in [held, again] {
                    let rhs = w.reference(&[El::Local(bits)], None);
                    let lhs = w.stack(StackClass::Reference, &[El::Local(to)]);
                    let o = w.op(Class::SetReference, "set *reference||to");
                    w.refer(o, 0x1C, lhs);
                    w.refer(o, 0x20, rhs);
                    w.push(o);
                }
                let p = w.check_ref(&[El::Local(held)], 1, &[El::Local(again)]);
                w.inc(&[El::Local(same)]);
                w.end_block(p);
                w.end_block(bh);
            },
        );
    });
    let mut vm = Vm::new(p.clone(), config(Mode::Strict, &["count", "last", "bits"]));
    let id = vm.add(HANDLE, "Thing", 0);
    let g = p.global_named("file bits").expect("a file variable");
    vm.tick(id, &mut Bare).unwrap_or_else(|h| panic!("{h}"));
    assert_eq!(cell(&vm, "count"), Some(Value::Int(1)), "a set of one");
    assert_eq!(vm.local(id, "got local"), Some(Value::Int(5)), "read");
    assert_eq!(vm.local(id, "bits"), Some(Value::Int(6)), "written");
    assert_eq!(vm.local(id, "got file"), Some(Value::Int(9)), "read");
    assert_eq!(vm.global(g), Some(Value::Int(10)), "written");
    assert_eq!(vm.local(id, "got member"), Some(Value::Int(3)), "read");
    assert_eq!(cell(&vm, "bits"), Some(Value::Int(4)), "written");
    assert_eq!(vm.local(id, "same"), Some(Value::Int(1)), "the same set");
}

#[test]
fn a_number_variables_set_is_its_own_and_made_anew_once_grown() {
    // Variables, structures and sets (openspec AT.47's review): the set a
    // number variable by reference reads as is that variable's alone: the
    // same set again with another variable handed between, never the
    // other's; grown past the variable it isn't the variable's, so the next
    // write makes one anew; a write straight into the variable reads
    // through the set it already gave; an index past 0 wraps to it.
    let p = program(|w| {
        let a = var(w, "a");
        let b = var(w, "b");
        let held = w.variable("held", "ScriptSetReference", None);
        let other = w.variable("other", "ScriptSetReference", None);
        let again = w.variable("again", "ScriptSetReference", None);
        let fresh = w.variable("fresh", "ScriptSetReference", None);
        let r = w.variable("r", "ScriptReference", None);
        let same = var(w, "same");
        let apart = var(w, "apart");
        let through = var(w, "through");
        let past = var(w, "past");
        let before = var(w, "before");
        let after_growing = var(w, "after growing");
        let set_ref = |w: &mut Writer<'_>, to: Location, rhs: Location, index: Option<Location>| {
            let lhs = w.stack(StackClass::Reference, &[El::Local(to)]);
            let o = w.op(Class::SetReference, "set *reference||to");
            w.refer(o, 0x1C, lhs);
            w.refer(o, 0x20, rhs);
            if let Some(ix) = index {
                w.refer(o, 0x24, ix);
            }
            w.push(o);
        };
        frame(
            w,
            |_| {},
            |_| {},
            |_| {},
            |_| {},
            |w| {
                let bh = w.behaviour("idle");
                for (to, from) in [(held, a), (other, b), (again, a)] {
                    let rhs = w.reference(&[El::Local(from)], None);
                    set_ref(w, to, rhs, None);
                }
                let p = w.check_ref(&[El::Local(held)], 1, &[El::Local(again)]);
                w.inc(&[El::Local(same)]);
                w.end_block(p);
                let p = w.check_ref(&[El::Local(held)], 5, &[El::Local(other)]);
                w.inc(&[El::Local(apart)]);
                w.end_block(p);
                // A write straight into `a` reads through the set it gave.
                let seven = w.int(7);
                w.set(&[El::Local(a)], seven);
                let set = w.reference(&[El::Local(held)], None);
                let zero = w.int(0);
                set_ref(w, r, set, Some(zero));
                let got = w.rhs(INT, &[El::Local(r)]);
                w.set(&[El::Local(through)], got);
                // An index past 0 wraps (the crate docs): 1 and -1 read `a`.
                for (k, wrapped) in [(1, past), (-1, before)] {
                    let set = w.reference(&[El::Local(held)], None);
                    let ix = w.int(k);
                    set_ref(w, r, set, Some(ix));
                    let got = w.rhs(INT, &[El::Local(r)]);
                    w.set(&[El::Local(wrapped)], got);
                }
                // Grown, the set holds more than `a`: handing `a` again makes one anew.
                w.inc(&[El::Local(held), El::Member("setvariant", "count")]);
                let rhs = w.reference(&[El::Local(a)], None);
                set_ref(w, fresh, rhs, None);
                let n = w.rhs(INT, &[El::Local(fresh), El::Member("setvariant", "count")]);
                w.set(&[El::Local(after_growing)], n);
                w.end_block(bh);
            },
        );
    });
    let mut vm = Vm::new(p, config(Mode::Strict, &[]));
    let id = vm.add(HANDLE, "Thing", 0);
    vm.tick(id, &mut Bare).unwrap_or_else(|h| panic!("{h}"));
    assert_eq!(
        vm.local(id, "same"),
        Some(Value::Int(1)),
        "the same set again"
    );
    assert_eq!(
        vm.local(id, "apart"),
        Some(Value::Int(1)),
        "never the other's"
    );
    assert_eq!(
        vm.local(id, "through"),
        Some(Value::Int(7)),
        "a write into the variable read through its set"
    );
    assert_eq!(vm.local(id, "past"), Some(Value::Int(7)), "index 1 wraps");
    assert_eq!(
        vm.local(id, "before"),
        Some(Value::Int(7)),
        "index -1 wraps"
    );
    assert_eq!(
        vm.local(id, "after growing"),
        Some(Value::Int(1)),
        "a set grown past the variable isn't the variable's"
    );
}

#[test]
fn a_placement_off_the_whitelist_stays_inert() {
    let p = program(|w| {
        let count = var(w, "count");
        idle(
            w,
            |_| {},
            |w| {
                w.inc(&[El::Local(count)]);
            },
        );
    });
    let mut c = Config::new(Mode::Strict);
    c.whitelist = Whitelist::only(&["Enemy_Chompy(1)"], &[]);
    let mut vm = Vm::new(p.clone(), c);
    let on = vm.add(1, "Enemy_Chompy(1)", 0);
    let off = vm.add(2, "Setup_002_Controller", 0);
    let report = vm.step(&mut Bare).unwrap();
    assert_eq!(report.ticked, 1);
    assert_eq!(vm.local(on, "count"), Some(Value::Int(1)));
    assert_eq!(vm.local(off, "count"), None);
    assert_eq!(vm.inert(), [2]);
    // Listed by script instead.
    let mut c = Config::new(Mode::Strict);
    c.whitelist = Whitelist::only(&[], &["Test.ai"]);
    let mut vm = Vm::new(p, c);
    vm.add(3, "Anything", 0);
    assert!(vm.inert().is_empty());
}

/// An embedder's remove (openspec AH.27: a placement a run carries over as
/// taken off) stops its script for good, as a script's `remove` does: no
/// tick after it, the other placement ticking on; a second remove, or one
/// of a handle nothing runs under, changes nothing.
#[test]
fn an_embedders_remove_stops_a_placements_script_for_good() {
    let p = program(|w| {
        let count = var(w, "count");
        idle(
            w,
            |_| {},
            |w| {
                w.inc(&[El::Local(count)]);
            },
        );
    });
    let mut vm = Vm::new(p, Config::new(Mode::Strict));
    let coin = vm.add(1, "Coin_spinning(1)", 0);
    let other = vm.add(2, "Coin_spinning(2)", 0);
    vm.step(&mut Bare).unwrap();
    assert!(vm.remove(1));
    assert!(vm.removed(coin));
    for _ in 0..3 {
        vm.step(&mut Bare).unwrap();
    }
    assert_eq!(vm.local(coin, "count"), Some(Value::Int(1)));
    assert_eq!(vm.local(other, "count"), Some(Value::Int(4)));
    assert!(!vm.remove(1), "already off");
    assert!(!vm.remove(99), "nothing runs under it");
    assert!(!vm.removed(other));
}

/// A placement added again under a handle whose placement was taken off
/// (openspec AH.105: a character's file joining the run again after his
/// swap took it off) runs under it from its first tick: it ticks from its
/// own start, the handle names it (asleep, an activator, removed again),
/// and the one taken off stays off; one added under a live placement's
/// handle leaves the handle naming the first.
#[test]
fn a_placement_added_again_under_a_handle_taken_off_runs_under_it() {
    let p = program(|w| {
        let count = var(w, "count");
        let info = idle(
            w,
            |_| {},
            |w| {
                w.inc(&[El::Local(count)]);
            },
        );
        w.declare(info, &[count]);
    });
    let mut vm = Vm::new(p, Config::new(Mode::Strict));
    let first = vm.add(1, "009_Eruptor_Def", 0);
    vm.step(&mut Bare).unwrap();
    vm.step(&mut Bare).unwrap();
    assert!(vm.remove(1));
    let again = vm.add(1, "009_Eruptor_Def", 0);
    assert_ne!(again, first);
    assert_eq!(vm.placement_of(1), Some(again));
    vm.step(&mut Bare).unwrap();
    assert_eq!(
        vm.local(again, "count"),
        Some(Value::Int(1)),
        "from its start"
    );
    assert_eq!(
        vm.local(first, "count"),
        Some(Value::Int(2)),
        "off for good"
    );
    assert!(vm.set_activator(1, true));
    assert!(vm.is_activator(again) && !vm.is_activator(first));
    assert!(vm.set_asleep(1, true));
    vm.step(&mut Bare).unwrap();
    assert!(vm.asleep(again), "under its handle");
    assert_eq!(
        vm.local(again, "count"),
        None,
        "its last tick (openspec AR.22), then its locals gone with its \
         shutdown (AS.233)"
    );
    vm.step(&mut Bare).unwrap();
    assert_eq!(vm.local(again, "count"), None, "asleep");
    assert!(vm.remove(1));
    assert!(vm.removed(again));
    // Under a live placement's handle the first keeps it.
    let live = vm.add(2, "Coin_spinning(1)", 0);
    let twin = vm.add(2, "Coin_spinning(1)", 0);
    assert_eq!(vm.placement_of(2), Some(live));
    assert_ne!(twin, live);
}

#[test]
fn a_scripts_rolls_draw_from_the_generator_in_the_order_written() {
    // bite = 11 + random(3), then frac = random(0.5), each tick: one number
    // a roll, in the order written, read as the generator's own `random`.
    let p = program(|w| {
        let (bite, frac) = (var(w, "bite"), var(w, "frac"));
        idle(
            w,
            |_| {},
            |w| {
                let eleven = w.int(11);
                let roll = w.literal(INT, 3, true);
                let sum = w.expr(eleven, Some((0, roll)));
                w.set(&[El::Local(bite)], sum);
                let half = w.literal("FloatMeasurement", 0.5f32.to_bits(), true);
                w.set(&[El::Local(frac)], half);
            },
        );
    });
    let mut vm = Vm::new(p, Config::new(Mode::Strict));
    let id = vm.add(HANDLE, "Thing", 0);
    let mut host = Rolling(Generator::seeded(5150));
    let mut twin = Generator::seeded(5150);
    let mut seen = [0u32; 4];
    for tick in 0..1_000 {
        vm.tick(id, &mut host).unwrap_or_else(|h| panic!("{h}"));
        let Some(Value::Int(n)) = twin.random(Value::Int(3)) else {
            unreachable!()
        };
        assert_eq!(
            vm.local(id, "bite"),
            Some(Value::Int(11 + n)),
            "tick {tick}"
        );
        assert_eq!(
            vm.local(id, "frac"),
            twin.random(Value::Float(0.5)),
            "tick {tick}"
        );
        seen[n as usize] += 1;
    }
    assert!(seen.iter().all(|&c| c > 0), "{seen:?}");
    assert_eq!(host.0, twin);
}

// ---- The review's probes (2026-10-20): one op list per flow rule the crate
// docs state that the tests above don't pin, the host seam (decision 21) and
// a specialization's parameter read while it calls on.

#[test]
fn flow_end_at_a_scripts_top_ends_the_tick_and_the_next_runs_again() {
    // Checks and flows: `flow end` at the top of a script ends the tick; the
    // ops after it never run, and the next tick starts over.
    let p = program(|w| {
        idle(
            w,
            |_| {},
            |w| {
                w.inc(&[El::Member("test", "before")]);
                w.flow_end();
                w.inc(&[El::Member("test", "after")]);
            },
        );
    });
    let (vm, _) = run(&p, config(Mode::Strict, &["before", "after"]), 2);
    assert_eq!(cell(&vm, "before"), Some(Value::Int(2)));
    assert_eq!(cell(&vm, "after"), None);
}

#[test]
fn for_each_turns_its_set_by_the_offset_and_runs_either_way() {
    // Loops: the set rotated left by the offset (modulo the count, negatives
    // wrapping), then run forward (direction 0) or backward (1).
    for (offset, dir, want) in [
        (0, 0, ["a", "b", "c", "d"]),
        (1, 0, ["b", "c", "d", "a"]),
        (1, 1, ["a", "d", "c", "b"]),
        (-1, 0, ["d", "a", "b", "c"]),
        (6, 0, ["c", "d", "a", "b"]),
    ] {
        let p = program(|w| {
            let names = w.variable("names", "ScriptSet", None);
            let order = w.variable("order", "ScriptSet", None);
            let append = |w: &mut Writer<'_>, set: Location, rhs: Location| {
                let lhs = w.stack(StackClass::Set, &[El::Local(set)]);
                let o = w.op(Class::ChangeMembership, "set [set]||to");
                w.refer(o, 0x1C, lhs);
                w.word(o, 0x20, 4);
                w.refer(o, 0x24, rhs);
                w.push(o);
            };
            idle(
                w,
                |_| {},
                |w| {
                    for name in ["A", "B", "C", "D"] {
                        let rhs = w.reference(&[El::Named("SpriteInfo", name)], None);
                        append(w, names, rhs);
                    }
                    let lhs = w.stack(StackClass::Set, &[El::Local(names)]);
                    let off = w.int(offset);
                    let (at, fe) = w.open(Class::ForEach, "for each");
                    w.refer(fe, 0x20, lhs);
                    w.word(fe, 0x24, dir);
                    w.refer(fe, 0x28, off);
                    let item = w.reference(&[El::Local(fe)], None);
                    append(w, order, item);
                    w.end_loop(at);
                },
            );
        });
        let (vm, id) = run(&p, Config::new(Mode::Strict), 1);
        let order = vm.local(id, "order").unwrap();
        let got: Vec<String> = vm
            .set(order)
            .unwrap()
            .iter()
            .map(|v| match v {
                Value::Named(_, n) => vm.program().sym(*n).to_owned(),
                other => format!("{other:?}"),
            })
            .collect();
        assert_eq!(got, want, "offset {offset}, direction {dir}");
    }
}

#[test]
fn loop_value_reads_its_count_once_truncated_and_counts_from_0() {
    // Loops: the count read once as an integer (2.7 runs twice, 0.99 not at
    // all), 0 or less skips, the index 0 to count - 1. The body grows the
    // count's variable, which changes nothing.
    for (count, passes, index_sum) in [
        (2.7f32, 2, 1),
        (4.0, 4, 6),
        (0.99, 0, 0),
        (0.0, 0, 0),
        (-3.0, 0, 0),
    ] {
        let p = program(|w| {
            let (n, done, sum) = (var(w, "n"), var(w, "passes"), var(w, "sum"));
            idle(
                w,
                |_| {},
                |w| {
                    let lit = w.float(count);
                    w.set(&[El::Local(n)], lit);
                    let rn = read(w, n);
                    let (at, lp) = w.open(Class::LoopValue, "loop value|||loop index");
                    w.refer(lp, 0x20, rn);
                    w.inc(&[El::Local(done)]);
                    let s = read(w, sum);
                    let i = w.rhs(INT, &[El::Local(lp)]);
                    let plus = w.expr(s, Some((0, i)));
                    w.set(&[El::Local(sum)], plus);
                    w.inc(&[El::Local(n)]);
                    w.end_loop(at);
                },
            );
        });
        let (vm, id) = run(&p, Config::new(Mode::Strict), 1);
        let got = |name| vm.local(id, name).unwrap_or(Value::Int(0));
        assert_eq!(got("passes"), Value::Int(passes), "count {count}");
        assert_eq!(got("sum"), Value::Int(index_sum), "count {count}");
    }
}

/// A host keeping its members in a map by receiver, answering "nothing" for
/// the members in `absent`, and logging every get and set in order.
#[derive(Default)]
struct World {
    cells: std::collections::HashMap<(Option<u64>, MemberId), Value>,
    absent: Vec<MemberId>,
    /// Members it reads and refuses a write of, as unmodelled.
    read_only: Vec<MemberId>,
    seen: Vec<String>,
}

impl World {
    fn key(at: &Access) -> (Option<u64>, MemberId) {
        let receiver = match at.receiver {
            None => None,
            Some(Value::Entity(e)) => Some(e),
            Some(other) => panic!("a member read on {other:?}"),
        };
        (receiver, at.member)
    }
}

impl Host for World {
    fn get(&mut self, at: &Access) -> Result<Value, HostFault> {
        if self.absent.contains(&at.member) {
            return Err(HostFault::Nothing);
        }
        let v = self
            .cells
            .get(&Self::key(at))
            .copied()
            .unwrap_or(Value::Int(0));
        self.seen.push(format!("get {:x} {v:?}", at.placement));
        Ok(v)
    }
    fn set(&mut self, at: &Access, value: Value) -> Result<(), HostFault> {
        if self.absent.contains(&at.member) {
            return Err(HostFault::Nothing);
        }
        if self.read_only.contains(&at.member) {
            return Err(HostFault::Unmodelled);
        }
        self.seen.push(format!("set {:x} {value:?}", at.placement));
        self.cells.insert(Self::key(at), value);
        Ok(())
    }
    fn reset(&mut self, at: &Access) -> Result<(), HostFault> {
        self.cells.remove(&Self::key(at));
        Ok(())
    }
    fn draw(&mut self) -> u32 {
        0
    }
}

#[test]
fn a_path_through_nothing_skips_a_check_and_drops_a_write_and_the_tick_runs_on() {
    // Checks and flows, Members: a check whose left side can't be read skips
    // its block; a write through nothing (a null receiver, a member the host
    // answers with nothing) drops; neither stops the script.
    let p = program(|w| {
        idle(
            w,
            |_| {},
            |w| {
                let gone = [
                    El::Member("optoplevelbehavior", "my"),
                    El::Member("actorinfo", "target"),
                ];
                let zero = w.int(0);
                let at = w.check(&gone, 1, zero);
                w.inc(&[El::Member("test", "inside")]);
                w.end_block(at);
                let five = w.int(5);
                w.set(
                    &[
                        El::Member("abstractscriptgroup", "null"),
                        El::Member("actorinfo", "health"),
                    ],
                    five,
                );
                let five = w.int(5);
                w.set(&gone, five);
                w.inc(&[El::Member("test", "after")]);
            },
        );
    });
    let mut c = config(Mode::Strict, &["inside", "after"]);
    c.members
        .host("actorinfo", "target", int_cell())
        .host("actorinfo", "health", int_cell());
    let mut vm = Vm::new(p, c);
    let id = vm.add(HANDLE, "Thing", 0);
    let mut world = World {
        absent: vec![MemberId::named("actorinfo", "target")],
        ..World::default()
    };
    vm.tick(id, &mut world).unwrap_or_else(|h| panic!("{h}"));
    assert_eq!(cell(&vm, "inside"), None, "the check skipped its block");
    assert_eq!(cell(&vm, "after"), Some(Value::Int(1)), "the tick ran on");
    assert!(world.cells.is_empty(), "nothing written: {:?}", world.cells);
}

#[test]
fn a_script_reads_its_own_host_write_in_the_tick_and_a_later_placement_sees_it() {
    // Design decision 21: a member's set goes straight to the host and its
    // get straight back (nothing cached or deferred in the VM), so a script
    // reads its own write within the tick, as the hurt chain lowers health
    // and checks it, and a placement ticked later in the same step reads it.
    let p = program(|w| {
        // The hurt: my.health = 5; my.health = my.health - 1;
        // if my.health == 4 { saw = 1 }; the shared health = my.health.
        let saw = var(w, "saw");
        idle(
            w,
            |_| {},
            |w| {
                let health = [
                    El::Member("optoplevelbehavior", "my"),
                    El::Member("actorinfo", "health"),
                ];
                let five = w.int(5);
                w.set(&health, five);
                let h = w.rhs(INT, &health);
                let one = w.int(1);
                let less = w.expr(h, Some((1, one)));
                w.set(&health, less);
                let four = w.int(4);
                let at = w.check(&health, 1, four);
                let yes = w.int(1);
                w.set(&[El::Local(saw)], yes);
                w.end_block(at);
                let h = w.rhs(INT, &health);
                w.set(&[El::Member("actorinfo", "health")], h);
            },
        );
        // A later placement: seen = the shared health.
        let seen = var(w, "seen");
        idle(
            w,
            |_| {},
            |w| {
                let h = w.rhs(INT, &[El::Member("actorinfo", "health")]);
                w.set(&[El::Local(seen)], h);
            },
        );
    });
    let mut c = Config::new(Mode::Strict);
    c.members.host("actorinfo", "health", int_cell());
    let mut vm = Vm::new(p, c);
    let hurt = vm.add(0xA, "Enemy_Chompy(1)", 0);
    let look = vm.add(0xB, "Setup_001_Controller", 1);
    let mut world = World::default();
    let report = vm.step(&mut world).unwrap_or_else(|h| panic!("{h}"));
    assert_eq!(report.ticked, 2);
    assert_eq!(vm.local(hurt, "saw"), Some(Value::Int(1)), "its own write");
    assert_eq!(vm.local(look, "seen"), Some(Value::Int(4)), "the same step");
    assert_eq!(
        world.seen,
        [
            "set a Int(5)",
            "get a Int(5)",
            "set a Int(4)",
            "get a Int(4)",
            "get a Int(4)",
            "set a Int(4)",
            "get b Int(4)",
        ]
    );
}

#[test]
fn the_tolerance_holds_to_the_float_through_the_vm() {
    // Comparisons: d exactly the tolerance still compares equal and not
    // greater, the next float out the other way, the same below 0; 0 and a
    // literal as the operands, so d carries no rounding of its own.
    let e = value::TOLERANCE;
    let out = f32::from_bits(e.to_bits() + 1);
    // Left 0 against right r: d = -r.
    let rights = [out, e, 0.0, -e, -out];
    let p = program(|w| {
        let zero = var(w, "zero");
        idle(
            w,
            |_| {},
            |w| {
                for code in 0..6u32 {
                    for (k, r) in rights.iter().enumerate() {
                        let lit = w.float(*r);
                        let (at, _) = check(w, zero, code, lit);
                        let hit = w.variable(&format!("r{code}{k}"), "ValueInfo", Some(INT));
                        let yes = w.int(1);
                        w.set(&[El::Local(hit)], yes);
                        w.close(at);
                    }
                }
            },
        );
    });
    let (vm, id) = run(&p, Config::new(Mode::Strict), 1);
    // d = -out, -e, 0, e, out, per code 0 <=, 1 ==, 2 >=, 3 <, 4 >, 5 !=.
    let table: [[bool; 5]; 6] = [
        [true, true, true, true, false],
        [false, true, true, true, false],
        [false, true, true, true, true],
        [true, false, false, false, false],
        [false, false, false, false, true],
        [true, false, false, false, true],
    ];
    for (code, row) in table.iter().enumerate() {
        for (k, held) in row.iter().enumerate() {
            let got = vm.local(id, &format!("r{code}{k}"));
            assert_eq!(got.is_some(), *held, "code {code} with d = {}", -rights[k]);
        }
    }
}

#[test]
fn a_specializations_parameter_reads_its_frame_while_it_calls_on() {
    // Macros, Variables: a specialization's own parameter names the base and
    // reads the specialization's frame while it runs, and it still runs
    // while it binds a nested call's arguments (to another macro or to its
    // own base) and in a nested call's after-return code; the base's frame
    // is never bound there.
    let p = program(|w| {
        let base = w.op(Class::DefineMacro, "Get Save Param");
        let spec = w.op(Class::DefineMacroSpecialization, "Set Save Param");
        let sink = w.op(Class::DefineMacro, "Sink");
        let header = |w: &mut Writer<'_>, def: Location, name: &str, owner: Location| {
            let at = w.push(def);
            let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
            let own = parameter(w, name, owner);
            let zero = w.int(0);
            w.refer(own, 0x30, zero);
            w.push(own);
            let enter = w.flow(Class::FlowMacro);
            w.push(enter);
            w.close(iface);
            (at, own)
        };
        frame(
            w,
            |_| {},
            |_| {},
            |w| {
                // Get Save Param(val): nothing.
                let (at, _) = header(w, base, "val", base);
                w.end_block(at);
                // Sink(m): test.sunk = m.
                let (at, m) = header(w, sink, "m", sink);
                let r = w.rhs(INT, &[El::Local(m)]);
                w.set(&[El::Member("test", "sunk")], r);
                w.end_block(at);
                // Set Save Param(val), its parameter naming the base:
                // Sink(m = val), after it test.after = val; then
                // Get Save Param(val = val), after it test.based = its val.
                let np = w.stack(StackClass::MacroDefinitions, &[El::Local(base)]);
                w.refer(spec, 0x38, np);
                let (at, own) = header(w, spec, "val", base);
                let arg = w.rhs(INT, &[El::Local(own)]);
                call_then(w, sink, &[("m", arg)], |w| {
                    let r = w.rhs(INT, &[El::Local(own)]);
                    w.set(&[El::Member("test", "after")], r);
                });
                let arg = w.rhs(INT, &[El::Local(own)]);
                let ret = parameter(w, "val", base);
                call_then(w, base, &[("val", arg)], |w| {
                    let r = w.rhs(INT, &[El::Local(ret)]);
                    w.set(&[El::Member("test", "based")], r);
                });
                w.end_block(at);
            },
            |_| {},
            |w| {
                let b = w.behaviour("idle");
                let five = w.int(5);
                call_then(w, spec, &[("val", five)], |_| {});
                w.end_block(b);
            },
        );
    });
    let (vm, _) = run(&p, config(Mode::Strict, &["sunk", "after", "based"]), 1);
    assert_eq!(
        cell(&vm, "sunk"),
        Some(Value::Int(5)),
        "an argument passed on"
    );
    assert_eq!(
        cell(&vm, "after"),
        Some(Value::Int(5)),
        "after a nested call"
    );
    assert_eq!(
        cell(&vm, "based"),
        Some(Value::Int(5)),
        "passed to its base"
    );
}

/// A reference parameter named `name` binding into `def`, at no position.
fn reference_parameter(w: &mut Writer<'_>, name: &str, def: Location) -> Location {
    let o = w.op(Class::MacroParameter, "parameter");
    w.text(o, 0x1C, name);
    w.class_word(o, 0x20, "ScriptReference");
    w.word(o, 0x28, u32::MAX);
    w.refer(o, 0x38, def);
    o
}

#[test]
fn a_host_members_packed_part_by_reference_is_written_through_to_the_host() {
    // Variables, structures and sets (openspec AS.690): Sprocket's
    // `111 - Slide Value` takes a clone's `placement.tint` alpha by
    // reference and writes each slider value through `valuedereferencer`,
    // which is how her turret fades in. The reference names the host's
    // member's part: a write through it lands in the host's colour (the
    // other bytes kept) and a read through it reads the host's anew.
    let callee = std::cell::Cell::new(None);
    let p = program(|w| {
        frame(
            w,
            |_| {},
            |_| {},
            |w| {
                // Fade(value in): value in := 200; got := value in.
                let (at, d) = w.open(Class::DefineMacro, "Fade");
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                let value = reference_parameter(w, "value in", d);
                let none = w.reference(&[El::Member("abstractscriptgroup", "null")], None);
                w.refer(value, 0x30, none);
                w.push(value);
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                let v = w.int(200);
                w.set(
                    &[
                        El::Local(value),
                        El::Member("abstractscriptgroup", "valuedereferencer"),
                    ],
                    v,
                );
                let back = w.rhs(INT, &[El::Local(value)]);
                w.set(&[El::Member("test", "got")], back);
                w.end_block(at);
                callee.set(Some(d));
            },
            |_| {},
            |w| {
                let d = callee.get().unwrap();
                let bh = w.behaviour("idle");
                let np = w.group(&[El::Local(d)], None);
                let (call, o) = w.open(Class::UseMacro, "use macro");
                w.refer(o, 0x1C, np);
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                let value = reference_parameter(w, "value in", d);
                let arg = w.reference(
                    &[
                        El::Member("optoplevelbehavior", "my"),
                        El::Member("placement", "tint"),
                        El::Member("colormeasurement", "alpha"),
                    ],
                    None,
                );
                w.refer(value, 0x30, arg);
                w.push(value);
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                w.end_block(call);
                w.end_block(bh);
            },
        );
    });
    let mut c = config(Mode::Strict, &["got"]);
    c.members
        .host("placement", "tint", MemberSpec::new(Kind::Color, 0.0, 0.0));
    let mut vm = Vm::new(p, c);
    let id = vm.add(HANDLE, "Turret", 0);
    let tint = MemberId::named("placement", "tint");
    let mut world = World::default();
    world
        .cells
        .insert((Some(HANDLE), tint), Value::Color(0x8040_2000));
    vm.tick(id, &mut world).unwrap_or_else(|h| panic!("{h}"));
    assert_eq!(
        world.cells.get(&(Some(HANDLE), tint)),
        Some(&Value::Color(0x8040_20C8)),
        "the alpha written into the host's tint, the colour kept: {:?}",
        world.seen
    );
    assert_eq!(cell(&vm, "got"), Some(Value::Int(200)), "read back");
}

/// `Fade(value in)`: `value in := 200; got := value in`, called with `value
/// in` a reference to `my.placement.tint`'s `part` (a `colormeasurement` or
/// `screenmeasurement` member), as Sprocket's slide macro is.
fn fade_through(part: (&'static str, &'static str)) -> Arc<Program> {
    let callee = std::cell::Cell::new(None);
    program(|w| {
        frame(
            w,
            |_| {},
            |_| {},
            |w| {
                let (at, d) = w.open(Class::DefineMacro, "Fade");
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                let value = reference_parameter(w, "value in", d);
                let none = w.reference(&[El::Member("abstractscriptgroup", "null")], None);
                w.refer(value, 0x30, none);
                w.push(value);
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                let v = w.int(200);
                w.set(
                    &[
                        El::Local(value),
                        El::Member("abstractscriptgroup", "valuedereferencer"),
                    ],
                    v,
                );
                let back = w.rhs(INT, &[El::Local(value)]);
                w.set(&[El::Member("test", "got")], back);
                w.end_block(at);
                callee.set(Some(d));
            },
            |_| {},
            |w| {
                let d = callee.get().unwrap();
                let bh = w.behaviour("idle");
                let np = w.group(&[El::Local(d)], None);
                let (call, o) = w.open(Class::UseMacro, "use macro");
                w.refer(o, 0x1C, np);
                let (iface, _) = w.open(Class::MacroInterface, "INTERFACE");
                let value = reference_parameter(w, "value in", d);
                let arg = w.reference(
                    &[
                        El::Member("optoplevelbehavior", "my"),
                        El::Member("placement", "tint"),
                        El::Member(part.0, part.1),
                    ],
                    None,
                );
                w.refer(value, 0x30, arg);
                w.push(value);
                let enter = w.flow(Class::FlowMacro);
                w.push(enter);
                w.close(iface);
                w.end_block(call);
                w.end_block(bh);
            },
        );
    })
}

/// [`fade_through`] run once on `world`, its tint a host colour; the tick's
/// result and `got`.
fn fade_once(
    part: (&'static str, &'static str),
    mode: Mode,
    world: &mut World,
) -> (Result<Option<Halt>, Halt>, Option<Value>) {
    let mut c = config(mode, &["got"]);
    c.members
        .host("placement", "tint", MemberSpec::new(Kind::Color, 0.0, 0.0));
    let mut vm = Vm::new(fade_through(part), c);
    let id = vm.add(HANDLE, "Turret", 0);
    let r = vm.tick(id, world);
    let got = cell(&vm, "got");
    (r, got)
}

#[test]
fn a_packed_part_by_reference_of_a_clone_gone_drops_its_write_and_reads_0() {
    // AS.690's edges: the clone a reference names is gone when the macro
    // writes through it (the host answers its tint with nothing). The bind
    // reads nothing, so it binds as a live clone's would; the write drops,
    // the read back reads 0 (a right side through nothing, crate docs,
    // Checks and flows) and the tick runs on.
    let tint = MemberId::named("placement", "tint");
    let mut world = World {
        absent: vec![tint],
        ..World::default()
    };
    let (r, got) = fade_once(("colormeasurement", "alpha"), Mode::Strict, &mut world);
    assert!(matches!(r, Ok(None)), "the tick runs on: {r:?}");
    assert_eq!(
        world.cells.get(&(Some(HANDLE), tint)),
        None,
        "nothing written"
    );
    assert_eq!(
        got,
        Some(Value::Int(0)),
        "read back as 0, a right side through nothing"
    );
}

#[test]
fn a_packed_part_by_reference_of_a_member_the_host_wont_write_stops_as_a_direct_write_does() {
    // A host that reads the tint and refuses its write (unmodelled): the
    // write through the reference stops the placement as the same write
    // made straight to `my.placement.tint.alpha` does, a stop, not a panic.
    let tint = MemberId::named("placement", "tint");
    let mut world = World {
        read_only: vec![tint],
        ..World::default()
    };
    world
        .cells
        .insert((Some(HANDLE), tint), Value::Color(0x8040_2000));
    let (r, _) = fade_once(("colormeasurement", "alpha"), Mode::Play, &mut world);
    let halt = r.expect("play mode turns the fault into a stop");
    assert!(
        halt.is_some_and(|h| matches!(h.reason, Reason::UnmodelledMember(_))),
        "an unmodelled member's stop"
    );
    assert_eq!(
        world.cells.get(&(Some(HANDLE), tint)),
        Some(&Value::Color(0x8040_2000)),
        "the host's colour untouched"
    );
}

#[test]
fn a_packed_part_by_reference_the_hosts_value_doesnt_hold_drops_its_write() {
    // A part the value doesn't have: a screen position's `x` asked of the
    // host's colour. The write drops with the colour kept, the read back
    // reads 0 (a right side through nothing), the tick runs on.
    let tint = MemberId::named("placement", "tint");
    let mut world = World::default();
    world
        .cells
        .insert((Some(HANDLE), tint), Value::Color(0x8040_2000));
    let (r, got) = fade_once(("screenmeasurement", "x"), Mode::Strict, &mut world);
    assert!(matches!(r, Ok(None)), "the tick runs on: {r:?}");
    assert_eq!(
        world.cells.get(&(Some(HANDLE), tint)),
        Some(&Value::Color(0x8040_2000)),
        "the colour kept"
    );
    assert_eq!(
        got,
        Some(Value::Int(0)),
        "read back as 0, a right side through nothing"
    );
}
