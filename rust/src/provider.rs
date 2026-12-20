// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The transmitter: an Ember+ provider of the WBS Ember tree on TCP :9000 (WBS_EMBER_PORT). Each consumer has its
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
use serde_json::{json, Value as J};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// The max. number of consumers. Why: each consumer has a thread.
const MAX_CLIENTS: usize = 32;
/// The max. number of watched paths of one consumer. Why: each watched path is read again each tick.
const MAX_WATCHED: usize = 512;
/// The period of the watch. Why: a change shows on the consumer in max. approx. 1 s.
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
    pub tx: Sender<Vec<Element>>,
    pub watched: Arc<Mutex<usize>>,
    pub requests: Arc<Mutex<u64>>,
}

/// Gives the consumers connected now. Why: `serve`, `broadcast` and the status share the list.
fn clients() -> MutexGuard<'static, Vec<Client>> {
    static C: OnceLock<Mutex<Vec<Client>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Vec::new())).lock().unwrap_or_else(|e| e.into_inner())
}

/// Sends `els` to each consumer. A consumer whose thread ended is removed. Why: each consumer must see a write.
pub fn broadcast(els: &[Element]) {
    clients().retain(|c| c.tx.send(els.to_vec()).is_ok());
}

/// Serves the tree of `src` on `listener`, with a thread for each consumer (max. 32).
///
/// Why: the WBS Ember tree must answer many consumers at the same time.
pub fn serve(listener: TcpListener, src: &'static dyn Source) {
    for s in listener.incoming().flatten() {
        if clients().len() >= MAX_CLIENTS {
            continue;
        }
        let peer = s.peer_addr().map(|a| a.to_string()).unwrap_or_default();
        let (tx, rx) = channel();
        let watched = Arc::new(Mutex::new(0));
        let requests = Arc::new(Mutex::new(0));
        clients().push(Client { peer: peer.clone(), since: wbs_common::now_f64(), tx, watched: watched.clone(), requests: requests.clone() });
        crate::event(format!("consumer {peer} connected"));
        std::thread::Builder::new()
            .name("ember-consumer".into())
            .spawn(move || {
                let why = session(s, src, rx, &watched, &requests).err().unwrap_or_default();
                clients().retain(|c| c.peer != peer);
                crate::event(format!("consumer {peer} left{}", if why.is_empty() { String::new() } else { format!(" ({why})") }));
            })
            .ok();
    }
}

/// Sends a Glow payload in S101 frames. Why: each answer and change goes out so.
fn send(s: &mut TcpStream, payload: &[u8]) -> Result<(), String> {
    for f in s101::ember_frames(payload) {
        s.write_all(&f).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Gives what GetDirectory on `path` answers, and the elements that it told of (None: no such path).
///
/// Why: the session keeps what it told, so that the watch sends only changes.
fn directory(t: &Tree, path: &[u32]) -> Option<(Vec<u8>, Vec<Element>)> {
    let kids = t.children(path)?;
    if path.is_empty() {
        return Some((glow::root(kids.iter().map(|e| e.tlv(false)).collect()), kids));
    }
    let mut me = t.element(path)?;
    let mut told = vec![me.clone()];
    if me.kind == Kind::Node {
        told.extend(kids.iter().cloned());
        me.children = kids;
    }
    Some((glow::elements(&[me]), told))
}

/// Gives what a watched path holds now (the element and its children). Why: the watch compares it with what was sent.
fn now_at(t: &Tree, path: &[u32]) -> Vec<Element> {
    let mut v = if path.is_empty() { Vec::new() } else { t.element(path).into_iter().collect() };
    if v.first().is_none_or(|e| e.kind == Kind::Node) {
        v.extend(t.children(path).unwrap_or_default());
    }
    v
}

/// Runs one consumer: reads its requests, sends the writes of others, and sends the changes of its watched paths.
///
/// Why: each consumer has its own state. A consumer silent for 10 min (keep-alives too) is closed, and so is a
/// connection whose first byte is not an S101 frame start (Tap #68).
fn session(mut s: TcpStream, src: &'static dyn Source, rx: Receiver<Vec<Element>>, watched_n: &Mutex<usize>, requests: &Mutex<u64>) -> Result<(), String> {
    s.set_read_timeout(Some(Duration::from_millis(100))).ok();
    s.set_nodelay(true).ok();
    let mut dec = Decoder::default();
    let mut watched: BTreeSet<Vec<u32>> = BTreeSet::new();
    let mut seen: BTreeMap<Vec<u32>, Element> = BTreeMap::new();
    let mut last_tick = Instant::now();
    let mut last_heard = Instant::now();
    let mut last_request = Instant::now();
    let mut cursor: Vec<u32> = Vec::new();
    let mut buf = [0u8; 16384];
    let tree = Tree::new(src);
    let mut first = true;
    loop {
        match s.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                // An Ember+ consumer starts with an S101 frame. Anything else (an HTTP POST of a web page that hides
                // frames in its body) is closed unread: the decoder would skip the text and run the frames (Tap #68).
                if first && buf[0] != s101::BEGIN_OF_FRAME {
                    return Err(format!("not Ember+: the first byte is 0x{:02X}, not an S101 frame start; closed", buf[0]));
                }
                first = false;
                last_heard = Instant::now();
                for m in dec.push(&buf[..n]) {
                    match m {
                        Message::KeepaliveRequest => s.write_all(&s101::keepalive_response()).map_err(|e| e.to_string())?,
                        Message::KeepaliveResponse => {}
                        Message::Ember(p) => {
                            *requests.lock().unwrap() += 1;
                            last_request = Instant::now();
                            let items = match glow::decode(&p) {
                                Ok(i) => i,
                                Err(e) => {
                                    crate::event(format!("a message that does not decode: {e}"));
                                    continue;
                                }
                            };
                            handle(&mut s, &tree, items, &mut watched, &mut seen)?;
                            *watched_n.lock().unwrap() = watched.len();
                        }
                    }
                }
            }
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(e.to_string()),
        }
        // A write from another consumer goes to this consumer too.
        while let Ok(els) = rx.try_recv() {
            for e in &els {
                seen.insert(e.path.clone(), e.clone());
            }
            send(&mut s, &glow::elements(&els))?;
        }
        if last_tick.elapsed() >= TICK && !watched.is_empty() && last_request.elapsed() >= QUIET {
            last_tick = Instant::now();
            let mut changed = Vec::new();
            // The next PER_TICK watched directories after the last directory read, in a ring.
            let all: Vec<&Vec<u32>> = watched.iter().collect();
            let from = all.iter().position(|p| **p > cursor).unwrap_or(0);
            let turn: Vec<Vec<u32>> = (0..PER_TICK.min(all.len())).map(|i| all[(from + i) % all.len()].clone()).collect();
            if let Some(l) = turn.last() {
                cursor = l.clone();
            }
            for p in &turn {
                for e in now_at(&tree, p) {
                    if seen.get(&e.path) != Some(&e) {
                        seen.insert(e.path.clone(), e.clone());
                        changed.push(e);
                    }
                }
            }
            if !changed.is_empty() {
                send(&mut s, &glow::elements(&changed))?;
            }
        }
        // A consumer that is silent for 10 min (keep-alives too) is gone.
        if last_heard.elapsed() > Duration::from_secs(600) {
            return Err("silent".into());
        }
    }
}

