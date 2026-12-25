// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The transmitter: an Ember+ provider of the WBS (Ward-Beck Systems) Ember tree on TCP (Transmission
//! Control Protocol) :9000 (WBS_EMBER_PORT). Each consumer has its
//! own thread. The thread answers GetDirectory from the Tap as it is now, Subscribe / Unsubscribe, a parameter set, a
//! matrix connection change, a function invoked, and the keep-alives. The provider watches what a consumer has seen
//! (a directory asked, a subscription): it reads it again each 1 s while the consumer is connected, and sends only
//! what changed. A write goes out to each consumer at once.
//!
//! Why a separate file: the TCP side of the transmitter is one job, apart from the tree (tree.rs). lib.rs calls
//! `bind` and `serve`.

use crate::glow::{self, Element, Item, Kind};
use crate::s101::{self, Decoder, Message};
use crate::tree::{Source, Tree};
use serde_json::{json, Value as JsonValue};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// The largest number of consumers. Why: each consumer has a thread.
const MAXIMUM_CLIENTS: usize = 32;
/// The largest number of watched paths of one consumer. Why: each watched path is read again each tick.
const MAXIMUM_WATCHED: usize = 512;
/// The period of the watch. Why: a change shows on the consumer in about 1 second at most.
const TICK: Duration = Duration::from_secs(1);
/// The directories read again in one tick (the watched directories in turn). Why: a big watch must not load the Tap.
const PER_TICK: usize = 24;
/// The time after the last request before the watch reads again. Why: no reads again while a consumer still walks.
const QUIET: Duration = Duration::from_secs(2);

/// One connected consumer. Why: GET /api/ember lists the consumers, and a write goes to each of them.
pub struct Client {
    pub peer: String,
    pub since: f64,
    /// The channel to the consumer's thread (the writes of other consumers).
    pub sender: Sender<Vec<Element>>,
    pub watched: Arc<Mutex<usize>>,
    pub requests: Arc<Mutex<u64>>,
}

/// Gives the consumers connected now. Why: `serve`, `broadcast` and the status share the list.
fn clients() -> MutexGuard<'static, Vec<Client>> {
    static CLIENTS: OnceLock<Mutex<Vec<Client>>> = OnceLock::new();
    CLIENTS.get_or_init(|| Mutex::new(Vec::new())).lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Sends `changed_elements` to each consumer. A consumer whose thread ended is removed. Why: each consumer must see a write.
pub fn broadcast(changed_elements: &[Element]) {
    clients().retain(|client| client.sender.send(changed_elements.to_vec()).is_ok());
}

/// Serves the tree of `source` on `listener`, with a thread for each consumer (at most 32).
///
/// Why: the WBS Ember tree must answer many consumers at the same time.
pub fn serve(listener: TcpListener, source: &'static dyn Source) {
    serve_callers(listener, source, |stream| stream.peer_addr().ok().map(|address| address.ip()));
}

/// `serve`, with the address of each caller from `address_of`. Why: a test gives an address of another machine.
pub(crate) fn serve_callers(listener: TcpListener, source: &'static dyn Source, address_of: fn(&TcpStream) -> Option<IpAddr>) {
    for stream in listener.incoming().flatten() {
        if clients().len() >= MAXIMUM_CLIENTS {
            continue;
        }
        let peer = stream.peer_addr().map(|address| address.to_string()).unwrap_or_default();
        // Ember+ carries no token: `WBS_CONTROL_PEERS` decides by the address alone.
        let may_write = wbs_common::guard::control_write_allowed(address_of(&stream), None);
        let (sender, receiver) = channel();
        let watched = Arc::new(Mutex::new(0));
        let requests = Arc::new(Mutex::new(0));
        clients().push(Client { peer: peer.clone(), since: wbs_common::now_f64(), sender, watched: watched.clone(), requests: requests.clone() });
        crate::event(format!("consumer {peer} connected"));
        std::thread::Builder::new()
            .name("ember-consumer".into())
            .spawn(move || {
                let reason = session(stream, source, receiver, &watched, &requests, may_write).err().unwrap_or_default();
                clients().retain(|client| client.peer != peer);
                crate::event(format!("consumer {peer} left{}", if reason.is_empty() { String::new() } else { format!(" ({reason})") }));
            })
            .ok();
    }
}

