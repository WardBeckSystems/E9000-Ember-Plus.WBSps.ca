// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The tester: it opens a connection of its own to a provider, walks its whole tree and checks what it says. It is
//! read only: it sets nothing.
//!
//! Why a separate file: the tester is one job, apart from the viewer (viewer.rs). lib.rs calls `start` and `status`.
//! The checks:
//!
//!   connect      the TCP (Transmission Control Protocol) connection, and the time it took
//!   keep-alive   a keep-alive request answered
//!   root         GetDirectory on the root answered, as Glow
//!   framing      the CRC (Cyclic Redundancy Check) of each S101 frame is good, no frame is broken, multi-packet messages are joined
//!   decode       each message decodes as Glow
//!   walk         the GetDirectory of each node (and matrix) that is online is answered; the slowest answer
//!   numbers      the paths are unique; each element has an identifier; the identifiers are unique among siblings
//!   parameters   a value and a default of its declared type; the value of an enum is one of its entries; minimum ≤ value
//!                and default ≤ maximum; a factor is not 0
//!   matrices     targets and sources as counted; each connection is between a target and sources that it lists; the
//!                base paths of the labels are in the tree
//!   functions    their arguments and results are described
//!   streams      a shared stream has a descriptor on each parameter; offset and size fit in the entries received

use crate::connection::{address_of, ConsumerConnection};
use crate::glow::{self, Element, Kind, Value};
use crate::provider::dotted;
use serde_json::{json, Value as JsonValue};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// The largest number of elements walked. Why: a very big tree must not fill the memory.
pub const WALK_MAXIMUM: usize = 50_000;
/// The longest time of a walk. Why: a slow provider must not keep the test for ever.
pub const WALK_TIME: Duration = Duration::from_secs(90);
/// A directory that has no answer in this time is late. Why: a node with no children can send nothing.
pub const ANSWER_TIME: Duration = Duration::from_secs(5);

/// The time that the streams are read, after Subscribe. Why: a provider sends meters many times a second.
const STREAM_TIME: Duration = Duration::from_secs(1);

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
    /// Gives the check as JSON (JavaScript Object Notation). Why: GET /api/ember sends the checks.
    fn json(&self) -> JsonValue {
        json!({"name": self.name, "grade": match self.grade { Grade::Pass => "pass", Grade::Warn => "warn", Grade::Fail => "fail" }, "detail": self.detail})
    }
}

/// Gives a check. Why: a short form for the many checks.
fn check(name: &'static str, grade: Grade, detail: impl Into<String>) -> Check {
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
        problem_count => format!("{problem_count}: {}{}", problems.iter().take(4).cloned().collect::<Vec<_>>().join("; "), if problem_count > 4 { " …" } else { "" }),
    }
}