/// Does the items of one message: GetDirectory, Subscribe, Unsubscribe, Invoke, a set and a connection change.
///
/// Why: the session calls it for each message. A refused write sends the element as it still is.
fn handle(s: &mut TcpStream, tree: &Tree, items: Vec<Item>, watched: &mut BTreeSet<Vec<u32>>, seen: &mut BTreeMap<Vec<u32>, Element>) -> Result<(), String> {
    for it in items {
        match it {
            Item::Command { path, command_number: glow::GET_DIRECTORY, .. } => {
                match directory(tree, &path) {
                    Some((b, els)) => {
                        for e in els {
                            seen.insert(e.path.clone(), e);
                        }
                        if watched.len() < MAX_WATCHED {
                            watched.insert(path);
                        }
                        send(s, &b)?;
                    }
                    // Nothing there: an empty root collection tells so.
                    None => send(s, &glow::root(Vec::new()))?,
                }
            }
            Item::Command { path, command_number: glow::SUBSCRIBE, .. } => {
                if watched.len() < MAX_WATCHED {
                    watched.insert(path);
                }
            }
            Item::Command { path, command_number: glow::UNSUBSCRIBE, .. } => {
                watched.remove(&path);
            }
            Item::Command { path, command_number: glow::INVOKE, invocation, .. } => {
                let (id, args) = invocation.unwrap_or((0, Vec::new()));
                let r = tree.invoke(&path, &args);
                if let Err(e) = &r {
                    crate::event(format!("invoke {}: {e}", dotted(&path)));
                } else {
                    crate::event(format!("invoked {}", dotted(&path)));
                }
                let (ok, v) = match r {
                    Ok(v) => (true, v),
                    Err(e) => (false, vec![glow::Value::Text(e)]),
                };
                send(s, &glow::invocation_result(id, ok, &v))?;
            }
            Item::Command { .. } => {}
            Item::Element(e) => {
                let wrote = if let (Kind::Parameter, Some(v)) = (e.kind, &e.value) {
                    Some(tree.set(&e.path, v))
                } else if e.kind == Kind::Matrix && !e.connections.is_empty() {
                    Some(tree.connect(&e.path, &e.connections))
                } else {
                    None
                };
                match wrote {
                    Some(Ok(els)) => {
                        crate::event(format!("set {}", dotted(&e.path)));
                        broadcast(&els);
                    }
                    Some(Err(why)) => {
                        crate::event(format!("refused {}: {why}", dotted(&e.path)));
                        // Send it as it still is, so that the consumer shows the correct value.
                        if let Some(now) = tree.element(&e.path) {
                            send(s, &glow::elements(&[now]))?;
                        }
                    }
                    None => {}
                }
            }
            Item::InvocationResult { .. } => {}
        }
    }
    Ok(())
}

/// Gives a path as "1.2.3". Why: the events, the API and the tester show paths so.
pub fn dotted(p: &[u32]) -> String {
    p.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(".")
}

/// Binds the port: on each interface, or on this machine only (`local`). Why: a quiet Tap serves only itself.
pub fn bind(port: u16, local: bool) -> std::io::Result<TcpListener> {
    let a: SocketAddr = if local { ([127, 0, 0, 1], port).into() } else { ([0, 0, 0, 0], port).into() };
    TcpListener::bind(a)
}

/// Gives each consumer for GET /api/ember: peer, since, watched paths, requests. Why: the face lists them.
pub fn status() -> J {
    json!(clients()
        .iter()
        .map(|c| json!({"peer": c.peer, "since": c.since, "watched": *c.watched.lock().unwrap(), "requests": *c.requests.lock().unwrap()}))
        .collect::<Vec<_>>())
}

/// Gives the number of consumers. Why: the devices list shows it.
pub fn count() -> usize {
    clients().len()
}
