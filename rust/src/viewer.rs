// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The receiver: an Ember+ viewer. One provider is open at a time. It stays open while the face asks for it (it
//! closes 20 seconds after the last ask). The viewer walks only what is opened on the face (GetDirectory on each node
//! expanded). It keeps what the provider sends after that, and it sets, connects and invokes for the face.
//!
//! Why a separate file: the viewer is one job, apart from the tester (tester.rs) and the provider. lib.rs calls
//! `want`, `ask`, `status`, `facts` and `parse_path`.

use crate::connection::{address_of, ConsumerConnection};
use crate::glow::{self, Element, Kind, Value};
use crate::provider::dotted;
use serde_json::{json, Value as JsonValue};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// The time that a provider stays open after the last ask. Why: the face polls; a closed face must close it.
const KEEP_OPEN: Duration = Duration::from_secs(20);
/// The period of the keep-alive requests. Why: the provider must not close a quiet viewer.
const KEEPALIVE: Duration = Duration::from_secs(5);
/// The time that a provider has to show a sign of life after a keep-alive request. Why: the Ember+ specification recommends about 5 seconds.
const KEEPALIVE_LIMIT: Duration = Duration::from_secs(5);
/// The largest number of elements in one status. Why: a big tree must not make a too big reply.
const SHOW_MAXIMUM: usize = 3000;

/// A write that the face asks for: a set, a connection change or an invocation.
///
/// Why: the viewer thread owns the connection, so the API (Application Programming Interface) sends the writes to it on a channel.
pub enum Ask {
    Set(Vec<u32>, JsonValue),
    Connect(Vec<u32>, u32, Vec<u32>, i64),
    Invoke(Vec<u32>, Vec<JsonValue>),
}

/// The open provider: its address, state, expanded paths, tree, results and counts.
///
/// Why: the viewer thread writes it, and the API reads it.
#[derive(Default)]
struct Open {
    address: String,
    state: String,
    error: Option<String>,
    expand: BTreeSet<Vec<u32>>,
    asked_at: Option<Instant>,
    tree: BTreeMap<Vec<u32>, Element>,
    results: Vec<JsonValue>,
    stats: JsonValue,
    sender: Option<Sender<Ask>>,
}

/// Locks the state of the open provider. Why: the API and the viewer thread share it.
fn open() -> MutexGuard<'static, Open> {
    static OPEN: OnceLock<Mutex<Open>> = OnceLock::new();
    OPEN.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Keeps a result of a write for the face (the last 20). Why: invocation results and refusals are listed together.
fn push_result(results: &mut Vec<JsonValue>, result: JsonValue) {
    results.push(result);
    let result_count = results.len();
    if result_count > 20 {
        results.drain(..result_count - 20);
    }
}

/// Tells the face that a write to `path` was not sent, and why. Why: a typing error refuses that one write only.
fn refuse(address: &str, path: &[u32], reason: String) {
    crate::event(format!("viewer {address}: {} not sent: {reason}", dotted(path)));
    let mut opened = open();
    if opened.address == address {
        push_result(&mut opened.results, json!({"id": null, "path": dotted(path), "success": false, "result": [reason], "t": wbs_common::now_seconds()}));
    }
}

/// Gives the value to set on a parameter, or why it is not one. Why: a value of the wrong type is not sent.
fn value_for(element: Option<&Element>, requested: JsonValue) -> Result<Value, String> {
    let enum_names: &[(String, i64)] = element.and_then(Element::parameter).map_or(&[], |parameter| &parameter.enum_map);
    // The face can give an enum by its name.
    let resolved = match &requested {
        JsonValue::String(name) => enum_names.iter().find(|(entry_name, _)| entry_name == name).map(|(_, number)| json!(number)).unwrap_or(requested),
        _ => requested,
    };
    // A provider can leave out the type: then an enumeration, or the type of the value, tells it.
    let parameter_type = element.and_then(Element::parameter).and_then(|parameter| {
        parameter.parameter_type.or_else(|| {
            if !parameter.enum_map.is_empty() || parameter.enumeration.is_some() {
                return Some(glow::TYPE_ENUM);
            }
            parameter.value.as_ref().map(Value::type_of).filter(|value_type| *value_type != 0)
        })
    });
    Value::from_json(&resolved, parameter_type).ok_or_else(|| format!("not a value of type {}", parameter_type.map_or("that can be sent", glow::type_name)))
}

