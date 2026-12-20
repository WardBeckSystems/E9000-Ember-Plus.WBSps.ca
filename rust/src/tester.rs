// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The tester: it opens a connection of its own to a provider, walks its whole tree and checks what it says. It is
//! read only: it sets nothing.
//!
//! Why a separate file: the tester is one job, apart from the viewer (viewer.rs). lib.rs calls `start` and `status`.
//! The checks:
//!
//!   connect      the TCP connection, and the time it took
//!   keep-alive   a keep-alive request answered
//!   root         GetDirectory on the root answered, as Glow
//!   framing      the CRC of each S101 frame is good, no frame is broken, multi-packet messages are joined
//!   decode       each message decodes as Glow
//!   walk         the GetDirectory of each node (and matrix) is answered; the slowest answer
//!   numbers      the paths are unique; each element has an identifier; the identifiers are unique among siblings
//!   parameters   a value of its declared type; the value of an enum is one of its entries; min ≤ value ≤ max
//!   matrices     targets and sources as counted; each connection is between a target and sources that it lists; the
//!                base paths of the labels are in the tree
//!   functions    their arguments and results are described

use crate::connection::{address_of, ConsumerConnection};
use crate::glow::{self, Element, Kind, Value};
use crate::provider::dotted;
use serde_json::{json, Value as J};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// The max. number of elements walked. Why: a very big tree must not fill the memory.
pub const WALK_MAX: usize = 50_000;
/// The max. time of a walk. Why: a slow provider must not keep the test for ever.
pub const WALK_TIME: Duration = Duration::from_secs(90);
/// A directory that has no answer in this time is late. Why: a node with no children can send nothing.
pub const ANSWER_TIME: Duration = Duration::from_secs(5);

/// The result of a check. Why: the face shows pass, warn or fail for each check.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Grade {
    Pass,
    Warn,
    Fail,
}

/// One check: its name, its grade and the detail. Why: the face lists each check.
#[derive(Clone, Debug)]
pub struct Check {
    pub name: &'static str,
    pub grade: Grade,
    pub detail: String,
}

impl Check {
    /// Gives the check as JSON. Why: GET /api/ember sends the checks.
    fn json(&self) -> J {
        json!({"name": self.name, "grade": match self.grade { Grade::Pass => "pass", Grade::Warn => "warn", Grade::Fail => "fail" }, "detail": self.detail})
    }
}

/// Gives a check. Why: a short form for the many checks.
fn ck(name: &'static str, grade: Grade, detail: impl Into<String>) -> Check {
    Check { name, grade, detail: detail.into() }
}

/// Gives the grade of a list of problems: pass when empty, else warn or fail. Why: each check grades so.
fn of(problems: &[String], warn_only: bool) -> Grade {
    match (problems.is_empty(), warn_only) {
        (true, _) => Grade::Pass,
        (false, true) => Grade::Warn,
        (false, false) => Grade::Fail,
    }
}

/// Gives the detail of a check: `ok` when there is no problem, else the count and the first 4 problems.
///
/// Why: the face has room for a short text only.
fn summary(problems: &[String], ok: String) -> String {
    match problems.len() {
        0 => ok,
        n => format!("{n}: {}{}", problems.iter().take(4).cloned().collect::<Vec<_>>().join("; "), if n > 4 { " …" } else { "" }),
    }
}

