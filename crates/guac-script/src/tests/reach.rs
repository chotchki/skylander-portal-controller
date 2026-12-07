//! What a listed script reaches off the whitelist (openspec AV.1): each way
//! the VM sees, on scripts built in code, one row a pair, counted; and
//! nothing for what is listed.

use super::init::{actor, behaviour, find, program_and_objects, script};
use super::*;

const LOBBER: Handle = 0x10;
const TARGET: Handle = 0x30;

/// Answers spawns with a fresh handle each, adopted under `clone_name`
/// running script 1; tells run on what they name.
#[derive(Default)]
struct Spawner {
    next: u64,
    clone_name: String,
    pending: Vec<Handle>,
    items: Vec<Value>,
}

impl Host for Spawner {
    fn get(&mut self, _: &Access) -> Result<Value, HostFault> {
        Ok(Value::Int(0))
    }
    fn set(&mut self, _: &Access, _: Value) -> Result<(), HostFault> {
        Ok(())
    }
    fn reset(&mut self, _: &Access) -> Result<(), HostFault> {
        Ok(())
    }
    fn draw(&mut self) -> u32 {
        0
    }
    fn op(&mut self, call: &OpCall) -> Result<Answer, HostFault> {
        let first = call.operands.first().and_then(|(_, v)| *v);
        Ok(match call.class {
            Class::Spawn => {
                self.next += 1;
                let h = 0x1000 + self.next;
                self.pending.push(h);
                Answer::Run {
                    receiver: Some(Value::Entity(h)),
                    result: Some(Value::Entity(h)),
                }
            }
            Class::Control => match first {
                Some(v @ (Value::Entity(_) | Value::Object(_))) => Answer::Run {
                    receiver: Some(v),
                    result: None,
                },
                _ => Answer::Skip,
            },
            _ => Answer::Done,
        })
    }
    fn elements(&mut self, _: &Access) -> Result<Vec<Value>, HostFault> {
        Ok(self.items.clone())
    }
    fn adopt(&mut self, _: &Program) -> Vec<(Handle, String, ScriptId)> {
        std::mem::take(&mut self.pending)
            .into_iter()
            .map(|h| (h, self.clone_name.clone(), 1))
            .collect()
    }
}

