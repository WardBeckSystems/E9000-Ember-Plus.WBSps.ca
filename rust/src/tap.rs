// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The Tap as the source of the WBS (Ward-Beck Systems) Ember tree: its plugins (each with its endpoint catalogue and its parameters, as
//! IS-12 builds its devices), and its routes through the plugin API (Application Programming Interface).
//!
//! Why a separate file: the connection to the live Tap is one job, apart from the tree (tree.rs). The tests use a fake
//! source in its place. lib.rs gives `TapSource` to the provider. The devices' ids and hrefs come from the library
//! wbs-nmos-model, the same as IS-12 gives them (not from the IS-12 plugin: Ward-Beck-Audio-Tap #19).

use crate::tree::{Module, Source};
use serde_json::{json, Value as JsonValue};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use wbs_plugin::Reply;

/// The live Tap as a tree source. Why: the provider serves the tree of this Tap.
pub struct TapSource;

/// Gives a plugin reply as JSON (JavaScript Object Notation) (an HTTP (HyperText Transfer Protocol) error as Err). Why: the tree reads each answer as JSON.
fn reply_json(reply: Result<Reply, String>) -> Result<JsonValue, String> {
    match reply? {
        Reply::Json(status, body) => {
            let answer: JsonValue = serde_json::from_slice(&body).map_err(|error| error.to_string())?;
            if status >= 400 {
                Err(answer["error"].as_str().map(String::from).unwrap_or_else(|| format!("HTTP {status}")))
            } else {
                Ok(answer)
            }
        }
        Reply::Empty(status) => Ok(json!({"status": status})),
        Reply::Html(_) => Ok(json!("text/html")),
        Reply::Raw(status, _, body) => Ok(json!({"status": status, "bytes": body.len()})),
    }
}

/// Gives each plugin as a module of the tree, with its endpoints and parameters (the ids of its IS-12 device).
///
/// Why: the tree must have the same oids as the IS-12 control of each module.
fn modules() -> Vec<Module> {
    let host = wbs_sdp::host_name();
    let registered_parameters = wbs_plugin::params::all();
    wbs_plugin::plugins()
        .into_iter()
        .filter(|plugin| wbs_plugin::device_served(plugin.name())) // just the modules: never a protocol, never what other devices said
        .map(|plugin| {
            let name = plugin.name();
            Module {
                name: name.to_string(),
                uuid: wbs_nmos_model::device_id(&host, name),
                serial: format!("{host}-{name}"),
                version: env!("CARGO_PKG_VERSION").into(),
                href: wbs_nmos_model::href(name),
                endpoints: if wbs_plugin::endpoints_served(name) { plugin.endpoints().into_iter().map(|endpoint| (endpoint.path, endpoint.get, endpoint.post)).collect() } else { Vec::new() },
                parameters: registered_parameters.iter().filter(|entry| entry.param.module == name).map(|entry| entry.param.clone()).collect(),
            }
        })
        .collect()
}

/// The time that an answer is kept. Why: a walk asks for the same value many times.
const FRESH: Duration = Duration::from_millis(900);
/// The longest wait for an answer. A slower answer is read on in a thread, kept, and sent when the directory is read
/// again (provider.rs: the watched directories, in a ring).
///
/// Why: a slow module must not hold a consumer's walk.
const WAIT: Duration = Duration::from_millis(5);

/// A GET answer (None: no such route). Why: the cache keeps it as the route gave it.
type Answer = Option<Result<JsonValue, String>>;

/// One kept answer: when it came, the answer, and if a read is in progress.
#[derive(Default)]
struct Got {
    at: Option<Instant>,
    answer: Answer,
    reading: bool,
}

/// Gives the kept answers by path. Why: `quick_get` shares them between the consumers.
fn answers() -> std::sync::MutexGuard<'static, HashMap<String, Got>> {
    static ANSWERS: OnceLock<Mutex<HashMap<String, Got>>> = OnceLock::new();
    ANSWERS.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Gives GET `path` on the Tap: a fresh kept answer, at most one read at a time for each path, at most WAIT of waiting.
///
/// Why: the value of an API block must not hold a consumer.
fn quick_get(path: &str) -> Answer {
    {
        let mut kept = answers();
        let got = kept.entry(path.to_string()).or_default();
        if got.at.is_some_and(|at| at.elapsed() < FRESH) || got.reading {
            return got.answer.clone().or_else(|| Some(Err("reading (a slow answer)".into())));
        }
        got.reading = true;
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    let owned_path = path.to_string();
    let spawned = std::thread::Builder::new()
        .name("ember-get".into())
        .spawn(move || {
            let answer = wbs_plugin::route_get(&owned_path, "").map(reply_json);
            let mut kept = answers();
            let got = kept.entry(owned_path).or_default();
            got.at = Some(Instant::now());
            got.answer = answer.clone();
            got.reading = false;
            drop(kept);
            let _ = sender.send(answer);
        })
        .is_ok();
    if !spawned {
        answers().entry(path.to_string()).or_default().reading = false;
        return wbs_plugin::route_get(path, "").map(reply_json);
    }
    match receiver.recv_timeout(WAIT) {
        Ok(answer) => answer,
        Err(_) => answers().get(path).and_then(|got| got.answer.clone()).or_else(|| Some(Err(format!("no answer in {} ms yet", WAIT.as_millis())))),
    }
}

/// The live Tap: the plugins, their routes and their parameters. Why: the tree reads and writes through it.
impl Source for TapSource {
    fn modules(&self) -> Arc<Vec<Module>> {
        // The plugins, their endpoints and their parameters do not change often: read them again at most each 10 seconds.
        static CACHE: OnceLock<Mutex<Option<(Instant, Arc<Vec<Module>>)>>> = OnceLock::new();
        let mut cache = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((_, cached)) = cache.as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(10)) {
            return cached.clone();
        }
        let fresh = Arc::new(crate::tree::sorted_clean(modules()));
        *cache = Some((Instant::now(), fresh.clone()));
        fresh
    }
    fn get(&self, path: &str, query: &str) -> Option<Result<JsonValue, String>> {
        wbs_plugin::route_get(path, query).map(reply_json)
    }
    fn post(&self, path: &str, body: &JsonValue) -> Option<Result<JsonValue, String>> {
        wbs_plugin::route_post(path, &body.to_string()).map(reply_json)
    }
    fn value_of(&self, path: &str) -> Option<Result<JsonValue, String>> {
        quick_get(path)
    }
    fn parameter_value(&self, path: &str) -> JsonValue {
        wbs_plugin::params::value(path)
    }
    fn parameter_set(&self, path: &str, value: &JsonValue) -> Result<JsonValue, String> {
        wbs_plugin::params::set(path, value)
    }
    fn control(&self) -> bool {
        crate::state().control
    }
    fn host(&self) -> String {
        wbs_sdp::host_name()
    }
    fn port(&self) -> u16 {
        crate::port()
    }
    fn source_number(&self, flow: &str) -> u32 {
        static NUMBERS: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();
        let mut numbers = NUMBERS.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let next = numbers.len() as u32 + 1;
        *numbers.entry(flow.to_string()).or_insert(next)
    }
}
