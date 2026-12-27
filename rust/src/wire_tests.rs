// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The tests over the wire: a recorded reply of another provider is read; the WBS (Ward-Beck Systems) Ember tree is served on a socket,
//! walked and passed by the tester, and written to by a consumer.
//!
//! Why a separate file: these tests use the socket, the provider, the tester and the fake source together. They are
//! not the unit tests of one file.

use crate::connection::ConsumerConnection;
use crate::ber::Tlv;
use crate::glow::{self, Contents, Element, FunctionContents, Item, Kind, NodeContents, Value};
use crate::s101::{Decoder, Message};
use crate::tester::{self, Grade};
use crate::tree::tests::Fake;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A recorded GetDirectory reply of another provider (hexadecimal). Why: the reader must read a provider that is not ours.
const FIXTURE: &str = include_str!("../tests/fixtures/getdir-root-reply.hex");

/// Checks that the recorded reply reads: three nodes, online.
#[test]
fn another_providers_reply_reads() {
    let bytes: Vec<u8> = FIXTURE.lines().filter(|line| !line.starts_with('#')).flat_map(|line| line.split_whitespace()).map(|hexadecimal_byte| u8::from_str_radix(hexadecimal_byte, 16).unwrap()).collect();
    let mut decoder = Decoder::default();
    let messages = decoder.push(&bytes);
    assert_eq!(decoder.checksum_errors, 0);
    let Some(Message::Ember(payload)) = messages.first() else { panic!("no Glow message") };
    let items = glow::decode(payload).unwrap().items;
    let names: Vec<String> = items.iter().filter_map(|item| if let Item::Element(element) = item { element.identifier.clone() } else { None }).collect();
    assert_eq!(names, ["Control Surface 1", "Control Surface 2", "Control Surface 3"]);
    assert!(items.iter().all(|item| matches!(item, Item::Element(element) if element.kind() == Kind::Node && element.path.len() == 1 && element.is_online() == Some(true))));
}

/// Held by the tests that broadcast a write. Why: a broadcast goes to each consumer of the process, so the consumer
/// test must not see the writes of the walk test (a stale matrix would undo its crosspoint).
static WRITES: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Serves a fake tree on a free port of this machine. Gives its address and the fake. Why: each test needs a provider.
fn serve(control: bool) -> (String, &'static Fake) {
    let fake: &'static Fake = Box::leak(Box::new(Fake::new(control)));
    let listener = crate::provider::bind(0, true).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || crate::provider::serve(listener, fake));
    (address, fake)
}

/// Checks that the tester passes the WBS Ember tree, and fails a tree that is not correct.
#[test]
fn the_tester_passes_the_wbs_ember_tree() {
    let (address, _) = serve(false);
    let (checks, tree) = tester::run(&address);
    for check in &checks {
        assert_eq!(check.grade, Grade::Pass, "{}: {}", check.name, check.detail);
    }
    assert_eq!(tree[&vec![1]].identifier.as_deref(), Some("WBS Ember tree"));
    assert!(tree.contains_key(&vec![1, 2, 2, 4, 3]), "an API block's value walked");
    assert_eq!(tree[&vec![1, 3, 1]].kind(), Kind::Matrix);
    // The tester finds a tree that is not correct.
    let mut bad = tree.clone();
    bad.get_mut(&vec![1, 2, 2, 5]).unwrap().parameter_to_change().unwrap().value = Some(Value::Real(99.0));
    bad.get_mut(&vec![1, 3, 1]).unwrap().matrix_to_change().unwrap().connections[0].sources = vec![42];
    let checks = tester::check_tree(&bad);
    assert_eq!(checks.iter().filter(|check| check.grade == Grade::Fail).map(|check| check.name).collect::<Vec<_>>(), ["parameters", "matrices"]);
}