/// Sends a Glow payload in S101 frames. Why: each answer and change goes out so.
fn send(stream: &mut TcpStream, payload: &[u8]) -> Result<(), String> {
    for frame in s101::ember_frames(payload) {
        stream.write_all(&frame).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Gives what GetDirectory on `path` answers, and the elements that it told of (None: no such path).
///
/// Why: the session keeps what it told, so that the watch sends only changes.
fn directory(tree: &Tree, path: &[u32]) -> Option<(Vec<u8>, Vec<Element>)> {
    let children = tree.children(path)?;
    if path.is_empty() {
        return Some((glow::root(children.iter().map(|element| element.tlv(false)).collect()), children));
    }
    let mut asked = tree.element(path)?;
    let mut told = vec![asked.clone()];
    if asked.kind == Kind::Node {
        told.extend(children.iter().cloned());
        asked.children = children;
    }
    Some((glow::elements(&[asked]), told))
}

/// Gives what a watched path holds now (the element and its children). Why: the watch compares it with what was sent.
fn now_at(tree: &Tree, path: &[u32]) -> Vec<Element> {
    let mut elements = if path.is_empty() { Vec::new() } else { tree.element(path).into_iter().collect() };
    if elements.first().is_none_or(|element| element.kind == Kind::Node) {
        elements.extend(tree.children(path).unwrap_or_default());
    }
    elements
}

/// Runs one consumer: reads its requests, sends the writes of others, and sends the changes of its watched paths.
///
/// Why: each consumer has its own state. A consumer silent for 10 minutes (keep-alives too) is closed, and so is a
/// connection whose first byte is not an S101 frame start (Tap #68).
fn session(mut stream: TcpStream, source: &'static dyn Source, receiver: Receiver<Vec<Element>>, watched_count: &Mutex<usize>, requests: &Mutex<u64>, may_write: bool) -> Result<(), String> {
    stream.set_read_timeout(Some(Duration::from_millis(100))).ok();
    stream.set_nodelay(true).ok();
    let mut decoder = Decoder::default();
    let mut watched: BTreeSet<Vec<u32>> = BTreeSet::new();
    let mut seen: BTreeMap<Vec<u32>, Element> = BTreeMap::new();
    let mut last_tick = Instant::now();
    let mut last_heard = Instant::now();
    let mut last_request = Instant::now();
    let mut cursor: Vec<u32> = Vec::new();
    let mut buffer = [0u8; 16384];
    let tree = Tree::new(source);
    let mut first = true;
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(byte_count) => {
                // An Ember+ consumer starts with an S101 frame. Anything else (an HTTP (HyperText Transfer Protocol) POST of a web page that hides
                // frames in its body) is closed unread: the decoder would skip the text and run the frames (Tap #68).
                if first && buffer[0] != s101::BEGIN_OF_FRAME {
                    return Err(format!("not Ember+: the first byte is 0x{:02X}, not an S101 frame start; closed", buffer[0]));
                }
                first = false;
                last_heard = Instant::now();
                for message in decoder.push(&buffer[..byte_count]) {
                    match message {
                        Message::KeepaliveRequest => stream.write_all(&s101::keepalive_response()).map_err(|error| error.to_string())?,
                        Message::KeepaliveResponse => {}
                        Message::Oversized => return Err(format!("a message over {} bytes: closed", s101::MAXIMUM_MESSAGE)),
                        Message::Ember(payload) => {
                            *requests.lock().unwrap() += 1;
                            last_request = Instant::now();
                            let items = match glow::decode(&payload) {
                                Ok(decoded) => {
                                    if let Some(warning) = decoded.warnings.first() {
                                        crate::event(format!("a message read in part: {warning}"));
                                    }
                                    decoded.items
                                }
                                Err(error) => {
                                    crate::event(format!("a message that does not decode: {error}"));
                                    continue;
                                }
                            };
                            handle(&mut stream, &tree, items, &mut watched, &mut seen, may_write)?;
                            *watched_count.lock().unwrap() = watched.len();
                        }
                    }
                }
            }
            Err(error) if matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(error) => return Err(error.to_string()),
        }
        // A write from another consumer goes to this consumer too.
        while let Ok(written) = receiver.try_recv() {
            for element in &written {
                seen.insert(element.path.clone(), element.clone());
            }
            send(&mut stream, &glow::elements(&written))?;
        }
        if last_tick.elapsed() >= TICK && !watched.is_empty() && last_request.elapsed() >= QUIET {
            last_tick = Instant::now();
            let mut changed = Vec::new();
            // The next PER_TICK watched directories after the last directory read, in a ring.
            let all: Vec<&Vec<u32>> = watched.iter().collect();
            let from = all.iter().position(|path| **path > cursor).unwrap_or(0);
            let turn: Vec<Vec<u32>> = (0..PER_TICK.min(all.len())).map(|offset| all[(from + offset) % all.len()].clone()).collect();
            if let Some(last) = turn.last() {
                cursor = last.clone();
            }
            for path in &turn {
                for element in now_at(&tree, path) {
                    if seen.get(&element.path) != Some(&element) {
                        seen.insert(element.path.clone(), element.clone());
                        changed.push(element);
                    }
                }
            }
            if !changed.is_empty() {
                send(&mut stream, &glow::elements(&changed))?;
            }
        }
        // A consumer that is silent for 10 minutes (keep-alives too) is gone.
        if last_heard.elapsed() > Duration::from_secs(600) {
            return Err("silent".into());
        }
    }
}