/// Gives the values to invoke a function with, or why they are not its arguments. Why: the arguments are all sent in
/// their places, or none is.
fn arguments_for(element: Option<&Element>, arguments: &[JsonValue]) -> Result<Vec<Value>, String> {
    // A function that declares no arguments takes none. A path not walked has no declaration to check.
    let declared = element.and_then(Element::function).map(|function| function.arguments.clone().unwrap_or_default());
    if let Some(declared) = declared.as_ref().filter(|declared| declared.len() != arguments.len()) {
        return Err(format!("the function takes {} arguments, {} given", declared.len(), arguments.len()));
    }
    arguments
        .iter()
        .enumerate()
        .map(|(index, argument)| {
            let argument_type = declared.as_ref().map(|declared| declared[index].0);
            Value::from_json(argument, argument_type).ok_or_else(|| format!("argument {} is not a value of type {}", index + 1, argument_type.map_or("that can be sent", glow::type_name)))
        })
        .collect()
}

/// Reads a path "1.2.3" or "1/2/3" (empty: the root; None: not numbers). Why: the face sends paths as text.
pub fn parse_path(text: &str) -> Option<Vec<u32>> {
    let trimmed = text.trim().trim_matches('.');
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    trimmed.split(['.', '/']).map(|part| part.trim().parse().ok()).collect()
}

/// Opens `typed_address` (a new viewer thread when it is another provider) and walks the `expand` paths.
///
/// Why: the face asks for this each poll. The ask keeps the provider open.
pub fn want(typed_address: &str, expand: &[Vec<u32>]) {
    let address = address_of(typed_address);
    let mut opened = open();
    if opened.address != address {
        opened.address = address.clone();
        opened.state = "connecting".into();
        opened.error = None;
        opened.tree.clear();
        opened.results.clear();
        opened.expand.clear();
        opened.sender = None;
        let (sender, receiver) = channel();
        opened.sender = Some(sender);
        std::thread::Builder::new().name("ember-viewer".into()).spawn(move || run(address, receiver)).ok();
    }
    opened.asked_at = Some(Instant::now());
    opened.expand = expand.iter().cloned().collect();
}

/// Keeps `typed_address` open (with the paths that it has open) for a write.
///
/// Why: a write must not close the open nodes until the face's next poll.
pub fn keep(typed_address: &str) {
    let expand: Vec<Vec<u32>> = {
        let opened = open();
        if opened.address == address_of(typed_address) { opened.expand.iter().cloned().collect() } else { Vec::new() }
    };
    want(typed_address, &expand);
}

/// Sends a write to the viewer thread. Why: the face's set, connect and invoke. Errors: no provider open.
pub fn ask(request: Ask) -> Result<(), String> {
    let opened = open();
    opened.sender.as_ref().ok_or("no provider open")?.send(request).map_err(|_| "the provider is closed".to_string())
}