/// Tests the provider at `addr`. Gives the checks and the tree walked.
///
/// Why: the user asked for an Ember+ tester. The wire tests also run it on the WBS Ember tree.
pub fn run(addr: &str) -> (Vec<Check>, BTreeMap<Vec<u32>, Element>) {
    let mut out = Vec::new();
    let t0 = Instant::now();
    let mut c = match ConsumerConnection::open(addr, Duration::from_secs(3)) {
        Ok(c) => c,
        Err(e) => {
            out.push(ck("connect", Grade::Fail, e));
            return (out, BTreeMap::new());
        }
    };
    out.push(ck("connect", Grade::Pass, format!("{} in {:.1} ms", address_of(addr), t0.elapsed().as_secs_f64() * 1e3)));

    // The keep-alive.
    let _ = c.keepalive();
    let t = Instant::now();
    while c.keepalive_round_trip.is_none() && t.elapsed() < Duration::from_secs(2) {
        if c.pump(Duration::from_millis(50)).is_err() {
            break;
        }
    }
    out.push(match c.keepalive_round_trip {
        Some(d) => ck("keep-alive", Grade::Pass, format!("answered in {:.1} ms", d.as_secs_f64() * 1e3)),
        None => ck("keep-alive", Grade::Warn, "no answer to a keep-alive request in 2 s"),
    });

    // The walk.
    let start = Instant::now();
    let mut gone: Option<String> = None;
    if let Err(e) = c.get_directory(&[]) {
        gone = Some(e);
    }
    let mut late: Vec<String> = Vec::new();
    while gone.is_none() && start.elapsed() < WALK_TIME && c.tree.len() < WALK_MAX {
        for p in c.unwalked() {
            if let Err(e) = c.get_directory(&p) {
                gone = Some(e);
                break;
            }
        }
        if let Err(e) = c.pump(Duration::from_millis(50)) {
            gone = Some(e);
            break;
        }
        let waiting: Vec<Vec<u32>> = c.asked.keys().filter(|p| !c.answered.contains_key(*p)).cloned().collect();
        let stuck: Vec<Vec<u32>> = waiting.iter().filter(|p| c.asked[*p].elapsed() > ANSWER_TIME).cloned().collect();
        for p in &stuck {
            // A node with no children can send nothing: take it as answered, and note it.
            late.push(if p.is_empty() { "root".into() } else { dotted(p) });
            c.answered.insert(p.clone(), ANSWER_TIME);
        }
        if waiting.len() == stuck.len() && c.unwalked().is_empty() {
            // A directory counts as answered when any element at or below it came, and a write of another consumer
            // can bring one before the real answer. So before the walk ends, a keep-alive goes out: a provider answers
            // in order, so each answer asked before it is in when its answer is. Then the walk looks again.
            c.keepalive_round_trip = None;
            if let Err(e) = c.keepalive() {
                gone = Some(e);
                break;
            }
            let t = Instant::now();
            while gone.is_none() && c.keepalive_round_trip.is_none() && t.elapsed() < ANSWER_TIME {
                if let Err(e) = c.pump(Duration::from_millis(50)) {
                    gone = Some(e);
                }
            }
            if c.unwalked().is_empty() {
                break;
            }
        }
    }
    let walk_ms = start.elapsed().as_secs_f64() * 1e3;
    let root_ok = c.answered.get(&Vec::new()).filter(|d| **d < ANSWER_TIME);
    out.push(match (root_ok, c.tree.keys().any(|p| p.len() == 1)) {
        (Some(d), true) => ck("root", Grade::Pass, format!("{} top-level elements in {:.1} ms", c.tree.keys().filter(|p| p.len() == 1).count(), d.as_secs_f64() * 1e3)),
        (Some(_), false) => ck("root", Grade::Fail, "the root answered with nothing in it"),
        (None, _) => ck("root", Grade::Fail, gone.clone().unwrap_or_else(|| "GetDirectory on the root not answered".into())),
    });

    out.push(ck(
        "framing",
        if c.decoder.checksum_errors + c.decoder.bad_frames > 0 { Grade::Fail } else { Grade::Pass },
        format!("{} frames, {} CRC errors, {} broken, {} multi-packet messages", c.decoder.frames, c.decoder.checksum_errors, c.decoder.bad_frames, c.decoder.multi_packet),
    ));
    out.push(ck("decode", of(&c.decode_errors, false), summary(&c.decode_errors, format!("{} messages, all Glow", c.messages))));

    let slowest = c.answered.iter().filter(|(p, _)| !late.contains(&dotted(p))).max_by_key(|(_, d)| **d);
    let nodes = c.tree.values().filter(|e| e.kind == Kind::Node).count();
    let mut walk = format!("{} elements, {nodes} nodes, in {walk_ms:.0} ms", c.tree.len());
    if let Some((p, d)) = slowest {
        walk += &format!("; slowest {} ms at {}", (d.as_secs_f64() * 1e3).round(), if p.is_empty() { "root".into() } else { dotted(p) });
    }
    let grade = if gone.is_some() {
        Grade::Fail
    } else if c.tree.len() >= WALK_MAX || start.elapsed() >= WALK_TIME {
        walk += " (stopped: too big)";
        Grade::Warn
    } else if !late.is_empty() {
        walk += &format!("; {} not answered: {}", late.len(), late.iter().take(4).cloned().collect::<Vec<_>>().join(", "));
        Grade::Warn
    } else {
        Grade::Pass
    };
    if let Some(g) = &gone {
        walk += &format!("; connection lost: {g}");
    }
    out.push(ck("walk", grade, walk));
    out.extend(check_tree(&c.tree));
    (out, c.tree)
}

