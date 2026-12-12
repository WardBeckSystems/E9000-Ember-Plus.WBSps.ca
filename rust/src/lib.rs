// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Ember+, the Tap's (user, 2026-12-12: "an ember+ viewer and tester … I would like to transmit an ember tree that is
//! all the NMOS-IS12 and connections as well"; "just call it WBS Ember tree").
//!
//! Transmitter (provider.rs, tree.rs): the WBS Ember tree, an Ember+ provider on TCP :9000 (WBS_EMBER_PORT): every
//! Tap module as its NMOS IS-12 device with its objects by oid, the router as a matrix, the NMOS IS-05 receivers'
//! connections. Writes only while CONTROL is on (off by default). Announced as `_ember._tcp` (Bonjour) while the
//! install profile announces; else served on this machine only (127.0.0.1).
//!
//! Receiver (viewer.rs): an Ember+ viewer of any provider (heard on Bonjour, this Tap's, added by hand as host:port):
//! walks what is opened, sets parameters, changes matrix connections, invokes functions.
//!
//! Tester (tester.rs): walks a provider's whole tree on a connection of its own and checks it (framing, decoding,
//! keep-alives, every directory answered, values against their types and ranges, matrix connections, functions).
//!
//! GET  /api/ember[?open=<host:port>&expand=<path>,<path>…]
//!                 {transmit, receive: {providers, manual, open}, test, events}
//! POST /api/ember {"control": bool} | {"advertise": bool} | {"add": "host:port"} | {"remove": "host:port"}
//!                 | {"test": "host:port"}
//!                 | {"set": {addr, path: "1.2.3", value}} | {"connect": {addr, path, target, sources: [..], operation}}
//!                 | {"invoke": {addr, path, arguments: [..]}}
//! Saved in ember.json beside the log.

pub mod ber;
pub mod conn;
pub mod glow;
pub mod plugin;
pub mod provider;
pub mod s101;
pub mod tap;
pub mod tester;
pub mod tree;
pub mod viewer;
pub use plugin::plug;

#[cfg(test)]
mod wire_tests;

use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use wbs_common::now_f64;

const EVENTS: usize = 100;
pub const SERVICE: &str = "_ember._tcp.local.";

pub fn port() -> u16 {
    std::env::var("WBS_EMBER_PORT").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(9000)
}

/// Announce nothing, and serve this machine only: the install profile announces nothing, or a dry run
/// (WBS_EMBER_LIVE=1 announces anyway).
pub fn quiet() -> bool {
    !wbs_common::profile::announce_with(Some("WBS_EMBER_LIVE"))
}

pub(crate) struct State {
    pub control: bool,
    pub advertise: bool,
    pub manual: Vec<String>,
    pub events: VecDeque<(f64, String)>,
}

fn save_path() -> std::path::PathBuf {
    std::env::var("WBS_EMBER_FILE").map(Into::into).unwrap_or_else(|_| wbs_log::log_path().with_file_name("ember.json"))
}

pub(crate) fn state() -> MutexGuard<'static, State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(|| {
        let v: Value = std::fs::read_to_string(save_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        Mutex::new(State {
            control: v["control"].as_bool().unwrap_or(false),
            advertise: v["advertise"].as_bool().unwrap_or(true),
            manual: v["manual"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
            events: VecDeque::new(),
        })
    })
    .lock()
    .unwrap_or_else(|e| e.into_inner())
}

fn save(st: &State) {
    let v = json!({"control": st.control, "advertise": st.advertise, "manual": st.manual});
    if let Err(e) = std::fs::write(save_path(), serde_json::to_string_pretty(&v).unwrap_or_default()) {
        wbs_log::warn("EMBER", &format!("save {}: {e}", save_path().display()));
    }
}

pub(crate) fn event(msg: String) {
    wbs_log::info("EMBER", &msg);
    let mut st = state();
    st.events.push_back((now_f64(), msg));
    while st.events.len() > EVENTS {
        st.events.pop_front();
    }
}

// ---- serving and Bonjour ----

static SERVING: OnceLock<Option<(u16, bool)>> = OnceLock::new();

/// (port, this machine only) while the tree is served.
pub fn serving() -> Option<(u16, bool)> {
    SERVING.get().copied().flatten()
}

fn mdns() -> Option<&'static mdns_sd::ServiceDaemon> {
    static D: OnceLock<Option<mdns_sd::ServiceDaemon>> = OnceLock::new();
    D.get_or_init(|| match mdns_sd::ServiceDaemon::new() {
        Ok(d) => Some(d),
        Err(e) => {
            wbs_log::warn("EMBER", &format!("Bonjour off: {e}"));
            None
        }
    })
    .as_ref()
}

static ANNOUNCED: Mutex<Option<String>> = Mutex::new(None);

