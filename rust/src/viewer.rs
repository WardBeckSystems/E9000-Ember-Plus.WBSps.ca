// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The receiver: an Ember+ viewer. One provider is open at a time. It stays open while the face asks for it (it
//! closes 20 s after the last ask). The viewer walks only what is opened on the face (GetDirectory on each node
//! expanded). It keeps what the provider sends after that, and it sets, connects and invokes for the face.
//!
//! Why a separate file: the viewer is one job, apart from the tester (tester.rs) and the provider. lib.rs calls
//! `want`, `ask`, `status`, `facts` and `parse_path`.

use crate::connection::{address_of, ConsumerConnection};
use crate::glow::{Element, Kind, Value};
use crate::provider::dotted;
use serde_json::{json, Value as J};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// The time that a provider stays open after the last ask. Why: the face polls; a closed face must close it.
const KEEP_OPEN: Duration = Duration::from_secs(20);
/// The period of the keep-alive requests. Why: the provider must not close a quiet viewer.
const KEEPALIVE: Duration = Duration::from_secs(5);
/// The max. number of elements in one status. Why: a big tree must not make a too big reply.
const SHOW_MAX: usize = 3000;

/// A write that the face asks for: a set, a connection change or an invocation.
///
/// Why: the viewer thread owns the connection, so the API sends the writes to it on a channel.
pub enum Ask {
    Set(Vec<u32>, J),
    Connect(Vec<u32>, u32, Vec<u32>, i64),
    Invoke(Vec<u32>, Vec<J>),
}

/// The open provider: its address, state, expanded paths, tree, results and counts.
///
/// Why: the viewer thread writes it, and the API reads it.
#[derive(Default)]
struct Open {
    addr: String,
    state: String,
    error: Option<String>,
    expand: BTreeSet<Vec<u32>>,
    asked_at: Option<Instant>,
    tree: BTreeMap<Vec<u32>, Element>,
    results: Vec<J>,
    stats: J,
    tx: Option<Sender<Ask>>,
}

/// Locks the state of the open provider. Why: the API and the viewer thread share it.
fn open() -> MutexGuard<'static, Open> {
    static O: OnceLock<Mutex<Open>> = OnceLock::new();
    O.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// Reads a path "1.2.3" or "1/2/3" (empty: the root; None: not numbers). Why: the face sends paths as text.
pub fn parse_path(s: &str) -> Option<Vec<u32>> {
    let s = s.trim().trim_matches('.');
    if s.is_empty() {
        return Some(Vec::new());
    }
    s.split(['.', '/']).map(|x| x.trim().parse().ok()).collect()
}

/// Opens `addr` (a new viewer thread when it is another provider) and walks the `expand` paths.
///
/// Why: the face asks for this each poll. The ask keeps the provider open.
pub fn want(addr: &str, expand: &[Vec<u32>]) {
    let addr = address_of(addr);
    let mut o = open();
    if o.addr != addr {
        o.addr = addr.clone();
        o.state = "connecting".into();
        o.error = None;
        o.tree.clear();
        o.results.clear();
        o.expand.clear();
        o.tx = None;
        let (tx, rx) = channel();
        o.tx = Some(tx);
        std::thread::Builder::new().name("ember-viewer".into()).spawn(move || run(addr, rx)).ok();
    }
    o.asked_at = Some(Instant::now());
    o.expand = expand.iter().cloned().collect();
}

/// Sends a write to the viewer thread. Why: the face's set, connect and invoke. Errors: no provider open.
pub fn ask(a: Ask) -> Result<(), String> {
    let o = open();
    o.tx.as_ref().ok_or("no provider open")?.send(a).map_err(|_| "the provider is closed".to_string())
}