/// Gives the checks of a walked tree: numbers, parameters, matrices and functions.
///
/// Why: `run` uses it, and the tests check that it finds a tree that is not correct.
pub fn check_tree(tree: &BTreeMap<Vec<u32>, Element>) -> Vec<Check> {
    let mut out = Vec::new();
    // Numbers and identifiers.
    let mut p = Vec::new();
    let mut ids: BTreeMap<(Vec<u32>, String), Vec<u32>> = BTreeMap::new();
    for e in tree.values() {
        match &e.identifier {
            None => p.push(format!("{} has no identifier", dotted(&e.path))),
            Some(id) => {
                let parent = e.path[..e.path.len().saturating_sub(1)].to_vec();
                if let Some(other) = ids.insert((parent, id.clone()), e.path.clone()) {
                    p.push(format!("{} and {} are both \"{id}\"", dotted(&other), dotted(&e.path)));
                }
            }
        }
    }
    out.push(ck("numbers", of(&p, true), summary(&p, format!("{} paths, each identified once among its siblings", tree.len()))));

    // Parameters.
    let mut p = Vec::new();
    let mut n = 0;
    for e in tree.values().filter(|e| e.kind == Kind::Parameter) {
        n += 1;
        let at = dotted(&e.path);
        let Some(v) = &e.value else { continue };
        let ty = e.parameter_type.unwrap_or_else(|| v.type_of());
        let fits = matches!(
            (ty, v),
            (glow::TYPE_INTEGER | glow::TYPE_ENUM, Value::Integer(_)) | (glow::TYPE_REAL, Value::Real(_) | Value::Integer(_)) | (glow::TYPE_STRING, Value::Text(_)) | (glow::TYPE_BOOLEAN, Value::Boolean(_)) | (glow::TYPE_OCTETS, Value::Octets(_)) | (glow::TYPE_TRIGGER, _) | (_, Value::Null)
        );
        if !fits {
            p.push(format!("{at}: a {v:?} for type {ty}"));
            continue;
        }
        if ty == glow::TYPE_ENUM {
            let entries: BTreeSet<i64> = if !e.enum_map.is_empty() {
                e.enum_map.iter().map(|x| x.1).collect()
            } else {
                e.enumeration.as_ref().map(|s| (0..s.split('\n').count() as i64).collect()).unwrap_or_default()
            };
            if let Value::Integer(i) = v {
                if entries.is_empty() {
                    p.push(format!("{at}: an enum without entries"));
                } else if !entries.contains(i) {
                    p.push(format!("{at}: {i} is not one of its entries"));
                }
            }
        }
        let num = |v: &Value| match v {
            Value::Integer(i) => Some(*i as f64),
            Value::Real(r) => Some(*r),
            _ => None,
        };
        if let (Some(x), Some(lo)) = (num(v), e.minimum.as_ref().and_then(num)) {
            if x < lo {
                p.push(format!("{at}: {x} under its minimum {lo}"));
            }
        }
        if let (Some(x), Some(hi)) = (num(v), e.maximum.as_ref().and_then(num)) {
            if x > hi {
                p.push(format!("{at}: {x} over its maximum {hi}"));
            }
        }
    }
    out.push(ck("parameters", of(&p, false), summary(&p, format!("{n} parameters, each value its type and in range"))));

    // Matrices.
    let mut p = Vec::new();
    let mut n = 0;
    for e in tree.values().filter(|e| e.kind == Kind::Matrix) {
        n += 1;
        let at = dotted(&e.path);
        let ts: BTreeSet<u32> = e.targets.clone().unwrap_or_default().into_iter().collect();
        let ss: BTreeSet<u32> = e.sources.clone().unwrap_or_default().into_iter().collect();
        if e.addressing_mode == Some(1) || e.targets.is_some() {
            if let Some(tc) = e.target_count.filter(|tc| e.targets.is_some() && *tc as usize != ts.len()) {
                p.push(format!("{at}: targetCount {tc}, {} targets listed", ts.len()));
            }
            if let Some(sc) = e.source_count.filter(|sc| e.sources.is_some() && *sc as usize != ss.len()) {
                p.push(format!("{at}: sourceCount {sc}, {} sources listed", ss.len()));
            }
        }
        let linear = e.addressing_mode.unwrap_or(0) == 0 && e.targets.is_none();
        for c in &e.connections {
            let t_ok = if linear { e.target_count.is_none_or(|tc| (c.target as i64) < tc) } else { ts.contains(&c.target) };
            if !t_ok {
                p.push(format!("{at}: a connection to target {} it does not have", c.target));
            }
            for s in &c.sources {
                let s_ok = if linear { e.source_count.is_none_or(|sc| (*s as i64) < sc) } else { ss.contains(s) };
                if !s_ok {
                    p.push(format!("{at}: target {} from source {s} it does not have", c.target));
                }
            }
            if e.matrix_type == Some(glow::ONE_TO_MANY) && c.sources.len() > 1 {
                p.push(format!("{at}: oneToN, but target {} has {} sources", c.target, c.sources.len()));
            }
        }
        for (base, _) in &e.labels {
            if !tree.contains_key(base) {
                p.push(format!("{at}: labels at {} not in the tree", dotted(base)));
            }
        }
    }
    out.push(ck("matrices", of(&p, false), summary(&p, format!("{n} matrices, every connection between a target and sources they have"))));

    // Functions.
    let mut p = Vec::new();
    let fs: Vec<&Element> = tree.values().filter(|e| e.kind == Kind::Function).collect();
    for f in &fs {
        if f.arguments.is_none() && f.result.is_none() {
            p.push(format!("{}: arguments and result not described", dotted(&f.path)));
        }
    }
    out.push(ck("functions", of(&p, true), summary(&p, format!("{} functions, each described", fs.len()))));
    out
}