/// Tests the provider at `typed_address`. Gives the checks and the tree walked.
///
/// Why: the user asked for an Ember+ tester. The wire tests also run it on the WBS (Ward-Beck Systems) Ember tree.
pub fn run(typed_address: &str) -> (Vec<Check>, BTreeMap<Vec<u32>, Element>) {
    let mut out = Vec::new();
    let connect_start = Instant::now();
    let mut consumer = match ConsumerConnection::open(typed_address, Duration::from_secs(3)) {
        Ok(opened) => opened,
        Err(error) => {
            out.push(check("connect", Grade::Fail, error));
            return (out, BTreeMap::new());
        }
    };
    out.push(check("connect", Grade::Pass, format!("{} in {:.1} ms", address_of(typed_address), connect_start.elapsed().as_secs_f64() * 1e3)));

    // The keep-alive.
    let _ = consumer.keepalive();
    let keepalive_start = Instant::now();
    while consumer.keepalive_round_trip.is_none() && keepalive_start.elapsed() < Duration::from_secs(2) {
        if consumer.pump(Duration::from_millis(50)).is_err() {
            break;
        }
    }
    out.push(match consumer.keepalive_round_trip {
        Some(round_trip) => check("keep-alive", Grade::Pass, format!("answered in {:.1} ms", round_trip.as_secs_f64() * 1e3)),
        None => check("keep-alive", Grade::Warn, "no answer to a keep-alive request in 2 s"),
    });

    // The walk.
    let start = Instant::now();
    let mut gone: Option<String> = None;
    if let Err(error) = consumer.get_directory(&[]) {
        gone = Some(error);
    }
    let mut late: Vec<String> = Vec::new();
    while gone.is_none() && start.elapsed() < WALK_TIME && consumer.tree.len() < WALK_MAXIMUM {
        for path in consumer.unwalked() {
            if let Err(error) = consumer.get_directory(&path) {
                gone = Some(error);
                break;
            }
        }
        if let Err(error) = consumer.pump(Duration::from_millis(50)) {
            gone = Some(error);
            break;
        }
        let waiting: Vec<Vec<u32>> = consumer.asked.keys().filter(|path| !consumer.answered.contains_key(*path)).cloned().collect();
        let stuck: Vec<Vec<u32>> = waiting.iter().filter(|path| consumer.asked[*path].elapsed() > ANSWER_TIME).cloned().collect();
        for path in &stuck {
            // A node with no children can send nothing: take it as answered, and note it. A node that went offline need
            // not answer.
            if !consumer.offline(path) {
                late.push(if path.is_empty() { "root".into() } else { dotted(path) });
            }
            consumer.answered.insert(path.clone(), ANSWER_TIME);
        }
        if waiting.len() == stuck.len() && consumer.unwalked().is_empty() {
            // A directory counts as answered when any element at or below it came, and a write of another consumer
            // can bring one before the real answer. So before the walk ends, a keep-alive goes out: a provider answers
            // in order, so each answer asked before it is in when its answer is. Then the walk looks again.
            consumer.keepalive_round_trip = None;
            if let Err(error) = consumer.keepalive() {
                gone = Some(error);
                break;
            }
            let keepalive_start = Instant::now();
            while gone.is_none() && consumer.keepalive_round_trip.is_none() && keepalive_start.elapsed() < ANSWER_TIME {
                if let Err(error) = consumer.pump(Duration::from_millis(50)) {
                    gone = Some(error);
                }
            }
            if consumer.unwalked().is_empty() {
                break;
            }
        }
    }
    let walk_milliseconds = start.elapsed().as_secs_f64() * 1e3;
    let too_long = start.elapsed() >= WALK_TIME;

    // The streams: subscribe, read what comes, unsubscribe. This changes nothing in the provider's values.
    let streamed: Vec<Vec<u32>> = consumer.streams.values().flatten().cloned().collect();
    if gone.is_none() && !streamed.is_empty() {
        let mut read_streams = || -> Result<(), String> {
            for path in &streamed {
                consumer.subscribe(path, true)?;
            }
            let subscribed_at = Instant::now();
            while subscribed_at.elapsed() < STREAM_TIME {
                consumer.pump(Duration::from_millis(50))?;
            }
            for path in &streamed {
                consumer.subscribe(path, false)?;
            }
            Ok(())
        };
        gone = read_streams().err();
    }
    let root_ok = consumer.answered.get(&Vec::new()).filter(|took| **took < ANSWER_TIME);
    out.push(match (root_ok, consumer.tree.keys().any(|path| path.len() == 1)) {
        (Some(took), true) => check("root", Grade::Pass, format!("{} top-level elements in {:.1} ms", consumer.tree.keys().filter(|path| path.len() == 1).count(), took.as_secs_f64() * 1e3)),
        (Some(_), false) => check("root", Grade::Fail, "the root answered with nothing in it"),
        (None, _) => check("root", Grade::Fail, gone.clone().unwrap_or_else(|| "GetDirectory on the root not answered".into())),
    });

    out.push(check(
        "framing",
        if consumer.decoder.checksum_errors + consumer.decoder.bad_frames + consumer.decoder.oversized_messages > 0 { Grade::Fail } else { Grade::Pass },
        format!("{} frames, {} CRC errors, {} broken, {} too long, {} multi-packet messages", consumer.decoder.frames, consumer.decoder.checksum_errors, consumer.decoder.bad_frames, consumer.decoder.oversized_messages, consumer.decoder.multi_packet),
    ));
    // A message that does not decode fails; a part that was skipped warns.
    let decode_problems: Vec<String> = consumer.decode_errors.iter().chain(&consumer.decode_warnings).cloned().collect();
    out.push(check("decode", of(&decode_problems, consumer.decode_errors.is_empty()), summary(&decode_problems, format!("{} messages, all Glow", consumer.messages))));

    let slowest = consumer.answered.iter().filter(|(path, _)| !late.contains(&dotted(path))).max_by_key(|(_, took)| **took);
    let nodes = consumer.tree.values().filter(|element| element.kind() == Kind::Node).count();
    let mut walk = format!("{} elements, {nodes} nodes, in {walk_milliseconds:.0} ms", consumer.tree.len());
    if let Some((path, took)) = slowest {
        walk += &format!("; slowest {} ms at {}", (took.as_secs_f64() * 1e3).round(), if path.is_empty() { "root".into() } else { dotted(path) });
    }
    let offline_count = consumer.tree.values().filter(|element| matches!(element.kind(), Kind::Node | Kind::Matrix) && !consumer.asked.contains_key(&element.path) && consumer.offline(&element.path)).count();
    if offline_count > 0 {
        walk += &format!("; {offline_count} offline node{} not walked", if offline_count == 1 { "" } else { "s" });
    }
    let grade = if gone.is_some() {
        Grade::Fail
    } else if consumer.tree.len() >= WALK_MAXIMUM || too_long {
        walk += " (stopped: too big)";
        Grade::Warn
    } else if !late.is_empty() {
        walk += &format!("; {} not answered: {}", late.len(), late.iter().take(4).cloned().collect::<Vec<_>>().join(", "));
        Grade::Warn
    } else {
        Grade::Pass
    };
    if let Some(reason) = &gone {
        walk += &format!("; connection lost: {reason}");
    }
    out.push(check("walk", grade, walk));
    out.extend(check_tree(&consumer.tree));
    out.push(check_streams(&consumer.tree, &consumer.stream_lengths));
    (out, consumer.tree)
}