/// Script 0 (`Lobber.ai`) runs `body` each tick; script 1 (`Arrow.ai`) is
/// what its clones and the target run. Returns the program and the target
/// actor's object.
fn lobber(body: impl FnOnce(&mut Writer<'_>, Location)) -> (Arc<Program>, Obj) {
    let mut target = None;
    let (p, objs) = program_and_objects(|w| {
        let x = w.variable("x", "ValueInfo", Some(INT));
        let a = actor(w);
        target = Some(a);
        script(
            w,
            "C:/tfb/Synthetic/Lobber.ai",
            |_| {},
            |_| {},
            |w| behaviour(w, |w| body(w, a)),
        );
        let info = script(
            w,
            "C:/tfb/Synthetic/Arrow.ai",
            |_| {},
            |_| {},
            |w| behaviour(w, |_| {}),
        );
        w.declare(info, &[x]);
    });
    (p, objs.at(target.unwrap()))
}

fn spawn_one(w: &mut Writer<'_>, template: Location) {
    let lhs = w.stack(StackClass::PlacementList, &[El::Local(template)]);
    let at = w.stack(StackClass::Position, &[]);
    let zero = w.int(0);
    let (s, so) = w.open(Class::Spawn, "clone||at|facing||cloned");
    w.refer(so, 0x20, lhs);
    w.refer(so, 0x28, at);
    w.refer(so, 0x2C, zero);
    w.end_block(s);
}

fn vm_listing(p: Arc<Program>, placements: &[&str]) -> Vm {
    let mut c = Config::new(Mode::Strict);
    c.whitelist = Whitelist::only(placements, &[]);
    c.members
        .host("test", "items", MemberSpec::new(Kind::Set, 0.0, 0.0));
    Vm::new(p, c)
}

fn rows(vm: &Vm) -> Vec<(String, String, How, u64, u64)> {
    vm.off_list()
        .rows()
        .iter()
        .map(|r| (r.by.clone(), r.what.clone(), r.how, r.step, r.count))
        .collect()
}

/// AS.217's shape: a listed script's clones of a template off the list
/// stand inert, one row for the pair counted per clone, from the step of
/// the first; a listed template's clones record nothing.
#[test]
fn a_clone_of_a_template_off_the_list_is_one_row_counted() {
    let (p, target) = lobber(|w, a| spawn_one(w, a));
    let _ = target;
    let mut vm = vm_listing(p.clone(), &["Lobber"]);
    vm.add(LOBBER, "Lobber", 0);
    let mut host = Spawner {
        clone_name: "Arrow".into(),
        ..Spawner::default()
    };
    for _ in 0..3 {
        vm.step(&mut host).unwrap();
    }
    assert_eq!(vm.inert().len(), 3, "three arrows made, inert");
    assert_eq!(
        rows(&vm),
        vec![("Lobber".into(), "Arrow".into(), How::Cloned, 1, 3)]
    );
    assert_eq!(vm.off_list().rows()[0].script, "C:/tfb/Synthetic/Arrow.ai");
    // Listed, the same clones run and nothing is recorded.
    let mut vm = vm_listing(p, &["Lobber", "Arrow"]);
    vm.add(LOBBER, "Lobber", 0);
    for _ in 0..3 {
        vm.step(&mut host).unwrap();
    }
    assert!(vm.inert().is_empty());
    assert!(vm.off_list().is_empty(), "{:?}", vm.off_list());
}

/// A tell of a placement off the list (the block runs, its own script
/// never does) is a row; of one listed, none.
#[test]
fn a_tell_of_a_placement_off_the_list_is_a_row() {
    for listed in [false, true] {
        let (p, target) = lobber(|w, a| {
            let lhs = w.group(&[El::Local(a)], None);
            let (t, o) = w.open(Class::Control, "control||||controlled");
            w.refer(o, 0x20, lhs);
            w.end_block(t);
        });
        let names: &[&str] = if listed {
            &["Lobber", "Target"]
        } else {
            &["Lobber"]
        };
        let mut vm = vm_listing(p, names);
        vm.add(LOBBER, "Lobber", 0);
        vm.add_at(TARGET, "Target", 1, target);
        let mut host = Spawner::default();
        vm.step(&mut host).unwrap();
        vm.step(&mut host).unwrap();
        let want = match listed {
            false => vec![("Lobber".into(), "Target".into(), How::Told, 1, 2)],
            true => vec![],
        };
        assert_eq!(rows(&vm), want, "listed {listed}");
    }
}

/// A `find variable` on a placement off the list is a row.
#[test]
fn a_find_on_a_placement_off_the_list_is_a_row() {
    let (p, target) = lobber(|w, a| {
        let (f, _) = find(w, "x", "ValueInfo", INT, 0, &[El::Local(a)]);
        w.end_block(f);
    });
    let mut vm = vm_listing(p, &["Lobber"]);
    vm.add(LOBBER, "Lobber", 0);
    vm.add_at(TARGET, "Target", 1, target);
    vm.step(&mut Spawner::default()).unwrap();
    assert_eq!(
        rows(&vm),
        vec![("Lobber".into(), "Target".into(), How::Found, 1, 1)]
    );
}

/// AS.1020's shape: a controller walking, counting or checking the group it
/// holds, one of whom is off the list; each read of the set counts. The
/// same placement in an engine query's set (`test.items`, everything of a
/// kind) is no group held, and records nothing.
#[test]
fn a_group_walked_or_counted_holding_one_off_the_list_is_a_row() {
    for (walk, count, query) in [
        (true, false, false),
        (false, true, false),
        (true, true, true),
    ] {
        let (p, target) = lobber(|w, a| {
            let group = w.variable("group", "ScriptSet", None);
            add_to(w, group, &[El::Local(a)]);
            let src: Vec<El<'_>> = match query {
                true => vec![El::Member("test", "items")],
                false => vec![El::Local(group)],
            };
            if count {
                let mut path = src.clone();
                path.push(El::Member("setvariant", "count"));
                let c = w.rhs(INT, &path);
                let n = w.variable("n", "ValueInfo", Some(INT));
                w.set(&[El::Local(n)], c);
            }
            if walk {
                let set = w.stack(StackClass::Group, &src);
                let zero = w.int(0);
                let (fp, fe) = w.open(Class::ForEach, "for each");
                w.refer(fe, 0x20, set);
                w.refer(fe, 0x28, zero);
                let flow = w.flow(Class::FlowLoop);
                w.push(flow);
                w.close(fp);
            }
        });
        let mut vm = vm_listing(p, &["Lobber"]);
        vm.add(LOBBER, "Lobber", 0);
        vm.add_at(TARGET, "Target", 1, target);
        let mut host = Spawner {
            items: vec![Value::Entity(TARGET)],
            ..Spawner::default()
        };
        vm.step(&mut host).unwrap();
        vm.step(&mut host).unwrap();
        let want = match query {
            true => vec![],
            false => vec![("Lobber".into(), "Target".into(), How::Held, 1, 2)],
        };
        assert_eq!(rows(&vm), want, "walk {walk} count {count} query {query}");
    }
}

/// The embedder's wake ([`Vm::note_woken`]): a row for an inert placement,
/// by the waker's name; nothing for a listed one.
#[test]
fn an_embedders_wake_of_an_inert_placement_is_a_row() {
    let (p, _) = lobber(|_, _| {});
    let mut vm = vm_listing(p, &["Lobber"]);
    vm.add(LOBBER, "Lobber", 0);
    vm.add(TARGET, "Target", 1);
    vm.add(0x40, "Lobber", 1);
    vm.step(&mut Spawner::default()).unwrap();
    vm.note_woken(LOBBER, 0x40);
    vm.note_woken(LOBBER, TARGET);
    vm.note_woken(LOBBER, TARGET);
    assert_eq!(
        rows(&vm),
        vec![("Lobber".into(), "Target".into(), How::Woken, 1, 2)]
    );
}

/// A census's member reads and writes are kept only with its switch on,
/// and never count against a run.
#[test]
fn member_reads_on_inert_placements_are_a_censuss_only() {
    for on in [false, true] {
        let (p, target) = lobber(|w, a| {
            let v = w.rhs(INT, &[El::Local(a), El::Member("test", "hp")]);
            let n = w.variable("n", "ValueInfo", Some(INT));
            w.set(&[El::Local(n)], v);
            let one = w.int(1);
            w.set(&[El::Local(a), El::Member("test", "hp")], one);
        });
        let mut vm = {
            let mut c = Config::new(Mode::Strict);
            c.whitelist = Whitelist::only(&["Lobber"], &[]);
            c.members.host("test", "hp", int_cell());
            c.reach_members = on;
            Vm::new(p, c)
        };
        vm.add(LOBBER, "Lobber", 0);
        vm.add_at(TARGET, "Target", 1, target);
        vm.step(&mut Spawner::default()).unwrap();
        let hows: Vec<How> = vm.off_list().rows().iter().map(|r| r.how).collect();
        match on {
            false => assert!(hows.is_empty(), "{hows:?}"),
            true => assert_eq!(hows, vec![How::Read, How::Wrote]),
        }
        assert!(hows.iter().all(|h| !h.counts()));
    }
}