/// Does the items of one message: GetDirectory, Subscribe, Unsubscribe, Invoke, a set and a connection change.
///
/// Why: the session calls it for each message. A refused write sends the element as it still is.
fn handle(stream: &mut TcpStream, tree: &Tree, items: Vec<Item>, watched: &mut BTreeSet<Vec<u32>>, seen: &mut BTreeMap<Vec<u32>, Element>, may_write: bool) -> Result<(), String> {
    let allowed = || may_write.then_some(()).ok_or_else(|| wbs_common::guard::CONTROL_PEER_REFUSAL.to_string());
    for item in items {
        match item {
            Item::Command { path, command_number: glow::GET_DIRECTORY, .. } => {
                match directory(tree, &path) {
                    Some((payload, told)) => {
                        for element in told {
                            seen.insert(element.path.clone(), element);
                        }
                        if watched.len() < MAXIMUM_WATCHED {
                            watched.insert(path);
                        }
                        send(stream, &payload)?;
                    }
                    // Nothing there: an empty root collection tells so.
                    None => send(stream, &glow::root(Vec::new()))?,
                }
            }
            Item::Command { path, command_number: glow::SUBSCRIBE, .. } => {
                if watched.len() < MAXIMUM_WATCHED {
                    watched.insert(path);
                }
            }
            Item::Command { path, command_number: glow::UNSUBSCRIBE, .. } => {
                watched.remove(&path);
            }
            Item::Command { path, command_number: glow::INVOKE, invocation, .. } => {
                let (id, arguments) = invocation.unwrap_or((0, Vec::new()));
                let outcome = allowed().and_then(|()| tree.invoke(&path, &arguments));
                if let Err(error) = &outcome {
                    crate::event(format!("invoke {}: {error}", dotted(&path)));
                } else {
                    crate::event(format!("invoked {}", dotted(&path)));
                }
                let (ok, result) = match outcome {
                    Ok(result) => (true, result),
                    Err(error) => (false, vec![glow::Value::Text(error)]),
                };
                send(stream, &glow::invocation_result(id, ok, &result))?;
            }
            Item::Command { .. } => {}
            Item::Element(element) => {
                let wrote = if let (Kind::Parameter, Some(value)) = (element.kind, &element.value) {
                    Some(allowed().and_then(|()| tree.set(&element.path, value)))
                } else if element.kind == Kind::Matrix && !element.connections.is_empty() {
                    Some(allowed().and_then(|()| tree.connect(&element.path, &element.connections)))
                } else {
                    None
                };
                match wrote {
                    Some(Ok(changed_elements)) => {
                        crate::event(format!("set {}", dotted(&element.path)));
                        broadcast(&changed_elements);
                    }
                    Some(Err(why)) => {
                        crate::event(format!("refused {}: {why}", dotted(&element.path)));
                        // Send it as it still is, so that the consumer shows the correct value.
                        if let Some(now) = tree.element(&element.path) {
                            send(stream, &glow::elements(&[now]))?;
                        }
                    }
                    None => {}
                }
            }
            // A consumer sends no results and no streams.
            Item::InvocationResult { .. } | Item::Stream { .. } => {}
        }
    }
    Ok(())
}

/// Gives a path as "1.2.3". Why: the events, the API (Application Programming Interface) and the tester show paths so.
pub fn dotted(path: &[u32]) -> String {
    path.iter().map(|number| number.to_string()).collect::<Vec<_>>().join(".")
}

/// Binds the port: on each interface, or on this machine only (`local`). Why: a quiet Tap serves only itself.
pub fn bind(port: u16, local: bool) -> std::io::Result<TcpListener> {
    let address: SocketAddr = if local { ([127, 0, 0, 1], port).into() } else { ([0, 0, 0, 0], port).into() };
    TcpListener::bind(address)
}

/// Gives each consumer for GET /api/ember: peer, since, watched paths, requests. Why: the face lists them.
pub fn status() -> JsonValue {
    json!(clients()
        .iter()
        .map(|client| json!({"peer": client.peer, "since": client.since, "watched": *client.watched.lock().unwrap(), "requests": *client.requests.lock().unwrap()}))
        .collect::<Vec<_>>())
}

/// Gives the number of consumers. Why: the devices list shows it.
pub fn count() -> usize {
    clients().len()
}