/// True when `value` is of the parameter type `value_type`. Why: the value and the default are checked alike.
fn fits(value_type: i64, value: &Value) -> bool {
    matches!(
        (value_type, value),
        (glow::TYPE_INTEGER | glow::TYPE_ENUM, Value::Integer(_)) | (glow::TYPE_REAL, Value::Real(_) | Value::Integer(_)) | (glow::TYPE_STRING, Value::Text(_)) | (glow::TYPE_BOOLEAN, Value::Boolean(_)) | (glow::TYPE_OCTETS, Value::Octets(_)) | (glow::TYPE_TRIGGER, _) | (_, Value::Null)
    )
}

/// Gives a number value as a real (None for other types). Why: ranges compare integers and reals.
fn numeric(value: &Value) -> Option<f64> {
    match value {
        Value::Integer(integer) => Some(*integer as f64),
        Value::Real(real) => Some(*real),
        _ => None,
    }
}

/// Gives the checks of a walked tree: numbers, parameters, matrices and functions.
///
/// Why: `run` uses it, and the tests check that it finds a tree that is not correct.
pub fn check_tree(tree: &BTreeMap<Vec<u32>, Element>) -> Vec<Check> {
    let mut out = Vec::new();
    // Numbers and identifiers.
    let mut problems = Vec::new();
    let mut ids: BTreeMap<(Vec<u32>, String), Vec<u32>> = BTreeMap::new();
    // A template is a definition: it can be with no identifier of its own.
    for element in tree.values().filter(|element| element.kind() != Kind::Template) {
        match &element.identifier {
            None => problems.push(format!("{} has no identifier", dotted(&element.path))),
            Some(id) => {
                let parent = element.path[..element.path.len().saturating_sub(1)].to_vec();
                if let Some(other) = ids.insert((parent, id.clone()), element.path.clone()) {
                    problems.push(format!("{} and {} are both \"{id}\"", dotted(&other), dotted(&element.path)));
                }
            }
        }
    }
    out.push(check("numbers", of(&problems, true), summary(&problems, format!("{} paths, each identified once among its siblings", tree.len()))));

    // Parameters.
    let mut problems = Vec::new();
    let mut parameter_count = 0;
    for (element, parameter) in tree.values().filter_map(|element| Some((element, element.parameter()?))) {
        parameter_count += 1;
        let at = dotted(&element.path);
        if parameter.factor == Some(0) {
            problems.push(format!("{at}: a factor of 0"));
        }
        if let Some(default_value) = &parameter.default_value {
            let default_type = parameter.parameter_type.or_else(|| parameter.value.as_ref().map(Value::type_of)).unwrap_or_else(|| default_value.type_of());
            let low = parameter.minimum.as_ref().and_then(numeric);
            let high = parameter.maximum.as_ref().and_then(numeric);
            if !fits(default_type, default_value) {
                problems.push(format!("{at}: a default {default_value:?} for type {default_type}"));
            } else if numeric(default_value).is_some_and(|number| low.is_some_and(|low| number < low) || high.is_some_and(|high| number > high)) {
                problems.push(format!("{at}: a default out of range"));
            }
        }
        let Some(value) = &parameter.value else { continue };
        let value_type = parameter.parameter_type.unwrap_or_else(|| value.type_of());
        if !fits(value_type, value) {
            problems.push(format!("{at}: a {value:?} for type {value_type}"));
            continue;
        }
        if value_type == glow::TYPE_ENUM {
            let entries: BTreeSet<i64> = if !parameter.enum_map.is_empty() {
                parameter.enum_map.iter().map(|pair| pair.1).collect()
            } else {
                parameter.enumeration.as_ref().map(|enumeration| (0..enumeration.split('\n').count() as i64).collect()).unwrap_or_default()
            };
            if let Value::Integer(index) = value {
                if entries.is_empty() {
                    problems.push(format!("{at}: an enum without entries"));
                } else if !entries.contains(index) {
                    problems.push(format!("{at}: {index} is not one of its entries"));
                }
            }
        }
        if let (Some(number), Some(low)) = (numeric(value), parameter.minimum.as_ref().and_then(numeric)) {
            if number < low {
                problems.push(format!("{at}: {number} under its minimum {low}"));
            }
        }
        if let (Some(number), Some(high)) = (numeric(value), parameter.maximum.as_ref().and_then(numeric)) {
            if number > high {
                problems.push(format!("{at}: {number} over its maximum {high}"));
            }
        }
    }
    out.push(check("parameters", of(&problems, false), summary(&problems, format!("{parameter_count} parameters, each value its type and in range"))));

    // Matrices.
    let mut problems = Vec::new();
    let mut matrix_count = 0;
    for (element, matrix) in tree.values().filter_map(|element| Some((element, element.matrix()?))) {
        matrix_count += 1;
        let at = dotted(&element.path);
        let targets: BTreeSet<u32> = matrix.targets.clone().unwrap_or_default().into_iter().collect();
        let sources: BTreeSet<u32> = matrix.sources.clone().unwrap_or_default().into_iter().collect();
        if matrix.addressing_mode == Some(1) || matrix.targets.is_some() {
            if let Some(counted) = matrix.target_count.filter(|counted| matrix.targets.is_some() && *counted as usize != targets.len()) {
                problems.push(format!("{at}: targetCount {counted}, {} targets listed", targets.len()));
            }
            if let Some(counted) = matrix.source_count.filter(|counted| matrix.sources.is_some() && *counted as usize != sources.len()) {
                problems.push(format!("{at}: sourceCount {counted}, {} sources listed", sources.len()));
            }
        }
        let linear = matrix.addressing_mode.unwrap_or(0) == 0 && matrix.targets.is_none();
        for connection in &matrix.connections {
            let target_known = if linear { matrix.target_count.is_none_or(|counted| (connection.target as i64) < counted) } else { targets.contains(&connection.target) };
            if !target_known {
                problems.push(format!("{at}: a connection to target {} it does not have", connection.target));
            }
            for source in &connection.sources {
                let source_known = if linear { matrix.source_count.is_none_or(|counted| (*source as i64) < counted) } else { sources.contains(source) };
                if !source_known {
                    problems.push(format!("{at}: target {} from source {source} it does not have", connection.target));
                }
            }
            if matrix.matrix_type == Some(glow::ONE_TO_MANY) && connection.sources.len() > 1 {
                problems.push(format!("{at}: oneToN, but target {} has {} sources", connection.target, connection.sources.len()));
            }
        }
        for (base, _) in &matrix.labels {
            if !tree.contains_key(base) {
                problems.push(format!("{at}: labels at {} not in the tree", dotted(base)));
            }
        }
    }
    out.push(check("matrices", of(&problems, false), summary(&problems, format!("{matrix_count} matrices, every connection between a target and sources they have"))));

    // Functions.
    let mut problems = Vec::new();
    let functions: Vec<&Element> = tree.values().filter(|element| element.kind() == Kind::Function).collect();
    for function in &functions {
        if function.function().is_some_and(|contents| contents.arguments.is_none() && contents.result.is_none()) {
            problems.push(format!("{}: arguments and result not described", dotted(&function.path)));
        }
    }
    out.push(check("functions", of(&problems, true), summary(&problems, format!("{} functions, each described", functions.len()))));
    out
}