// ---- the last test, for the face ----

/// The last test: the address, if it runs, the times, the checks and the elements.
///
/// Why: the face shows the last test until the next one.
#[derive(Default)]
struct Last {
    addr: String,
    running: bool,
    started: f64,
    took_ms: f64,
    checks: Vec<Check>,
    elements: usize,
}

/// Locks the last test. Why: the test thread writes it, and the API reads it.
fn last() -> MutexGuard<'static, Last> {
    static L: OnceLock<Mutex<Last>> = OnceLock::new();
    L.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// Tests `addr` in a thread (one test at a time). Why: a test takes up to 90 s; the API must answer at once.
pub fn start(addr: &str) -> Result<(), String> {
    let addr = address_of(addr);
    {
        let mut l = last();
        if l.running {
            return Err(format!("a test of {} is running", l.addr));
        }
        *l = Last { addr: addr.clone(), running: true, started: wbs_common::now_f64(), ..Default::default() };
    }
    crate::event(format!("test of {addr} started"));
    std::thread::Builder::new()
        .name("ember-test".into())
        .spawn(move || {
            let t = Instant::now();
            let (checks, tree) = run(&addr);
            let fails = checks.iter().filter(|c| c.grade == Grade::Fail).count();
            crate::event(format!("test of {addr}: {}", if fails == 0 { "PASS".to_string() } else { format!("{fails} FAIL") }));
            let mut l = last();
            l.running = false;
            l.took_ms = t.elapsed().as_secs_f64() * 1e3;
            l.checks = checks;
            l.elements = tree.len();
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Gives the last test for GET /api/ember, with a verdict (running, fail, warn, pass). Null before the first test.
///
/// Why: the face shows the test.
pub fn status() -> J {
    let l = last();
    if l.addr.is_empty() {
        return J::Null;
    }
    let verdict = if l.running {
        "running"
    } else if l.checks.iter().any(|c| c.grade == Grade::Fail) {
        "fail"
    } else if l.checks.iter().any(|c| c.grade == Grade::Warn) {
        "warn"
    } else {
        "pass"
    };
    json!({"addr": l.addr, "running": l.running, "started": l.started, "took_ms": l.took_ms.round(), "verdict": verdict,
           "elements": l.elements, "checks": l.checks.iter().map(Check::json).collect::<Vec<_>>()})
}
