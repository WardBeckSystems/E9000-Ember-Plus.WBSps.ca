// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Over the wire: another provider's recorded reply read; the WBS Ember tree served on a socket, walked and passed
//! by the tester, and written to by a consumer.

use crate::conn::Conn;
use crate::glow::{self, Item, Kind, Value};
use crate::s101::{Decoder, Msg};
use crate::tester::{self, Grade};
use crate::tree::tests::Fake;
use std::time::{Duration, Instant};

const FIXTURE: &str = include_str!("../tests/fixtures/getdir-root-reply.hex");

#[test]
fn another_providers_reply_reads() {
    let bytes: Vec<u8> = FIXTURE.lines().filter(|l| !l.starts_with('#')).flat_map(|l| l.split_whitespace()).map(|b| u8::from_str_radix(b, 16).unwrap()).collect();
    let mut d = Decoder::default();
    let msgs = d.push(&bytes);
    assert_eq!(d.crc_errors, 0);
    let Some(Msg::Ember(p)) = msgs.first() else { panic!("no Glow message") };
    let items = glow::decode(p).unwrap();
    let names: Vec<String> = items.iter().filter_map(|i| if let Item::Element(e) = i { e.identifier.clone() } else { None }).collect();
    assert_eq!(names, ["Control Surface 1", "Control Surface 2", "Control Surface 3"]);
    assert!(items.iter().all(|i| matches!(i, Item::Element(e) if e.kind == Kind::Node && e.path.len() == 1 && e.is_online == Some(true))));
}

fn serve(control: bool) -> (String, &'static Fake) {
    let fake: &'static Fake = Box::leak(Box::new(Fake::new(control)));
    let l = crate::provider::bind(0, true).unwrap();
    let addr = l.local_addr().unwrap().to_string();
    std::thread::spawn(move || crate::provider::serve(l, fake));
    (addr, fake)
}

#[test]
fn the_tester_passes_the_wbs_ember_tree() {
    let (addr, _) = serve(false);
    let (checks, tree) = tester::run(&addr);
    for c in &checks {
        assert_eq!(c.grade, Grade::Pass, "{}: {}", c.name, c.detail);
    }
    assert_eq!(tree[&vec![1]].identifier.as_deref(), Some("WBS Ember tree"));
    assert!(tree.contains_key(&vec![1, 2, 2, 4, 3]), "an API block's value walked");
    assert_eq!(tree[&vec![1, 3, 1]].kind, Kind::Matrix);
    // the tester flags a tree that lies
    let mut bad = tree.clone();
    bad.get_mut(&vec![1, 2, 2, 5]).unwrap().value = Some(Value::Real(99.0));
    bad.get_mut(&vec![1, 3, 1]).unwrap().connections[0].sources = vec![42];
    let c = tester::check_tree(&bad);
    assert_eq!(c.iter().filter(|c| c.grade == Grade::Fail).map(|c| c.name).collect::<Vec<_>>(), ["parameters", "matrices"]);
}

fn until(c: &mut Conn, what: impl Fn(&Conn) -> bool) {
    let t = Instant::now();
    while !what(c) {
        assert!(t.elapsed() < Duration::from_secs(5), "timed out");
        c.pump(Duration::from_millis(50)).unwrap();
    }
}

#[test]
fn a_consumer_sets_connects_and_invokes_under_control_only() {
    let (addr, fake) = serve(false);
    let mut c = Conn::open(&addr, Duration::from_secs(2)).unwrap();
    c.get_directory(&[1, 2, 2]).unwrap();
    until(&mut c, |c| c.tree.contains_key(&vec![1, 2, 2, 5]));
    c.set(&[1, 2, 2, 5], Value::Real(2.0)).unwrap();
    // refused: the value as it is comes back
    until(&mut c, |c| c.messages >= 2);
    assert_eq!(c.tree[&vec![1, 2, 2, 5]].value, Some(Value::Real(-3.0)));
    assert!(fake.sets.lock().unwrap().is_empty());
    let id = c.invoke(&[1, 2, 2, 7], &[]).unwrap();
    until(&mut c, |c| c.results.contains_key(&id));
    assert!(!c.results[&id].0);

    let (addr, fake) = serve(true);
    let mut c = Conn::open(&addr, Duration::from_secs(2)).unwrap();
    c.get_directory(&[1, 2, 2]).unwrap();
    until(&mut c, |c| c.tree.contains_key(&vec![1, 2, 2, 5]));
    c.set(&[1, 2, 2, 6], Value::Int(0)).unwrap();
    until(&mut c, |_| !fake.sets.lock().unwrap().is_empty());
    assert_eq!(fake.sets.lock().unwrap()[0].0, "timer/a/mode");
    c.connect(&[1, 3, 1], 2, &[2], glow::OP_CONNECT).unwrap();
    until(&mut c, |c| c.tree.get(&vec![1, 3, 1]).is_some_and(|m| m.connections.iter().any(|x| x.target == 2 && x.sources == vec![2])));
    let id = c.invoke(&[1, 2, 2, 4, 5], &[Value::Str("{\"go\": 1}".into())]).unwrap();
    until(&mut c, |c| c.results.contains_key(&id));
    assert!(c.results[&id].0);
    assert!(fake.posts.lock().unwrap().iter().any(|(p, b)| p == "/api/timer" && b["go"] == 1));
}

/// A live provider (WBS_EMBER_TEST_ADDR, e.g. 127.0.0.1:9000): the tester passes it, and nothing it says names the
/// unsaid word. `cargo test -p wbs-ember -- --ignored`.
#[test]
#[ignore]
fn a_live_tree() {
    let addr = std::env::var("WBS_EMBER_TEST_ADDR").unwrap_or_else(|_| "127.0.0.1:9000".into());
    let (checks, tree) = tester::run(&addr);
    for c in &checks {
        eprintln!("{:?} {}: {}", c.grade, c.name, c.detail);
        assert_ne!(c.grade, Grade::Fail, "{}: {}", c.name, c.detail);
    }
    let all: Vec<_> = tree.values().map(|e| e.json().to_string()).collect();
    let lower = all.join("\n").to_lowercase();
    assert!(!lower.contains(&["c", "b", "c"].concat()), "the unsaid word is in the tree");
    eprintln!("{} elements, {} bytes of fields: clean", tree.len(), lower.len());
}