/// Gives the check of the stream parameters. `lengths`: the shortest octet entry received of each stream identifier.
///
/// Why: a consumer cannot read a shared stream without good descriptors.
fn check_streams(tree: &BTreeMap<Vec<u32>, Element>, lengths: &BTreeMap<i64, usize>) -> Check {
    let mut streams: BTreeMap<i64, Vec<&Element>> = BTreeMap::new();
    for element in tree.values() {
        if let Some(identifier) = element.parameter().and_then(|parameter| parameter.stream_identifier) {
            streams.entry(identifier).or_default().push(element);
        }
    }
    let mut problems = Vec::new();
    for (identifier, parameters) in &streams {
        for element in parameters {
            let at = dotted(&element.path);
            let Some((format, offset)) = element.parameter().and_then(|parameter| parameter.stream_descriptor) else {
                if parameters.len() > 1 {
                    problems.push(format!("{at}: shares stream {identifier} with no stream descriptor"));
                }
                continue;
            };
            match glow::stream_size(format) {
                None => problems.push(format!("{at}: stream format {format} is not known")),
                Some(_) if offset < 0 => problems.push(format!("{at}: stream offset {offset}")),
                Some(size) => {
                    if let Some(length) = lengths.get(identifier).filter(|length| (offset as u64).saturating_add(size as u64) > **length as u64) {
                        problems.push(format!("{at}: {size} bytes at offset {offset} of a {length} byte stream entry"));
                    }
                }
            }
        }
    }
    let parameter_count: usize = streams.values().map(Vec::len).sum();
    check("streams", of(&problems, false), summary(&problems, format!("{parameter_count} stream parameters in {} streams", streams.len())))
}

