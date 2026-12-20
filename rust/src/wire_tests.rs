// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The tests over the wire: a recorded reply of another provider is read; the WBS Ember tree is served on a socket,
//! walked and passed by the tester, and written to by a consumer.
//!
//! Why a separate file: these tests use the socket, the provider, the tester and the fake source together. They are
//! not the unit tests of one file.

use crate::connection::ConsumerConnection;
use crate::glow::{self, Item, Kind, Value};
use crate::s101::{Decoder, Message};
use crate::tester::{self, Grade};
use crate::tree::tests::Fake;
use std::time::{Duration, Instant};

/// A recorded GetDirectory reply of another provider (hex). Why: the reader must read a provider that is not ours.
const FIXTURE: &str = include_str!("../tests/fixtures/getdir-root-reply.hex");

/// Checks that the recorded reply reads: three nodes, online.
#[test]
fn another_providers_reply_reads() {
    let bytes: Vec<u8> = FIXTURE.lines().filter(|l| !l.starts_with('#')).flat_map(|l| l.split_whitespace()).map(|b| u8::from_str_radix(b, 16).unwrap()).collect();
    let mut d = Decoder::default();
    let msgs = d.push(&bytes);
    assert_eq!(d.checksum_errors, 0);
    let Some(Message::Ember(p)) = msgs.first() else { panic!("no Glow message") };
    let items = glow::decode(p).unwrap();
    let names: Vec<String> = items.iter().filter_map(|i| if let Item::Element(e) = i { e.identifier.clone() } else { None }).collect();
    assert_eq!(names, ["Control Surface 1", "Control Surface 2", "Control Surface 3"]);
    assert!(items.iter().all(|i| matches!(i, Item::Element(e) if e.kind == Kind::Node && e.path.len() == 1 && e.is_online == Some(true))));
}

/// Held by the tests that broadcast a write. Why: a broadcast goes to each consumer of the process, so the consumer
/// test must not see the writes of the walk test (a stale matrix would undo its crosspoint).
static WRITES: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Serves a fake tree on a free port of this machine. Gives its address and the fake. Why: each test needs a provider.
fn serve(control: bool) -> (String, &'static Fake) {
    let fake: &'static Fake = Box::leak(Box::new(Fake::new(control)));
    let l = crate::provider::bind(0, true).unwrap();
    let addr = l.local_addr().unwrap().to_string();
    std::thread::spawn(move || crate::provider::serve(l, fake));
    (addr, fake)
}

/// Checks that the tester passes the WBS Ember tree, and fails a tree that is not correct.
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
    // The tester finds a tree that is not correct.
    let mut bad = tree.clone();
    bad.get_mut(&vec![1, 2, 2, 5]).unwrap().value = Some(Value::Real(99.0));
    bad.get_mut(&vec![1, 3, 1]).unwrap().connections[0].sources = vec![42];
    let c = tester::check_tree(&bad);
    assert_eq!(c.iter().filter(|c| c.grade == Grade::Fail).map(|c| c.name).collect::<Vec<_>>(), ["parameters", "matrices"]);
}

