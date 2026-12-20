// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The Tap as the source of the WBS Ember tree: its plugins (each with its endpoint catalogue and its parameters, as
//! IS-12 builds its devices), and its routes through the plugin API.
//!
//! Why a separate file: the connection to the live Tap is one job, apart from the tree (tree.rs). The tests use a fake
//! source in its place. lib.rs gives `TapSource` to the provider. The devices' ids and hrefs come from the library
//! wbs-nmos-model, the same as IS-12 gives them (not from the IS-12 plugin: Ward-Beck-Audio-Tap #19).

use crate::tree::{Module, Source};
use serde_json::{json, Value as J};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use wbs_plugin::Reply;

/// The live Tap as a tree source. Why: the provider serves the tree of this Tap.
pub struct TapSource;

/// Gives a plugin reply as JSON (an HTTP error as Err). Why: the tree reads each answer as JSON.
fn reply_json(r: Result<Reply, String>) -> Result<J, String> {
    match r? {
        Reply::Json(s, b) => {
            let v: J = serde_json::from_slice(&b).map_err(|e| e.to_string())?;
            if s >= 400 {
                Err(v["error"].as_str().map(String::from).unwrap_or_else(|| format!("HTTP {s}")))
            } else {
                Ok(v)
            }
        }
        Reply::Empty(s) => Ok(json!({"status": s})),
        Reply::Html(_) => Ok(json!("text/html")),
        Reply::Raw(s, _, b) => Ok(json!({"status": s, "bytes": b.len()})),
    }
}

/// Gives each plugin as a module of the tree, with its endpoints and parameters (the ids of its IS-12 device).
///
/// Why: the tree must have the same oids as the IS-12 control of each module.
fn modules() -> Vec<Module> {
    let host = wbs_sdp::host_name();
    let params = wbs_plugin::params::all();
    wbs_plugin::plugins()
        .into_iter()
        .filter(|p| wbs_plugin::device_served(p.name())) // just the modules: never a protocol, never what other devices said
        .map(|p| {
            let name = p.name();
            Module {
                name: name.to_string(),
                uuid: wbs_nmos_model::device_id(&host, name),
                serial: format!("{host}-{name}"),
                version: env!("CARGO_PKG_VERSION").into(),
                href: wbs_nmos_model::href(name),
                endpoints: if wbs_plugin::endpoints_served(name) { p.endpoints().into_iter().map(|e| (e.path, e.get, e.post)).collect() } else { Vec::new() },
                parameters: params.iter().filter(|e| e.param.module == name).map(|e| e.param.clone()).collect(),
            }
        })
        .collect()
}

/// The time that an answer is kept. Why: a walk asks for the same value many times.
const FRESH: Duration = Duration::from_millis(900);
/// The max. wait for an answer. A slower answer is read on in a thread, kept, and sent when the directory is read
/// again (provider.rs: the watched directories, in a ring).
///
/// Why: a slow module must not hold a consumer's walk.
const WAIT: Duration = Duration::from_millis(5);

/// A GET answer (None: no such route). Why: the cache keeps it as the route gave it.
type Answer = Option<Result<J, String>>;

/// One kept answer: when it came, the answer, and if a read is in progress.
#[derive(Default)]
struct Got {
    at: Option<Instant>,
    answer: Answer,
    reading: bool,
}

/// Gives the kept answers by path. Why: `quick_get` shares them between the consumers.
fn answers() -> std::sync::MutexGuard<'static, HashMap<String, Got>> {
    static A: OnceLock<Mutex<HashMap<String, Got>>> = OnceLock::new();
    A.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// Gives GET `path` on the Tap: a fresh kept answer, max. one read at a time for each path, max. WAIT of waiting.
///
/// Why: the value of an API block must not hold a consumer.
fn quick_get(path: &str) -> Answer {
    {
        let mut a = answers();
        let g = a.entry(path.to_string()).or_default();
        if g.at.is_some_and(|t| t.elapsed() < FRESH) || g.reading {
            return g.answer.clone().or_else(|| Some(Err("reading (a slow answer)".into())));
        }
        g.reading = true;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let p = path.to_string();
    let spawned = std::thread::Builder::new()
        .name("ember-get".into())
        .spawn(move || {
            let r = wbs_plugin::route_get(&p, "").map(reply_json);
            let mut a = answers();
            let g = a.entry(p).or_default();
            g.at = Some(Instant::now());
            g.answer = r.clone();
            g.reading = false;
            drop(a);
            let _ = tx.send(r);
        })
        .is_ok();
    if !spawned {
        answers().entry(path.to_string()).or_default().reading = false;
        return wbs_plugin::route_get(path, "").map(reply_json);
    }
    match rx.recv_timeout(WAIT) {
        Ok(r) => r,
        Err(_) => answers().get(path).and_then(|g| g.answer.clone()).or_else(|| Some(Err(format!("no answer in {} ms yet", WAIT.as_millis())))),
    }
}

/// The live Tap: the plugins, their routes and their parameters. Why: the tree reads and writes through it.
impl Source for TapSource {
    fn modules(&self) -> Arc<Vec<Module>> {
        // The plugins, their endpoints and their parameters do not change often: read them again max. each 10 s.
        static C: OnceLock<Mutex<Option<(Instant, Arc<Vec<Module>>)>>> = OnceLock::new();
        let mut c = C.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, m)) = c.as_ref().filter(|(t, _)| t.elapsed() < Duration::from_secs(10)) {
            return m.clone();
        }
        let m = Arc::new(crate::tree::sorted_clean(modules()));
        *c = Some((Instant::now(), m.clone()));
        m
    }
    fn get(&self, path: &str, query: &str) -> Option<Result<J, String>> {
        wbs_plugin::route_get(path, query).map(reply_json)
    }
    fn post(&self, path: &str, body: &J) -> Option<Result<J, String>> {
        wbs_plugin::route_post(path, &body.to_string()).map(reply_json)
    }
    fn value_of(&self, path: &str) -> Option<Result<J, String>> {
        quick_get(path)
    }
    fn parameter_value(&self, path: &str) -> J {
        wbs_plugin::params::value(path)
    }
    fn parameter_set(&self, path: &str, value: &J) -> Result<J, String> {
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
        static N: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();
        let mut m = N.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        let next = m.len() as u32 + 1;
        *m.entry(flow.to_string()).or_insert(next)
    }
}