/// Providers heard on Bonjour: full name → (host:port, name).
fn heard() -> MutexGuard<'static, BTreeMap<String, (String, String)>> {
    static H: OnceLock<Mutex<BTreeMap<String, (String, String)>>> = OnceLock::new();
    H.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

fn announce() {
    let want = state().advertise && !quiet() && serving().is_some_and(|(_, local)| !local);
    let mut a = ANNOUNCED.lock().unwrap_or_else(|e| e.into_inner());
    let Some(d) = mdns() else { return };
    if want && a.is_none() {
        let name = format!("WBS Ember tree {}", wbs_sdp::host_name());
        let props = [("dtd", "glow"), ("tree", "WBS Ember tree")];
        if let Ok(info) = mdns_sd::ServiceInfo::new(SERVICE, &name, &wbs_sdp::mdns_host(), wbs_net::host_v4().to_string(), port(), &props[..]) {
            let full = info.get_fullname().to_string();
            if d.register(info).is_ok() {
                *a = Some(full);
            }
        }
    } else if !want {
        if let Some(full) = a.take() {
            if let Ok(rx) = d.unregister(&full) {
                let _ = rx.recv_timeout(Duration::from_millis(500));
            }
        }
    }
}

fn browse() {
    let Some(d) = mdns() else { return };
    let Ok(rx) = d.browse(SERVICE) else { return };
    while let Ok(ev) = rx.recv() {
        match ev {
            mdns_sd::ServiceEvent::ServiceResolved(info) => {
                let addrs = info.get_addresses_v4();
                let Some(ip) = addrs.iter().find(|a| !a.is_loopback()).or(addrs.iter().next()) else { continue };
                let full = info.get_fullname().to_string();
                let name = full.split("._").next().unwrap_or(&full).replace("\\032", " ");
                if tree::clean(&name) {
                    heard().insert(full, (format!("{ip}:{}", info.get_port()), name));
                }
            }
            mdns_sd::ServiceEvent::ServiceRemoved(_, full) => {
                heard().remove(&full);
            }
            _ => {}
        }
    }
}

pub fn start() {
    let p = port();
    let local = quiet();
    let served = match provider::bind(p, local) {
        Ok(l) => {
            std::thread::Builder::new().name("ember-provider".into()).spawn(move || provider::serve(l, &tap::TapSource)).ok();
            wbs_log::info("EMBER", &format!("WBS Ember tree on {}:{p}", if local { "127.0.0.1" } else { "every interface" }));
            Some((p, local))
        }
        Err(e) => {
            wbs_log::warn("EMBER", &format!("WBS Ember tree off: :{p}: {e}"));
            None
        }
    };
    let _ = SERVING.set(served);
    announce();
    std::thread::Builder::new().name("ember-find".into()).spawn(browse).ok();
}

// ---- the API ----

/// IS-12-style devices for GET /api/plugins: the provider and the viewer. Counters only.
pub fn devices() -> Vec<wbs_plugin::Device> {
    let (control, advertise) = {
        let st = state();
        (st.control, st.advertise)
    };
    let (open, known) = viewer::facts();
    vec![
        wbs_plugin::Device {
            id: "provider".into(),
            label: "WBS EMBER TREE".into(),
            kind: "ember-provider".into(),
            on: serving().is_some(),
            endpoints: vec!["/api/ember#control".into(), "/api/ember#advertise".into()],
            extra: json!({"port": serving().map(|s| s.0).unwrap_or_else(port), "local_only": serving().map(|s| s.1), "consumers": provider::count(), "control": control, "advertise": advertise}),
            ..Default::default()
        },
        wbs_plugin::Device {
            id: "viewer".into(),
            label: "EMBER+ VIEWER".into(),
            kind: "ember-consumer".into(),
            on: open,
            endpoints: vec!["/api/ember#open".into(), "/api/ember#test".into()],
            extra: json!({"elements": known}),
            ..Default::default()
        },
    ]
}

/// The providers to pick from: this Tap's, those heard, those added by hand.
fn providers() -> Vec<Value> {
    let mut v = Vec::new();
    if let Some((p, _)) = serving() {
        v.push(json!({"addr": format!("127.0.0.1:{p}"), "name": "WBS Ember tree · THIS TAP", "mine": true}));
    }
    let me = wbs_net::host_v4().to_string();
    for (addr, name) in heard().values() {
        if !(addr.starts_with(&format!("{me}:")) && serving().is_some_and(|(p, _)| addr.ends_with(&format!(":{p}")))) {
            v.push(json!({"addr": addr, "name": name, "heard": true}));
        }
    }
    for m in state().manual.iter() {
        v.push(json!({"addr": m, "name": m, "manual": true}));
    }
    v
}