/// Runs the viewer of `addr`: it walks the expanded paths, does the writes, sends keep-alives and copies the tree.
///
/// Why: the connection lives in this thread until the face stops asking or the provider closes.
fn run(addr: String, rx: Receiver<Ask>) {
    let still = |o: &Open| o.addr == addr && o.asked_at.is_some_and(|t| t.elapsed() < KEEP_OPEN);
    let mut c = match ConsumerConnection::open(&addr, Duration::from_secs(3)) {
        Ok(c) => c,
        Err(e) => {
            let mut o = open();
            if o.addr == addr {
                o.state = "error".into();
                o.error = Some(e);
                o.addr.clear();
            }
            return;
        }
    };
    crate::event(format!("viewer opened {addr}"));
    let mut asked: BTreeSet<Vec<u32>> = BTreeSet::new();
    let mut last_keepalive = Instant::now();
    let mut pending: BTreeMap<i32, Vec<u32>> = BTreeMap::new();
    let r: Result<(), String> = (|| {
        c.get_directory(&[])?;
        asked.insert(Vec::new());
        loop {
            let expand = {
                let o = open();
                if !still(&o) {
                    return Ok(());
                }
                o.expand.clone()
            };
            for p in expand.difference(&asked.clone()) {
                c.get_directory(p)?;
                asked.insert(p.clone());
            }
            while let Ok(a) = rx.try_recv() {
                match a {
                    Ask::Set(p, v) => {
                        let t = c.tree.get(&p).and_then(|e| e.parameter_type);
                        let enum_names: Vec<(String, i64)> = c.tree.get(&p).map(|e| e.enum_map.clone()).unwrap_or_default();
                        // The face can give an enum by its name.
                        let v = match (&v, enum_names.is_empty()) {
                            (J::String(s), false) => enum_names.iter().find(|(k, _)| k == s).map(|(_, n)| json!(n)).unwrap_or(v),
                            _ => v,
                        };
                        let val = Value::from_json(&v, t).ok_or("a value of the parameter's type")?;
                        c.set(&p, val)?;
                    }
                    Ask::Connect(p, t, s, op) => c.connect(&p, t, &s, op)?,
                    Ask::Invoke(p, args) => {
                        let types: Vec<i64> = c.tree.get(&p).and_then(|e| e.arguments.clone()).unwrap_or_default().iter().map(|a| a.0).collect();
                        let vals: Vec<Value> = args.iter().enumerate().filter_map(|(i, a)| Value::from_json(a, types.get(i).copied())).collect();
                        let id = c.invoke(&p, &vals)?;
                        pending.insert(id, p);
                    }
                }
            }
            if last_keepalive.elapsed() > KEEPALIVE {
                last_keepalive = Instant::now();
                c.keepalive()?;
            }
            c.pump(Duration::from_millis(100))?;
            // Copy what came, for the face.
            let mut o = open();
            if o.addr != addr {
                return Ok(());
            }
            o.state = "live".into();
            o.tree = c.tree.clone();
            for (id, (ok, r)) in std::mem::take(&mut c.results) {
                let path = pending.remove(&id).unwrap_or_default();
                o.results.push(json!({"id": id, "path": dotted(&path), "success": ok, "result": r.iter().map(Value::json).collect::<Vec<_>>(), "t": wbs_common::now_f64()}));
                let n = o.results.len();
                if n > 20 {
                    o.results.drain(..n - 20);
                }
            }
            o.stats = json!({
                "messages": c.messages, "bytes": c.bytes_in, "frames": c.decoder.frames, "crc_errors": c.decoder.checksum_errors,
                "bad_frames": c.decoder.bad_frames, "decode_errors": c.decode_errors, "elements": c.tree.len(),
                "keepalive_ms": c.keepalive_round_trip.map(|d| (d.as_secs_f64() * 1e4).round() / 10.0),
            });
        }
    })();
    let mut o = open();
    if o.addr == addr {
        match r {
            Ok(()) => {
                o.addr.clear();
                o.state = "closed".into();
            }
            Err(e) => {
                o.state = "error".into();
                o.error = Some(e.clone());
                o.addr.clear();
                crate::event(format!("viewer {addr}: {e}"));
            }
        }
        o.tx = None;
    }
}

/// Gives the open provider for GET /api/ember: the elements under the root and under each expanded node.
///
/// Why: the face draws the tree that it has opened. Null when `addr` is not the open provider.
pub fn status(addr: Option<&str>) -> J {
    let o = open();
    let addr = addr.map(address_of);
    if addr.is_none() || addr.as_deref() != Some(o.addr.as_str()) && o.state != "error" {
        return J::Null;
    }
    let shown = |p: &Vec<u32>| p.len() == 1 || o.expand.contains(&p[..p.len() - 1]);
    let els: Vec<J> = o.tree.values().filter(|e| shown(&e.path)).take(SHOW_MAX).map(|e| {
        let mut j = e.json();
        if e.kind == Kind::Node {
            j["open"] = json!(o.expand.contains(&e.path));
        }
        j
    }).collect();
    json!({"addr": addr, "state": o.state, "error": o.error, "elements": els, "known": o.tree.len(), "results": o.results, "stats": o.stats})
}

/// Gives (a provider is live, the number of elements known). Why: the devices list shows the viewer.
pub fn facts() -> (bool, usize) {
    let o = open();
    (o.state == "live" && !o.addr.is_empty(), o.tree.len())
}