/// Runs the viewer of `address`: it walks the expanded paths, does the writes, sends keep-alives and copies the tree.
///
/// Why: the connection lives in this thread until the face stops asking or the provider closes.
fn run(address: String, receiver: Receiver<Ask>) {
    let still = |opened: &Open| opened.address == address && opened.asked_at.is_some_and(|at| at.elapsed() < KEEP_OPEN);
    let mut consumer = match ConsumerConnection::open(&address, Duration::from_secs(3)) {
        Ok(connected) => connected,
        Err(error) => {
            let mut opened = open();
            if opened.address == address {
                opened.state = "error".into();
                opened.error = Some(error);
                opened.address.clear();
            }
            return;
        }
    };
    crate::event(format!("viewer opened {address}"));
    let mut asked: BTreeSet<Vec<u32>> = BTreeSet::new();
    let mut last_keepalive = Instant::now();
    let mut pending: BTreeMap<i32, Vec<u32>> = BTreeMap::new();
    let mut subscribed: BTreeSet<Vec<u32>> = BTreeSet::new();
    // the number of messages at the last copy of the tree
    let mut copied = u64::MAX;
    let outcome: Result<(), String> = (|| {
        consumer.get_directory(&[])?;
        asked.insert(Vec::new());
        loop {
            let expand = {
                let opened = open();
                if !still(&opened) {
                    break;
                }
                opened.expand.clone()
            };
            for path in expand.difference(&asked.clone()) {
                consumer.get_directory(path)?;
                asked.insert(path.clone());
            }
            while let Ok(request) = receiver.try_recv() {
                match request {
                    Ask::Set(path, requested) => match value_for(consumer.tree.get(&path), requested) {
                        Ok(value) => {
                            consumer.set(&path, value)?;
                            // An old refusal of this parameter no longer holds.
                            let shown_path = dotted(&path);
                            open().results.retain(|result| !(result["id"].is_null() && result["path"] == shown_path.as_str()));
                        }
                        Err(reason) => refuse(&address, &path, reason),
                    },
                    Ask::Connect(path, target, sources, operation) => consumer.connect(&path, target, &sources, operation)?,
                    Ask::Invoke(path, arguments) => match arguments_for(consumer.tree.get(&path), &arguments) {
                        Ok(values) => {
                            let id = consumer.invoke(&path, &values)?;
                            pending.insert(id, path);
                        }
                        Err(reason) => refuse(&address, &path, reason),
                    },
                }
            }
            if last_keepalive.elapsed() > KEEPALIVE {
                last_keepalive = Instant::now();
                consumer.keepalive()?;
            }
            // Subscribe to the streams of the open nodes (the root is always open), and drop those of the closed nodes.
            let streamed: BTreeSet<Vec<u32>> = consumer.tree.values()
                .filter(|element| element.parameter().is_some_and(|parameter| parameter.stream_identifier.is_some()) && (element.path.len() == 1 || expand.contains(&element.path[..element.path.len() - 1])))
                .map(|element| element.path.clone())
                .collect();
            for path in streamed.difference(&subscribed) {
                consumer.subscribe(path, true)?;
            }
            for path in subscribed.difference(&streamed) {
                consumer.subscribe(path, false)?;
            }
            subscribed = streamed;
            consumer.pump(Duration::from_millis(100))?;
            // After the read: what waits in the socket counts as a sign of life.
            if consumer.keepalive_overdue(KEEPALIVE_LIMIT) {
                return Err("the provider stopped answering keep-alives".into());
            }
            // Copy what came, for the face.
            let mut opened = open();
            if opened.address != address {
                break;
            }
            opened.state = "live".into();
            // Why only then: a copy of a large tree ten times each second is much work for nothing.
            if consumer.messages != copied {
                opened.tree = consumer.tree.clone();
                copied = consumer.messages;
            }
            for (id, (ok, result_values)) in std::mem::take(&mut consumer.results) {
                let path = pending.remove(&id).unwrap_or_default();
                push_result(&mut opened.results, json!({"id": id, "path": dotted(&path), "success": ok, "result": result_values.iter().map(Value::json).collect::<Vec<_>>(), "t": wbs_common::now_seconds()}));
            }
            opened.stats = json!({
                "messages": consumer.messages, "bytes": consumer.bytes_in, "frames": consumer.decoder.frames, "crc_errors": consumer.decoder.checksum_errors,
                "bad_frames": consumer.decoder.bad_frames, "oversized_messages": consumer.decoder.oversized_messages, "decode_errors": consumer.decode_errors.iter().chain(&consumer.decode_warnings).collect::<Vec<_>>(), "elements": consumer.tree.len(),
                "keepalive_ms": consumer.keepalive_round_trip.map(|round_trip| (round_trip.as_secs_f64() * 1e4).round() / 10.0),
            });
        }
        // The viewer closes: the provider must not go on sending streams.
        for path in &subscribed {
            consumer.subscribe(path, false)?;
        }
        Ok(())
    })();
    let mut opened = open();
    if opened.address == address {
        match outcome {
            Ok(()) => {
                opened.address.clear();
                opened.state = "closed".into();
            }
            Err(error) => {
                opened.state = "error".into();
                opened.error = Some(error.clone());
                opened.address.clear();
                crate::event(format!("viewer {address}: {error}"));
            }
        }
        opened.sender = None;
    }
}

/// Gives the open provider for GET /api/ember: the elements under the root and under each expanded node.
///
/// Why: the face draws the tree that it has opened. Null when `typed_address` is not the open provider.
pub fn status(typed_address: Option<&str>) -> JsonValue {
    let opened = open();
    let address = typed_address.map(address_of);
    if address.is_none() || address.as_deref() != Some(opened.address.as_str()) && opened.state != "error" {
        return JsonValue::Null;
    }
    let shown = |path: &Vec<u32>| path.len() == 1 || opened.expand.contains(&path[..path.len() - 1]);
    let shown_elements: Vec<JsonValue> = opened.tree.values().filter(|element| shown(&element.path)).take(SHOW_MAXIMUM).map(|element| {
        let mut element_json = element.json();
        if element.kind() == Kind::Node {
            element_json["open"] = json!(opened.expand.contains(&element.path));
        }
        element_json
    }).collect();
    json!({"addr": address, "state": opened.state, "error": opened.error, "elements": shown_elements, "known": opened.tree.len(), "results": opened.results, "stats": opened.stats})
}

/// Gives (a provider is live, the number of elements known). Why: the devices list shows the viewer.
pub fn facts() -> (bool, usize) {
    let opened = open();
    (opened.state == "live" && !opened.address.is_empty(), opened.tree.len())
}
