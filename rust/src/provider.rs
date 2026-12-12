// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The transmitter: an Ember+ provider of the WBS Ember tree on TCP :9000 (WBS_EMBER_PORT). Each consumer its own
//! thread: GetDirectory answered from the Tap as it is now, Subscribe / Unsubscribe, a parameter set, a matrix
//! connection changed, a function invoked; keep-alives answered. What a consumer has seen (a directory asked, a
//! subscription) is watched: read again once a second while it is connected, and only what changed is sent. A
//! write goes out to every consumer at once.

use crate::glow::{self, Element, Item, Kind};
use crate::s101::{self, Decoder, Msg};
use crate::tree::{Source, Tree};
use serde_json::{json, Value as J};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

const MAX_CLIENTS: usize = 32;
const MAX_WATCHED: usize = 512;
const TICK: Duration = Duration::from_secs(1);
/// Directories read again a tick (round the watched ones in turn)
const PER_TICK: usize = 24;
/// No reading again while a consumer is still asking (walking): this long after its last request
const QUIET: Duration = Duration::from_secs(2);

pub struct Client {
    pub peer: String,
    pub since: f64,
    pub tx: Sender<Vec<Element>>,
    pub watched: Arc<Mutex<usize>>,
    pub requests: Arc<Mutex<u64>>,
}

fn clients() -> MutexGuard<'static, Vec<Client>> {
    static C: OnceLock<Mutex<Vec<Client>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Vec::new())).lock().unwrap_or_else(|e| e.into_inner())
}

/// Send `els` to every consumer.
pub fn broadcast(els: &[Element]) {
    clients().retain(|c| c.tx.send(els.to_vec()).is_ok());
}

/// Serve the tree of `src` on `listener` (a thread each consumer).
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

fn send(s: &mut TcpStream, payload: &[u8]) -> Result<(), String> {
    for f in s101::ember_frames(payload) {
        s.write_all(&f).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// What GetDirectory on `path` answers, and the elements it told of.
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

/// What a watched path holds now (each element by its path).
fn now_at(t: &Tree, path: &[u32]) -> Vec<Element> {
    let mut v = if path.is_empty() { Vec::new() } else { t.element(path).into_iter().collect() };
    if v.first().is_none_or(|e| e.kind == Kind::Node) {
        v.extend(t.children(path).unwrap_or_default());
    }
    v
}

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
    loop {
        match s.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                last_heard = Instant::now();
                for m in dec.push(&buf[..n]) {
                    match m {
                        Msg::KeepaliveRequest => s.write_all(&s101::keepalive_response()).map_err(|e| e.to_string())?,
                        Msg::KeepaliveResponse => {}
                        Msg::Ember(p) => {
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
        // a write elsewhere: to this consumer too
        while let Ok(els) = rx.try_recv() {
            for e in &els {
                seen.insert(e.path.clone(), e.clone());
            }
            send(&mut s, &glow::elements(&els))?;
        }
        if last_tick.elapsed() >= TICK && !watched.is_empty() && last_request.elapsed() >= QUIET {
            last_tick = Instant::now();
            let mut changed = Vec::new();
            // the next PER_TICK watched directories after the last one read, round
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
        // a consumer silent for ten minutes, keep-alives too, is gone
        if last_heard.elapsed() > Duration::from_secs(600) {
            return Err("silent".into());
        }
    }
}

fn handle(s: &mut TcpStream, tree: &Tree, items: Vec<Item>, watched: &mut BTreeSet<Vec<u32>>, seen: &mut BTreeMap<Vec<u32>, Element>) -> Result<(), String> {
    for it in items {
        match it {
            Item::Command { path, cmd: glow::GET_DIRECTORY, .. } => {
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
                    // nothing there: an empty root collection says so
                    None => send(s, &glow::root(Vec::new()))?,
                }
            }
            Item::Command { path, cmd: glow::SUBSCRIBE, .. } => {
                if watched.len() < MAX_WATCHED {
                    watched.insert(path);
                }
            }
            Item::Command { path, cmd: glow::UNSUBSCRIBE, .. } => {
                watched.remove(&path);
            }
            Item::Command { path, cmd: glow::INVOKE, invocation, .. } => {
                let (id, args) = invocation.unwrap_or((0, Vec::new()));
                let r = tree.invoke(&path, &args);
                if let Err(e) = &r {
                    crate::event(format!("invoke {}: {e}", dotted(&path)));
                } else {
                    crate::event(format!("invoked {}", dotted(&path)));
                }
                let (ok, v) = match r {
                    Ok(v) => (true, v),
                    Err(e) => (false, vec![glow::Value::Str(e)]),
                };
                send(s, &glow::invocation_result(id, ok, &v))?;
            }
            Item::Command { .. } => {}
            Item::Element(e) => {
                let wrote = if e.kind == Kind::Parameter && e.value.is_some() {
                    Some(tree.set(&e.path, e.value.as_ref().unwrap()))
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
                        // as it still is: the consumer shows the value it has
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

pub fn dotted(p: &[u32]) -> String {
    p.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(".")
}

/// Bind the port: every interface, or only this machine (`local`).
pub fn bind(port: u16, local: bool) -> std::io::Result<TcpListener> {
    let a: SocketAddr = if local { ([127, 0, 0, 1], port).into() } else { ([0, 0, 0, 0], port).into() };
    TcpListener::bind(a)
}

pub fn status() -> J {
    json!(clients()
        .iter()
        .map(|c| json!({"peer": c.peer, "since": c.since, "watched": *c.watched.lock().unwrap(), "requests": *c.requests.lock().unwrap()}))
        .collect::<Vec<_>>())
}

pub fn count() -> usize {
    clients().len()
}