/// Checks that the walk is whole while another consumer writes: a broadcast matrix element comes before the answer of
/// its node, and the tester still waits for that answer (CI failed "labels at 1.3.2 not in the tree", Tap #66).
#[test]
fn the_walk_is_whole_while_another_consumer_writes() {
    let _writes_held = WRITES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for _ in 0..20 {
        let (address, fake) = serve(false);
        let matrix = crate::tree::Tree::new(fake).element(&[1, 3, 1]).unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_for_writer = stop.clone();
        let writer = std::thread::spawn(move || {
            while !stop_for_writer.load(std::sync::atomic::Ordering::Relaxed) {
                crate::provider::broadcast(std::slice::from_ref(&matrix));
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        let (checks, _) = tester::run(&address);
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        writer.join().unwrap();
        for check in &checks {
            assert_eq!(check.grade, Grade::Pass, "{}: {}", check.name, check.detail);
        }
    }
}

/// Reads until `what` is true, at most 5 seconds. Why: the answers come over the socket some time later.
fn until(consumer: &mut ConsumerConnection, what: impl Fn(&ConsumerConnection) -> bool) {
    let started = Instant::now();
    while !what(consumer) {
        assert!(started.elapsed() < Duration::from_secs(5), "timed out");
        consumer.pump(Duration::from_millis(50)).unwrap();
    }
}

/// Held by the tests of the hold-to-talk keys. Why: the holds are one list for the process, and each test has its own
/// fake with the same key.
static TALK: Mutex<()> = Mutex::new(());

/// The hold-to-talk key and the latched key of the fake's module "zcoms".
const TALKBACK: [u32; 4] = [1, 2, 3, 4];
const MICROPHONE: [u32; 4] = [1, 2, 3, 5];

/// Serves a fake with the hold-to-talk key. Why: the tests of that key.
fn serve_talk() -> (String, &'static Fake) {
    let fake: &'static Fake = Box::leak(Box::new(Fake { talk: true, ..Fake::new(true) }));
    let listener = crate::provider::bind(0, true).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || crate::provider::serve(listener, fake));
    (address, fake)
}

/// Opens a consumer that has read the module "zcoms". Why: a consumer asks before it writes.
fn talker(address: &str) -> ConsumerConnection {
    let mut consumer = ConsumerConnection::open(address, Duration::from_secs(2)).unwrap();
    consumer.get_directory(&[1, 2, 3]).unwrap();
    until(&mut consumer, |connection_state| connection_state.tree.contains_key(MICROPHONE.as_slice()));
    consumer
}

/// The values that the fake got for `key`, in order. Why: a press is true, a release false.
fn written(fake: &Fake, key: &str) -> Vec<bool> {
    fake.sets.lock().unwrap().iter().filter(|(path, _)| path == key).map(|(_, value)| value.as_bool().unwrap()).collect()
}

/// Waits until the fake got `expected` for `key`, at most `limit`. Why: the provider writes on its own thread.
fn wait_written(fake: &Fake, key: &str, expected: &[bool], limit: Duration) {
    let started = Instant::now();
    while written(fake, key) != expected {
        assert!(started.elapsed() < limit, "{key}: {:?}, expected {expected:?}", written(fake, key));
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A connection that closes while TALKBACK is held releases the key. The latched `MIC ON` stays as it was set.
#[test]
fn a_closed_connection_releases_the_held_talk_key() {
    let _talk_held = TALK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (address, fake) = serve_talk();
    let mut consumer = talker(&address);
    consumer.set(&MICROPHONE, Value::Boolean(true)).unwrap();
    consumer.set(&TALKBACK, Value::Boolean(true)).unwrap();
    wait_written(fake, "zcoms/talkback", &[true], Duration::from_secs(5));
    drop(consumer);
    wait_written(fake, "zcoms/talkback", &[true, false], Duration::from_secs(2));
    assert_eq!(written(fake, "zcoms/mic"), [true], "a latched key is not released");

    // A key that the consumer released itself is not written again when it closes.
    let (address, fake) = serve_talk();
    let mut consumer = talker(&address);
    consumer.set(&TALKBACK, Value::Boolean(true)).unwrap();
    consumer.set(&TALKBACK, Value::Boolean(false)).unwrap();
    wait_written(fake, "zcoms/talkback", &[true, false], Duration::from_secs(5));
    drop(consumer);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(written(fake, "zcoms/talkback"), [true, false]);
}

/// A key that two consumers hold stays on until the last of them goes. A consumer that answers keep-alives holds its
/// key for longer than the silence limit.
#[test]
fn a_key_held_by_two_is_released_by_the_last() {
    let _talk_held = TALK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (address, fake) = serve_talk();
    let mut first = talker(&address);
    first.set(&TALKBACK, Value::Boolean(true)).unwrap();
    wait_written(fake, "zcoms/talkback", &[true], Duration::from_secs(5));
    let mut second = talker(&address);
    second.set(&TALKBACK, Value::Boolean(true)).unwrap();
    wait_written(fake, "zcoms/talkback", &[true, true], Duration::from_secs(5));
    drop(first);
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(5) {
        second.pump(Duration::from_millis(50)).expect("a consumer that answers keep-alives is not closed");
    }
    assert_eq!(written(fake, "zcoms/talkback"), [true, true], "the second consumer still holds it");
    drop(second);
    wait_written(fake, "zcoms/talkback", &[true, true, false], Duration::from_secs(2));
}

/// A link that drops sends no close: a consumer that holds a key and answers no keep-alive is closed, and the key
/// released.
#[test]
fn a_silent_holder_is_closed_and_its_key_released() {
    use std::io::{Read, Write};
    let _talk_held = TALK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (address, fake) = serve_talk();
    let mut press = Element::new(Kind::Parameter, TALKBACK.to_vec(), "");
    press.parameter_to_change().unwrap().value = Some(Value::Boolean(true));
    let mut stream = std::net::TcpStream::connect(&address).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    for frame in crate::s101::ember_frames(&glow::elements(&[press])) {
        stream.write_all(&frame).unwrap();
    }
    wait_written(fake, "zcoms/talkback", &[true], Duration::from_secs(5));
    // The socket stays open and says nothing more.
    wait_written(fake, "zcoms/talkback", &[true, false], Duration::from_secs(6));
    let outcome = stream.read_to_end(&mut Vec::new());
    assert!(outcome.is_ok() || outcome.as_ref().is_err_and(|error| error.kind() == std::io::ErrorKind::ConnectionReset), "closed: {outcome:?}");
}

/// Checks that a consumer can set, connect and invoke only while CONTROL is on.
#[test]
fn a_consumer_sets_connects_and_invokes_under_control_only() {
    let _writes_held = WRITES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (address, fake) = serve(false);
    let mut consumer = ConsumerConnection::open(&address, Duration::from_secs(2)).unwrap();
    consumer.get_directory(&[1, 2, 2]).unwrap();
    until(&mut consumer, |connection_state| connection_state.tree.contains_key(&vec![1, 2, 2, 5]));
    consumer.set(&[1, 2, 2, 5], Value::Real(2.0)).unwrap();
    // Refused: the value comes back as it is.
    until(&mut consumer, |connection_state| connection_state.messages >= 2);
    assert_eq!(consumer.tree[&vec![1, 2, 2, 5]].parameter().unwrap().value, Some(Value::Real(-3.0)));
    assert!(fake.sets.lock().unwrap().is_empty());
    let id = consumer.invoke(&[1, 2, 2, 7], &[]).unwrap();
    until(&mut consumer, |connection_state| connection_state.results.contains_key(&id));
    assert!(!consumer.results[&id].0);

    let (address, fake) = serve(true);
    let mut consumer = ConsumerConnection::open(&address, Duration::from_secs(2)).unwrap();
    consumer.get_directory(&[1, 2, 2]).unwrap();
    until(&mut consumer, |connection_state| connection_state.tree.contains_key(&vec![1, 2, 2, 5]));
    consumer.set(&[1, 2, 2, 6], Value::Integer(0)).unwrap();
    until(&mut consumer, |_| !fake.sets.lock().unwrap().is_empty());
    assert_eq!(fake.sets.lock().unwrap()[0].0, "timer/a/mode");
    consumer.connect(&[1, 3, 1], 2, &[2], glow::OPERATION_CONNECT).unwrap();
    until(&mut consumer, |connection_state| connection_state.tree.get(&vec![1, 3, 1]).is_some_and(|matrix| matrix.matrix().unwrap().connections.iter().any(|connection| connection.target == 2 && connection.sources == vec![2])));
    let id = consumer.invoke(&[1, 2, 2, 4, 5], &[Value::Text("{\"go\": 1}".into())]).unwrap();
    until(&mut consumer, |connection_state| connection_state.results.contains_key(&id));
    assert!(consumer.results[&id].0);
    assert!(fake.posts.lock().unwrap().iter().any(|(path, body)| path == "/api/timer" && body["go"] == 1));
}

/// A web page's HTTP (HyperText Transfer Protocol) POST that carries S101 frames in its body (a keep-alive and a GetDirectory) gets 0 bytes and the
/// connection closes; a consumer that starts with a frame is still answered (Tap #68).
#[test]
fn an_http_post_with_frames_gets_nothing() {
    use std::io::{Read, Write};
    let (address, _) = serve(true);
    let mut frames = crate::s101::keepalive_request();
    for frame in crate::s101::ember_frames(&glow::command(&[], Kind::Node, glow::GET_DIRECTORY, None)) {
        frames.extend(frame);
    }
    let mut post = format!(
        "POST / HTTP/1.1\r\nHost: {address}\r\nOrigin: https://evil.example\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n",
        frames.len()
    )
    .into_bytes();
    post.extend(&frames);
    let mut stream = std::net::TcpStream::connect(&address).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    stream.write_all(&post).unwrap();
    let mut got = Vec::new();
    let outcome = stream.read_to_end(&mut got);
    assert!(got.is_empty(), "{} bytes back: {:02x?}", got.len(), &got[..got.len().min(24)]);
    assert!(outcome.is_ok() || matches!(outcome.as_ref().map_err(|error| error.kind()), Err(std::io::ErrorKind::ConnectionReset)), "closed, not timed out: {outcome:?}");
    // The same frames alone: answered.
    let mut stream = std::net::TcpStream::connect(&address).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    stream.write_all(&frames).unwrap();
    let mut buffer = [0u8; 4096];
    let byte_count = stream.read(&mut buffer).unwrap();
    assert!(byte_count > 0 && buffer[0] == crate::s101::BEGIN_OF_FRAME, "{byte_count}");
}

/// A port taken at the start serves soon after it is freed (Tap #74).
#[test]
fn a_taken_port_serves_when_freed() {
    let fake: &'static Fake = Box::leak(Box::new(Fake::new(false)));
    let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = held.local_addr().unwrap().port();
    let binding = crate::listen(port, true, Duration::from_millis(50), fake);
    assert!(!binding.serving() && binding.port_taken());
    drop(held);
    let started = Instant::now();
    while !binding.serving() && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(binding.served(), Some((port, true)));
    let mut consumer = ConsumerConnection::open(&format!("127.0.0.1:{port}"), Duration::from_secs(2)).unwrap();
    consumer.get_directory(&[]).unwrap();
    until(&mut consumer, |connection_state| connection_state.tree.contains_key(&vec![1]));
}

/// Checks a live provider (WBS_EMBER_TEST_ADDR, for example 127.0.0.1:9000): the tester passes it, and nothing that
/// it sends has the unsaid word. Run it with `cargo test -p wbs-ember -- --ignored`.
#[test]
#[ignore]
fn a_live_tree() {
    let address = std::env::var("WBS_EMBER_TEST_ADDR").unwrap_or_else(|_| "127.0.0.1:9000".into());
    let (checks, tree) = tester::run(&address);
    for check in &checks {
        eprintln!("{:?} {}: {}", check.grade, check.name, check.detail);
        assert_ne!(check.grade, Grade::Fail, "{}: {}", check.name, check.detail);
    }
    let all: Vec<_> = tree.values().map(|element| element.json().to_string()).collect();
    let lower = all.join("\n").to_lowercase();
    assert!(!lower.contains(&["c", "b", "c"].concat()), "the unsaid word is in the tree");
    eprintln!("{} elements, {} bytes of fields: clean", tree.len(), lower.len());
}

/// Checks that the provider closes a consumer that sends a message with no end (issue #1).
#[test]
fn the_provider_closes_a_consumer_that_never_ends_a_message() {
    use std::io::{Read, Write};
    let (address, _) = serve(false);
    let mut stream = std::net::TcpStream::connect(&address).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut body = vec![0, crate::s101::MESSAGE_EMBER, crate::s101::COMMAND_EMBER, 1, crate::s101::FLAG_FIRST, crate::s101::DTD_GLOW, 0];
    body.resize(body.len() + (1 << 19), 0x55);
    let first = crate::s101::frame(&body);
    body[4] = 0;
    let middle = crate::s101::frame(&body);
    stream.write_all(&first).unwrap();
    // The write fails when the provider has closed.
    for _ in 0..((2 * crate::s101::MAXIMUM_MESSAGE) >> 19) {
        if stream.write_all(&middle).is_err() {
            break;
        }
    }
    // Writes of other tests can come first; the end of the stream (or a reset) comes when the provider closes.
    let outcome = stream.read_to_end(&mut Vec::new());
    assert!(outcome.is_ok() || outcome.as_ref().is_err_and(|error| error.kind() == std::io::ErrorKind::ConnectionReset), "closed, not timed out: {outcome:?}");
}

/// What a scripted provider was sent. Why: the tests check the requests.
type Received = Arc<Mutex<Vec<Item>>>;

/// Serves a provider that answers each item with the Glow payloads that `answer` gives for it. It answers keep-alives
/// while `keepalives` is true. Gives its address and what it was sent. Why: the tests need trees that the WBS Ember
/// tree does not have, and providers that misbehave.
fn scripted(keepalives: bool, answer: impl Fn(&Item) -> Vec<Vec<u8>> + Send + Sync + 'static) -> (String, Received) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let received: Received = Default::default();
    let log = received.clone();
    let answer = Arc::new(answer);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let (log, answer) = (log.clone(), answer.clone());
            std::thread::spawn(move || {
                let mut decoder = Decoder::default();
                let mut buffer = [0u8; 4096];
                loop {
                    let byte_count = match stream.read(&mut buffer) {
                        Ok(0) | Err(_) => return,
                        Ok(byte_count) => byte_count,
                    };
                    for message in decoder.push(&buffer[..byte_count]) {
                        let mut replies: Vec<u8> = Vec::new();
                        match message {
                            Message::KeepaliveRequest if keepalives => replies = crate::s101::keepalive_response(),
                            Message::Ember(payload) => {
                                for item in glow::decode(&payload).unwrap().items {
                                    replies.extend(answer(&item).iter().flat_map(|reply| crate::s101::ember_frames(reply).concat()));
                                    log.lock().unwrap().push(item);
                                }
                            }
                            _ => {}
                        }
                        if stream.write_all(&replies).is_err() {
                            return;
                        }
                    }
                }
            });
        }
    });
    (address, received)
}

/// Gives the path of a GetDirectory command (None for another item). Why: the scripted providers answer it.
fn directory_asked(item: &Item) -> Option<&[u32]> {
    match item {
        Item::Command { path, command_number: glow::GET_DIRECTORY, .. } => Some(path),
        _ => None,
    }
}

/// Gives the grade and the detail of the check `name`. Why: the tests read one check.
fn graded(checks: &[tester::Check], name: &str) -> (Grade, String) {
    checks.iter().find(|check| check.name == name).map(|check| (check.grade, check.detail.clone())).unwrap_or_else(|| panic!("no check {name}"))
}

/// Checks that the tester warns (not fails) for an element that it does not know, and reads the rest (issue #2).
#[test]
fn the_tester_warns_for_an_unknown_element() {
    let (address, _) = scripted(true, |item| match directory_asked(item) {
        Some([]) => vec![glow::root(vec![Tlv::application(99, Vec::new()), Element::new(Kind::Parameter, vec![1], "gain").tlv(false)])],
        _ => Vec::new(),
    });
    let (checks, tree) = tester::run(&address);
    assert!(tree.contains_key(&vec![1]));
    let (grade, detail) = graded(&checks, "decode");
    assert_eq!(grade, Grade::Warn, "{detail}");
    assert!(detail.contains("application tag 99"), "{detail}");
}

/// Held by the tests that use the viewer. Why: the process has one viewer.
static VIEWER: Mutex<()> = Mutex::new(());

/// Asks the viewer for `address` as the face does each poll, until `what` is true of its status. Gives the status.
///
/// Why: the viewer runs in its own thread, and it stays open while it is asked for.
fn viewer_until(address: &str, expand: &[Vec<u32>], limit: Duration, what: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
    let started = Instant::now();
    loop {
        crate::viewer::want(address, expand);
        let status = crate::viewer::status(Some(address));
        if what(&status) {
            return status;
        }
        assert!(started.elapsed() < limit, "timed out: {status}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Checks that the viewer ends with an error when a provider goes silent with its connection open (issue #3).
#[test]
fn the_viewer_notices_a_provider_that_stops_answering() {
    let _viewer_held = VIEWER.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (address, _) = scripted(false, |item| match directory_asked(item) {
        Some([]) => vec![glow::root(vec![Element::new(Kind::Node, vec![1], "node").tlv(false)])],
        _ => Vec::new(),
    });
    viewer_until(&address, &[], Duration::from_secs(5), |status| status["state"] == "live");
    let silent_from = Instant::now();
    // The limit (5 s) after the first keep-alive (at 5 s). The status is read with no new ask: an ask opens the provider again.
    let status = loop {
        let status = crate::viewer::status(Some(&address));
        if status["state"] == "error" {
            break status;
        }
        assert!(silent_from.elapsed() < Duration::from_secs(14), "timed out: {status}");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(status["error"], "the provider stopped answering keep-alives");
    assert!(silent_from.elapsed() > Duration::from_secs(5), "not before the limit");
}

/// Checks that a provider that sends bytes is not overdue, and a silent one is (issue #3).
#[test]
fn any_byte_from_the_provider_is_a_sign_of_life() {
    let (address, _) = scripted(true, |_| Vec::new());
    let mut consumer = ConsumerConnection::open(&address, Duration::from_secs(2)).unwrap();
    let limit = Duration::from_millis(200);
    assert!(!consumer.keepalive_overdue(limit));
    consumer.keepalive().unwrap();
    until(&mut consumer, |connection_state| connection_state.keepalive_round_trip.is_some());
    std::thread::sleep(limit * 2);
    assert!(!consumer.keepalive_overdue(limit), "answered");
    let (address, _) = scripted(false, |_| Vec::new());
    let mut consumer = ConsumerConnection::open(&address, Duration::from_secs(2)).unwrap();
    consumer.keepalive().unwrap();
    std::thread::sleep(limit * 2);
    // A later request does not start the time again.
    consumer.keepalive().unwrap();
    assert!(consumer.keepalive_overdue(limit));
}

/// Checks that a write to a provider that never reads ends in an error and does not hang (issue #3).
#[test]
fn a_write_to_a_provider_that_never_reads_ends_in_an_error() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut consumer = ConsumerConnection::open(&listener.local_addr().unwrap().to_string(), Duration::from_secs(2)).unwrap();
    let _accepted = listener.accept().unwrap();
    let (done, outcome) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let value = Value::Octets(vec![0; 1 << 20]);
        let error = (0..200).find_map(|_| consumer.set(&[1], value.clone()).err());
        done.send(error).ok();
    });
    let error = outcome.recv_timeout(Duration::from_secs(60)).expect("the write hung");
    assert_eq!(error.as_deref(), Some("the provider stopped taking data"));
}

/// Gives a stream parameter at `path` of the stream `identifier`. Why: the stream tests need several.
fn streamed(path: &[u32], identifier: i64, descriptor: Option<(i64, i64)>) -> Element {
    let mut element = Element::new(Kind::Parameter, path.to_vec(), &format!("meter {}", path.last().unwrap()));
    element.parameter_to_change().unwrap().stream_identifier = Some(identifier);
    element.parameter_to_change().unwrap().stream_descriptor = descriptor;
    element
}

/// Serves `parameters` at the root; each Subscribe gets `entries`. Why: the stream tests need a provider with meters.
fn streaming(parameters: Vec<Element>, entries: Vec<(i64, Value)>) -> (String, Received) {
    scripted(true, move |item| match item {
        Item::Command { path, command_number: glow::GET_DIRECTORY, .. } if path.is_empty() => vec![glow::root(parameters.iter().map(|element| element.tlv(false)).collect())],
        Item::Command { command_number: glow::SUBSCRIBE, .. } => vec![glow::streams(&entries)],
        _ => Vec::new(),
    })
}

/// Checks integer, real, zero and octet stream entries, the last one shared by three parameters (issue #4).
#[test]
fn stream_entries_set_the_values_of_their_parameters() {
    let floats = [-6.0f32, -12.5, 3.0];
    let cases: [(i64, i64, Vec<u8>); 3] = [
        (21, 4, floats.iter().flat_map(|value| value.to_le_bytes()).collect()),
        (10, 2, [-6i16, -12, 3].iter().flat_map(|value| value.to_be_bytes()).collect()),
        (23, 8, floats.iter().flat_map(|value| (*value as f64).to_le_bytes()).collect()),
    ];
    for (format, size, octets) in cases {
        let mut parameters = vec![streamed(&[1], 1, None), streamed(&[2], 2, None), streamed(&[3], 3, None)];
        parameters.extend((0..3).map(|position| streamed(&[4 + position as u32], 7, Some((format, position * size)))));
        parameters[2].parameter_to_change().unwrap().value = Some(Value::Integer(99));
        let mut entries = vec![(1, Value::Integer(-640)), (2, Value::Real(0.5)), (3, Value::Integer(0)), (7, Value::Octets(octets))];
        // Entries of other streams too, so that the collection takes several S101 packets.
        entries.extend((100..400).map(|identifier| (identifier, Value::Integer(identifier))));
        assert!(crate::s101::ember_frames(&glow::streams(&entries)).len() > 1);
        let (address, _) = streaming(parameters, entries);
        let mut consumer = ConsumerConnection::open(&address, Duration::from_secs(2)).unwrap();
        consumer.get_directory(&[]).unwrap();
        until(&mut consumer, |connection_state| connection_state.tree.contains_key(&vec![6]));
        consumer.subscribe(&[1], true).unwrap();
        until(&mut consumer, |connection_state| connection_state.tree[&vec![6]].parameter().unwrap().value.is_some());
        let values: Vec<Value> = (1..=6).map(|number| consumer.tree[&vec![number]].parameter().unwrap().value.clone().unwrap()).collect();
        let shared: [Value; 3] = if format == 10 { [Value::Integer(-6), Value::Integer(-12), Value::Integer(3)] } else { [Value::Real(-6.0), Value::Real(-12.5), Value::Real(3.0)] };
        assert_eq!(values[..3], [Value::Integer(-640), Value::Real(0.5), Value::Integer(0)]);
        assert_eq!(values[3..], shared, "format {format}");
        assert!(consumer.decode_errors.is_empty() && consumer.decode_warnings.is_empty());
    }
}

/// Checks that the viewer subscribes to the streams of the open nodes only, and unsubscribes when a node or the
/// viewer closes (issue #4).
#[test]
fn the_viewer_subscribes_while_a_node_is_open() {
    let _viewer_held = VIEWER.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (address, received) = scripted(true, |item| match item {
        Item::Command { path, command_number: glow::GET_DIRECTORY, .. } if path.is_empty() => vec![glow::root(vec![Element::new(Kind::Node, vec![1], "node").tlv(false)])],
        Item::Command { path, command_number: glow::GET_DIRECTORY, .. } if path == &[1] => vec![glow::elements(&[streamed(&[1, 1], 5, None)])],
        Item::Command { command_number: glow::SUBSCRIBE, .. } => vec![glow::streams(&[(5, Value::Integer(-20))])],
        _ => Vec::new(),
    });
    let count = |number: i64| received.lock().unwrap().iter().filter(|item| matches!(item, Item::Command { path, command_number, .. } if *command_number == number && path == &[1, 1])).count();
    let wait = |number: i64, times: usize| {
        let started = Instant::now();
        while count(number) < times {
            assert!(started.elapsed() < Duration::from_secs(5), "command {number} not sent");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let open = [vec![1]];
    viewer_until(&address, &open, Duration::from_secs(5), |status| status["elements"].as_array().is_some_and(|elements| elements.iter().any(|element| element["value"] == -20)));
    assert_eq!((count(glow::SUBSCRIBE), count(glow::UNSUBSCRIBE)), (1, 0));
    // A write keeps the open nodes, and so the subscription.
    crate::viewer::keep(&address);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!((count(glow::SUBSCRIBE), count(glow::UNSUBSCRIBE)), (1, 0));
    // The node closes.
    crate::viewer::want(&address, &[]);
    wait(glow::UNSUBSCRIBE, 1);
    // It opens again, then the viewer goes to another provider.
    crate::viewer::want(&address, &open);
    wait(glow::SUBSCRIBE, 2);
    let (other, _) = scripted(true, |_| Vec::new());
    crate::viewer::want(&other, &[]);
    wait(glow::UNSUBSCRIBE, 2);
}

/// Checks the tester's streams check: good descriptors pass; a missing one and a value past the end fail (issue #4).
#[test]
fn the_tester_checks_the_stream_descriptors() {
    let entries = vec![(7, Value::Octets(vec![0; 8]))];
    let (address, _) = streaming(vec![streamed(&[1], 7, Some((21, 0))), streamed(&[2], 7, Some((21, 4)))], entries.clone());
    let (grade, detail) = graded(&tester::run(&address).0, "streams");
    assert_eq!((grade, detail.as_str()), (Grade::Pass, "2 stream parameters in 1 streams"));
    let (address, _) = streaming(vec![streamed(&[1], 7, None), streamed(&[2], 7, Some((21, 6)))], entries);
    let (grade, detail) = graded(&tester::run(&address).0, "streams");
    assert_eq!(grade, Grade::Fail);
    assert!(detail.contains("1: shares stream 7 with no stream descriptor") && detail.contains("2: 4 bytes at offset 6 of a 8 byte stream entry"), "{detail}");
}

/// Checks that the tester fails a default of the wrong type or out of range, and a factor of 0 (issue #5).
#[test]
fn the_tester_checks_defaults_and_factors() {
    let parameter = |number: u32, default_value: Value| {
        let mut element = Element::new(Kind::Parameter, vec![number], "gain");
        element.parameter_to_change().unwrap().parameter_type = Some(glow::TYPE_INTEGER);
        element.parameter_to_change().unwrap().minimum = Some(Value::Integer(-10));
        element.parameter_to_change().unwrap().maximum = Some(Value::Integer(10));
        element.parameter_to_change().unwrap().default_value = Some(default_value);
        element
    };
    let good = std::collections::BTreeMap::from([(vec![1], parameter(1, Value::Integer(0)))]);
    assert_eq!(graded(&tester::check_tree(&good), "parameters").0, Grade::Pass);
    let mut zero = parameter(3, Value::Integer(0));
    zero.parameter_to_change().unwrap().factor = Some(0);
    let bad = std::collections::BTreeMap::from([(vec![1], parameter(1, Value::Text("a".into()))), (vec![2], parameter(2, Value::Integer(11))), (vec![3], zero)]);
    let (grade, detail) = graded(&tester::check_tree(&bad), "parameters");
    assert_eq!(grade, Grade::Fail);
    assert!(detail.starts_with("3: ") && detail.contains("a factor of 0") && detail.contains("a default out of range"), "{detail}");
}

/// Gives the node at `path`, online or not. Why: the offline tests need both.
fn node(path: &[u32], online: bool) -> Element {
    let mut element = Element::new(Kind::Node, path.to_vec(), &format!("slot {}", path.last().unwrap()));
    element.contents = Contents::Node(NodeContents { is_online: Some(online), ..NodeContents::default() });
    element
}

/// Checks that the tester does not ask an offline node, passes the walk, and tells of it (issue #6).
#[test]
fn the_tester_does_not_walk_offline_nodes() {
    let (address, received) = scripted(true, |item| match directory_asked(item) {
        Some([]) => vec![glow::root(vec![node(&[1], true).tlv(false), node(&[2], false).tlv(false)])],
        Some([1]) => vec![glow::elements(&[Element::new(Kind::Parameter, vec![1, 1], "gain")])],
        // The offline node never answers.
        _ => Vec::new(),
    });
    let started = Instant::now();
    let (checks, _) = tester::run(&address);
    let (grade, detail) = graded(&checks, "walk");
    assert_eq!(grade, Grade::Pass, "{detail}");
    assert!(detail.contains("1 offline node not walked"), "{detail}");
    assert!(started.elapsed() < tester::ANSWER_TIME);
    assert!(!received.lock().unwrap().iter().any(|item| directory_asked(item) == Some(&[2])));
}

/// Checks that a node that comes online is walked, with what is below it (issue #6).
#[test]
fn a_node_that_comes_online_is_walked() {
    let (address, _) = scripted(true, |item| match directory_asked(item) {
        Some([]) => vec![glow::root(vec![node(&[1], true).tlv(false), node(&[2], false).tlv(false)])],
        // While node 1 is read, node 2 comes online.
        Some([1]) => vec![glow::elements(&[node(&[2], true)]), glow::elements(&[Element::new(Kind::Parameter, vec![1, 1], "gain")])],
        Some([2]) => vec![glow::elements(&[Element::new(Kind::Parameter, vec![2, 1], "gain")])],
        _ => Vec::new(),
    });
    let (checks, tree) = tester::run(&address);
    assert!(tree.contains_key(&vec![2, 1]));
    let (grade, detail) = graded(&checks, "walk");
    assert!(grade == Grade::Pass && !detail.contains("offline"), "{detail}");
    // A node asked while online that goes offline and comes back counts as not walked.
    let (address, _) = scripted(true, |_| vec![glow::elements(&[node(&[1], false)]), glow::elements(&[node(&[1], true)])]);
    let mut changing = ConsumerConnection::open(&address, Duration::from_secs(2)).unwrap();
    changing.asked.insert(vec![1], Instant::now());
    changing.get_directory(&[]).unwrap();
    until(&mut changing, |connection_state| connection_state.messages >= 2);
    assert_eq!(changing.unwalked(), [vec![1]]);
}

/// Checks that the viewer refuses a value or an argument of the wrong type, sends nothing for it, and stays live (issue #7).
#[test]
fn the_viewer_refuses_a_write_that_does_not_fit() {
    let _viewer_held = VIEWER.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (address, received) = scripted(true, |item| match directory_asked(item) {
        Some([]) => {
            let mut gain = Element::new(Kind::Parameter, vec![1], "gain");
            gain.parameter_to_change().unwrap().value = Some(Value::Integer(3));
            let mut function = Element::new(Kind::Function, vec![2], "add");
            function.contents = Contents::Function(FunctionContents { arguments: Some(vec![(glow::TYPE_INTEGER, "first".into()), (glow::TYPE_INTEGER, "second".into())]), result: None });
            vec![glow::root(vec![gain.tlv(false), function.tlv(false)])]
        }
        _ => Vec::new(),
    });
    let writes = || received.lock().unwrap().iter().filter(|item| directory_asked(item).is_none()).cloned().collect::<Vec<_>>();
    let refusals = |status: &serde_json::Value| status["results"].as_array().map_or(0, Vec::len);
    let live = |count: usize| viewer_until(&address, &[], Duration::from_secs(5), |status| status["state"] == "live" && status["known"] == 2 && refusals(status) == count);
    live(0);
    use crate::viewer::{ask, Ask};
    // The type is not sent by this provider: the value tells it.
    ask(Ask::Set(vec![1], serde_json::json!("abc"))).unwrap();
    assert_eq!(live(1)["results"][0]["result"][0], "not a value of type integer");
    ask(Ask::Invoke(vec![2], vec![serde_json::json!("x"), serde_json::json!(2)])).unwrap();
    assert_eq!(live(2)["results"][1]["result"][0], "argument 1 is not a value of type integer");
    ask(Ask::Invoke(vec![2], vec![serde_json::json!(2)])).unwrap();
    assert_eq!(live(3)["results"][2]["result"][0], "the function takes 2 arguments, 1 given");
    assert!(writes().is_empty(), "{:?}", writes());
    // Good writes go out, and the refusal of the parameter goes.
    ask(Ask::Set(vec![1], serde_json::json!("7"))).unwrap();
    ask(Ask::Invoke(vec![2], vec![serde_json::json!("1"), serde_json::json!(2)])).unwrap();
    live(2);
    let started = Instant::now();
    while writes().len() < 3 {
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", writes());
        std::thread::sleep(Duration::from_millis(10));
    }
    let sent = writes();
    assert!(sent.iter().any(|item| matches!(item, Item::Element(element) if element.parameter().is_some_and(|parameter| parameter.value == Some(Value::Integer(7))))), "{sent:?}");
    assert!(sent.iter().any(|item| matches!(item, Item::Command { command_number: glow::INVOKE, invocation: Some((_, values)), .. } if values == &[Value::Integer(1), Value::Integer(2)])), "{sent:?}");
}

/// With WBS_CONTROL_PEERS set, a consumer at an address that is not listed reads, and its set, connection and
/// invocation change nothing, although CONTROL is on.
#[test]
fn an_unlisted_address_reads_and_does_not_write() {
    let _writes_held = WRITES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    wbs_common::guard::set_control_peers(Some("192.0.2.10"));
    let fake: &'static Fake = Box::leak(Box::new(Fake::new(true)));
    let listener = crate::provider::bind(0, true).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || crate::provider::serve_callers(listener, fake, |_| Some("192.0.2.99".parse().unwrap())));
    let mut consumer = ConsumerConnection::open(&address, Duration::from_secs(2)).unwrap();
    consumer.get_directory(&[1, 2, 2]).unwrap();
    until(&mut consumer, |connection_state| connection_state.tree.contains_key(&vec![1, 2, 2, 6]));
    consumer.set(&[1, 2, 2, 6], Value::Integer(0)).unwrap();
    consumer.connect(&[1, 3, 1], 2, &[2], glow::OPERATION_CONNECT).unwrap();
    // The invocation is answered after the set and the connection were handled.
    let id = consumer.invoke(&[1, 2, 2, 4, 5], &[Value::Text("{\"go\": 1}".into())]).unwrap();
    until(&mut consumer, |connection_state| connection_state.results.contains_key(&id));
    assert!(!consumer.results[&id].0);
    assert!(fake.sets.lock().unwrap().is_empty());
    assert!(fake.posts.lock().unwrap().is_empty());
    wbs_common::guard::set_control_peers(None);
}