// ---- the last test, for the face ----

/// The last test: the address, if it runs, the times, the checks and the elements.
///
/// Why: the face shows the last test until the next one.
#[derive(Default)]
struct Last {
    address: String,
    running: bool,
    started: f64,
    took_milliseconds: f64,
    checks: Vec<Check>,
    elements: usize,
}

/// Locks the last test. Why: the test thread writes it, and the API (Application Programming Interface) reads it.
fn last() -> MutexGuard<'static, Last> {
    static LAST: OnceLock<Mutex<Last>> = OnceLock::new();
    LAST.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Tests `typed_address` in a thread (one test at a time). Why: a test takes up to 90 seconds; the API must answer at once.
pub fn start(typed_address: &str) -> Result<(), String> {
    let address = address_of(typed_address);
    {
        let mut last_test = last();
        if last_test.running {
            return Err(format!("a test of {} is running", last_test.address));
        }
        *last_test = Last { address: address.clone(), running: true, started: wbs_common::now_seconds(), ..Default::default() };
    }
    crate::event(format!("test of {address} started"));
    std::thread::Builder::new()
        .name("ember-test".into())
        .spawn(move || {
            let started_at = Instant::now();
            let (checks, tree) = run(&address);
            let fails = checks.iter().filter(|check| check.grade == Grade::Fail).count();
            crate::event(format!("test of {address}: {}", if fails == 0 { "PASS".to_string() } else { format!("{fails} FAIL") }));
            let mut last_test = last();
            last_test.running = false;
            last_test.took_milliseconds = started_at.elapsed().as_secs_f64() * 1e3;
            last_test.checks = checks;
            last_test.elements = tree.len();
        })
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Gives the last test for GET /api/ember, with a verdict (running, fail, warn, pass). Null before the first test.
///
/// Why: the face shows the test.
pub fn status() -> JsonValue {
    let last_test = last();
    if last_test.address.is_empty() {
        return JsonValue::Null;
    }
    let verdict = if last_test.running {
        "running"
    } else if last_test.checks.iter().any(|check| check.grade == Grade::Fail) {
        "fail"
    } else if last_test.checks.iter().any(|check| check.grade == Grade::Warn) {
        "warn"
    } else {
        "pass"
    };
    json!({"addr": last_test.address, "running": last_test.running, "started": last_test.started, "took_ms": last_test.took_milliseconds.round(), "verdict": verdict,
           "elements": last_test.elements, "checks": last_test.checks.iter().map(Check::json).collect::<Vec<_>>()})
}