/// GET /api/ember
pub fn status(query: &str) -> Value {
    let open = wbs_plugin::reply::qs_first(query, "open").filter(|a| !a.trim().is_empty());
    let expand: Vec<Vec<u32>> = wbs_plugin::reply::qs_first(query, "expand")
        .map(|e| e.split(',').filter_map(viewer::parse_path).filter(|p| !p.is_empty()).collect())
        .unwrap_or_default();
    if let Some(a) = &open {
        viewer::want(a, &expand);
    }
    let (control, advertise, manual, events) = {
        let st = state();
        (st.control, st.advertise, st.manual.clone(), st.events.iter().map(|(t, m)| json!({"t": t, "msg": m})).collect::<Vec<_>>())
    };
    json!({
        "transmit": {
            "tree": tree::TREE, "port": serving().map(|s| s.0), "local_only": serving().map(|s| s.1), "control": control,
            "advertise": advertise, "announced": ANNOUNCED.lock().map(|a| a.is_some()).unwrap_or(false),
            "consumers": provider::status(),
        },
        "receive": {"providers": providers(), "manual": manual, "open": viewer::status(open.as_deref())},
        "test": tester::status(),
        "events": events,
        "announce": !quiet(),
    })
}

fn path_of(o: &Map<String, Value>) -> Result<Vec<u32>, String> {
    let p = o.get("path").ok_or("needs path")?;
    match p {
        Value::String(s) => viewer::parse_path(s).ok_or_else(|| format!("path {s}")),
        Value::Array(a) => a.iter().map(|x| x.as_u64().map(|n| n as u32).ok_or("path: numbers".to_string())).collect(),
        _ => Err("path: \"1.2.3\"".into()),
    }
}

/// POST /api/ember
pub fn control(body: &Map<String, Value>) -> Result<Value, String> {
    let b = |k: &str| body.get(k).and_then(|v| v.as_bool());
    let obj = |k: &str| body.get(k).and_then(|v| v.as_object());
    // a write through the viewer goes to the provider it has open (the address must be that one)
    let opened = |o: &Map<String, Value>| -> Result<(), String> {
        if let Some(a) = o.get("addr").and_then(|v| v.as_str()) {
            viewer::want(a, &[]);
        }
        Ok(())
    };
    if let Some(on) = b("control") {
        let mut st = state();
        st.control = on;
        save(&st);
        drop(st);
        event(format!("control from consumers {}", if on { "ON: they may set, connect and invoke" } else { "off (read only)" }));
    } else if let Some(on) = b("advertise") {
        let mut st = state();
        st.advertise = on;
        save(&st);
        drop(st);
        announce();
        event(format!("WBS Ember tree {}", if on { "announced" } else { "withdrawn" }));
    } else if let Some(a) = body.get("add").and_then(|v| v.as_str()) {
        let a = conn::addr_of(a);
        if a.contains(char::is_whitespace) || !tree::clean(&a) {
            return Err("host:port".into());
        }
        let mut st = state();
        if !st.manual.contains(&a) {
            st.manual.push(a.clone());
            save(&st);
        }
        drop(st);
        event(format!("added {a}"));
    } else if let Some(a) = body.get("remove").and_then(|v| v.as_str()) {
        let mut st = state();
        st.manual.retain(|x| x != a);
        save(&st);
    } else if let Some(a) = body.get("test").and_then(|v| v.as_str()) {
        tester::start(a)?;
    } else if let Some(o) = obj("set") {
        opened(o)?;
        viewer::ask(viewer::Ask::Set(path_of(o)?, o.get("value").cloned().unwrap_or(Value::Null)))?;
    } else if let Some(o) = obj("connect") {
        opened(o)?;
        let target = o.get("target").and_then(|v| v.as_u64()).ok_or("connect needs target")? as u32;
        let sources: Vec<u32> = o.get("sources").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect()).unwrap_or_default();
        let op = match o.get("operation").and_then(|v| v.as_str()).unwrap_or("absolute") {
            "connect" => glow::OP_CONNECT,
            "disconnect" => glow::OP_DISCONNECT,
            _ => glow::OP_ABSOLUTE,
        };
        viewer::ask(viewer::Ask::Connect(path_of(o)?, target, sources, op))?;
    } else if let Some(o) = obj("invoke") {
        opened(o)?;
        let args = o.get("arguments").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        viewer::ask(viewer::Ask::Invoke(path_of(o)?, args))?;
    } else {
        return Err("expected control, advertise, add, remove, test, set, connect or invoke".into());
    }
    Ok(status(""))
}

#[cfg(test)]
mod tests {
    #[test]
    fn devices_provider_and_viewer() {
        let d = super::devices();
        assert_eq!(d.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["provider", "viewer"]);
        assert!(!d.iter().any(|x| x.label.to_lowercase().contains("cbc")));
    }
}