/// Checks that the walk is whole while another consumer writes: a broadcast matrix element comes before the answer of
/// its node, and the tester still waits for that answer (CI failed "labels at 1.3.2 not in the tree", Tap #66).
#[test]
fn the_walk_is_whole_while_another_consumer_writes() {
    let _w = WRITES.lock().unwrap_or_else(|e| e.into_inner());
    for _ in 0..20 {
        let (addr, fake) = serve(false);
        let m = crate::tree::Tree::new(fake).element(&[1, 3, 1]).unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let s2 = stop.clone();
        let writer = std::thread::spawn(move || {
            while !s2.load(std::sync::atomic::Ordering::Relaxed) {
                crate::provider::broadcast(std::slice::from_ref(&m));
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        let (checks, _) = tester::run(&addr);
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        writer.join().unwrap();
        for c in &checks {
            assert_eq!(c.grade, Grade::Pass, "{}: {}", c.name, c.detail);
        }
    }
}

/// Reads until `what` is true, max. 5 s. Why: the answers come over the socket some time later.
fn until(c: &mut ConsumerConnection, what: impl Fn(&ConsumerConnection) -> bool) {
    let t = Instant::now();
    while !what(c) {
        assert!(t.elapsed() < Duration::from_secs(5), "timed out");
        c.pump(Duration::from_millis(50)).unwrap();
    }
}

/// Checks that a consumer can set, connect and invoke only while CONTROL is on.
#[test]
fn a_consumer_sets_connects_and_invokes_under_control_only() {
    let _w = WRITES.lock().unwrap_or_else(|e| e.into_inner());
    let (addr, fake) = serve(false);
    let mut c = ConsumerConnection::open(&addr, Duration::from_secs(2)).unwrap();
    c.get_directory(&[1, 2, 2]).unwrap();
    until(&mut c, |c| c.tree.contains_key(&vec![1, 2, 2, 5]));
    c.set(&[1, 2, 2, 5], Value::Real(2.0)).unwrap();
    // Refused: the value comes back as it is.
    until(&mut c, |c| c.messages >= 2);
    assert_eq!(c.tree[&vec![1, 2, 2, 5]].value, Some(Value::Real(-3.0)));
    assert!(fake.sets.lock().unwrap().is_empty());
    let id = c.invoke(&[1, 2, 2, 7], &[]).unwrap();
    until(&mut c, |c| c.results.contains_key(&id));
    assert!(!c.results[&id].0);

    let (addr, fake) = serve(true);
    let mut c = ConsumerConnection::open(&addr, Duration::from_secs(2)).unwrap();
    c.get_directory(&[1, 2, 2]).unwrap();
    until(&mut c, |c| c.tree.contains_key(&vec![1, 2, 2, 5]));
    c.set(&[1, 2, 2, 6], Value::Integer(0)).unwrap();
    until(&mut c, |_| !fake.sets.lock().unwrap().is_empty());
    assert_eq!(fake.sets.lock().unwrap()[0].0, "timer/a/mode");
    c.connect(&[1, 3, 1], 2, &[2], glow::OPERATION_CONNECT).unwrap();
    until(&mut c, |c| c.tree.get(&vec![1, 3, 1]).is_some_and(|m| m.connections.iter().any(|x| x.target == 2 && x.sources == vec![2])));
    let id = c.invoke(&[1, 2, 2, 4, 5], &[Value::Text("{\"go\": 1}".into())]).unwrap();
    until(&mut c, |c| c.results.contains_key(&id));
    assert!(c.results[&id].0);
    assert!(fake.posts.lock().unwrap().iter().any(|(p, b)| p == "/api/timer" && b["go"] == 1));
}

/// A web page's HTTP POST that carries S101 frames in its body (a keep-alive and a GetDirectory) gets 0 bytes and the
/// connection closes; a consumer that starts with a frame is still answered (Tap #68).
#[test]
fn an_http_post_with_frames_gets_nothing() {
    use std::io::{Read, Write};
    let (addr, _) = serve(true);
    let mut frames = crate::s101::keepalive_request();
    for f in crate::s101::ember_frames(&glow::command(&[], Kind::Node, glow::GET_DIRECTORY, None)) {
        frames.extend(f);
    }
    let mut post = format!(
        "POST / HTTP/1.1\r\nHost: {addr}\r\nOrigin: https://evil.example\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n",
        frames.len()
    )
    .into_bytes();
    post.extend(&frames);
    let mut s = std::net::TcpStream::connect(&addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    s.write_all(&post).unwrap();
    let mut got = Vec::new();
    let r = s.read_to_end(&mut got);
    assert!(got.is_empty(), "{} bytes back: {:02x?}", got.len(), &got[..got.len().min(24)]);
    assert!(r.is_ok() || matches!(r.as_ref().map_err(|e| e.kind()), Err(std::io::ErrorKind::ConnectionReset)), "closed, not timed out: {r:?}");
    // The same frames alone: answered.
    let mut s = std::net::TcpStream::connect(&addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    s.write_all(&frames).unwrap();
    let mut buf = [0u8; 4096];
    let n = s.read(&mut buf).unwrap();
    assert!(n > 0 && buf[0] == crate::s101::BEGIN_OF_FRAME, "{n}");
}

/// A port taken at the start serves soon after it is freed (Tap #74).
#[test]
fn a_taken_port_serves_when_freed() {
    let fake: &'static Fake = Box::leak(Box::new(Fake::new(false)));
    let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let p = held.local_addr().unwrap().port();
    let b = crate::listen(p, true, Duration::from_millis(50), fake);
    assert!(!b.serving() && b.port_taken());
    drop(held);
    let t = Instant::now();
    while !b.serving() && t.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(b.served(), Some((p, true)));
    let mut c = ConsumerConnection::open(&format!("127.0.0.1:{p}"), Duration::from_secs(2)).unwrap();
    c.get_directory(&[]).unwrap();
    until(&mut c, |c| c.tree.contains_key(&vec![1]));
}

/// Checks a live provider (WBS_EMBER_TEST_ADDR, for example 127.0.0.1:9000): the tester passes it, and nothing that
/// it sends has the unsaid word. Run it with `cargo test -p wbs-ember -- --ignored`.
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
