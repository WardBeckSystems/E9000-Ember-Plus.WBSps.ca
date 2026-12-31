// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Ember+ in the Tap: the WBS (Ward-Beck Systems) Ember tree (a provider), an Ember+ viewer and a tester. The XTM
//! (Ward-Beck XTM console) shows it as the EMBER+ tab of the Discovery bay.
//!
//! Why: the user asked for it (user, 2026-12-12: "an ember+ viewer and tester … I would like to transmit an ember tree
//! that is all the NMOS-IS12 and connections as well"; "just call it WBS Ember tree").
//!
//! Transmitter (provider.rs, tree.rs, tap.rs): the WBS Ember tree, an Ember+ provider on TCP (Transmission Control Protocol) :9000 (WBS_EMBER_PORT).
//! It holds each Tap module as its NMOS (Networked Media Open Specifications) IS-12 device with its objects by oid, and the router as a matrix (just the
//! modules: no protocol, no other node). Consumers can write only while CONTROL is on (on by default). The tree
//! is announced as `_ember._tcp` (Bonjour) while the install profile announces. Else, it is served on this machine
//! only (127.0.0.1).
//!
//! Receiver (viewer.rs): an Ember+ viewer of each provider (heard on Bonjour, this Tap's, added by hand as
//! host:port). It walks what is opened, sets parameters, changes matrix connections and invokes functions.
//!
//! Tester (tester.rs): walks the whole tree of a provider on a connection of its own and checks it (framing,
//! decoding, keep-alives, each directory answered, values against their types and ranges, matrix connections,
//! functions).
//!
//! This file holds the port, the start, the devices list and the API (Application Programming Interface). Other files:
//! - store.rs: the shared state, ember.json and the events.
//! - bonjour.rs: the announcement and the finder.
//! - provider.rs, tree.rs, tap.rs: the transmitter.
//! - viewer.rs, tester.rs, connection.rs: the receiver and the tester.
//! - glow.rs, s101.rs, ber.rs: the Ember+ wire format.
//! - plugin.rs: the plugin that connects the crate to the Tap host.
//!
//! API:
//! - GET  /api/ember[?open=<host:port>&expand=<path>,<path>…]: {transmit, receive: {providers, manual, open}, test, events}
//! - POST /api/ember: {"control": true | false} | {"advertise": true | false} | {"add": "host:port"} | {"remove": "host:port"}
//!   | {"test": "host:port"} | {"set": {"addr", "path": "1.2.3", "value"}}
//!   | {"connect": {"addr", "path", "target", "sources": [..], "operation"}} | {"invoke": {"addr", "path", "arguments": [..]}}
//!   ("addr" is the key of the provider's address.)
//!
//! The Tap keeps the settings in ember.json beside the log.
//!
//! # Build with it
//!
//! ```
//! // Write one parameter as Ember+ bytes, and read it back. No network, no Tap.
//! use wbs_ember::glow::{decode, elements, Element, Item, Kind, Value};
//! use wbs_ember::s101::{ember_frames, Decoder, Message};
//!
//! let mut gain = Element::new(Kind::Parameter, [1, 2, 3].to_vec(), "gain").described("Gain in dB");
//! gain.parameter_to_change().unwrap().value = Some(Value::Real(-6.0));
//! let wire = ember_frames(&elements(&[gain])).concat(); // send these bytes over TCP (Transmission Control Protocol)
//!
//! for message in Decoder::default().push(&wire) {
//!     let Message::Ember(payload) = message else { continue };
//!     let Item::Element(element) = &decode(&payload).unwrap().items[0] else { panic!("not an element") };
//!     assert_eq!((element.path.as_slice(), &element.parameter().unwrap().value), (&[1, 2, 3][..], &Some(Value::Real(-6.0))));
//! }
//! ```

pub mod ber;
mod bonjour;
pub mod connection;
pub mod glow;
pub mod plugin;
pub mod provider;
pub mod s101;
mod store;
pub mod tap;
pub mod tester;
pub mod tree;
pub mod viewer;
pub use plugin::plug;
pub(crate) use store::{event, state};

#[cfg(test)]
mod wire_tests;

use bonjour::{announce, heard, ANNOUNCED};
use serde_json::{json, Map, Value};
use std::sync::{Arc, OnceLock};
use wbs_common::bind::Binding;
use store::save;

/// The Bonjour service type of Ember+. Why: the announcement and the finder use it.
pub const SERVICE: &str = "_ember._tcp.local.";

/// Gives the TCP port of the WBS Ember tree: WBS_EMBER_PORT, else 9000. Why: 9000 is the usual Ember+ port.
pub fn port() -> u16 {
    std::env::var("WBS_EMBER_PORT").ok().and_then(|text| text.trim().parse().ok()).unwrap_or(9000)
}

/// True when the tree must not be announced and must serve this machine only: the install profile announces nothing,
/// or a dry run (WBS_EMBER_LIVE=1 announces all the same).
///
/// Why: a Tap that must stay quiet on the network must not open a provider to it.
pub fn quiet() -> bool {
    !wbs_common::profile::announce_with(Some("WBS_EMBER_LIVE"))
}

// ---- serving ----

/// The port of the served tree: bound at the start, or tried again each 30 s while taken (Tap #74).
///
/// Why: the API, Bonjour and the devices list read what it got.
static SERVING: OnceLock<Arc<Binding>> = OnceLock::new();

/// Gives (port, this machine only) while the tree is served. Why: the API, Bonjour and the devices list need it.
pub fn serving() -> Option<(u16, bool)> {
    SERVING.get().and_then(|binding| binding.served())
}

/// True while the port is taken by another program. Why: the face says PORT TAKEN.
pub fn port_taken() -> bool {
    SERVING.get().is_some_and(|binding| binding.port_taken())
}

/// Binds and serves the WBS Ember tree, announces it, and starts the Bonjour finder.
///
/// Why: the host calls it once. When the port is taken, the tree is off, the log says why, and the port is tried again
/// each 30 s (Tap #74).
pub fn start() {
    // every interface only where the profile's firewall opens :9000 (linux/tap-ports.tsv, Tap #83)
    let local = !wbs_common::profile::lan("ember", Some("WBS_EMBER_LIVE"));
    let _ = SERVING.set(listen(port(), local, wbs_common::bind::RETRY, &tap::TapSource));
    announce();
    std::thread::Builder::new().name("ember-find".into()).spawn(bonjour::browse).ok();
}

/// Binds `p` (this machine only when `local`), each `every` until free, and serves the tree of `src` on it.
///
/// Why: start() and the test of a taken port.
pub(crate) fn listen(port: u16, local: bool, every: std::time::Duration, source: &'static dyn tree::Source) -> Arc<Binding> {
    wbs_common::bind::keep_bound_every(every, "EMBER", "WBS Ember tree", port, local, move || provider::bind(port, local), move |listener| {
        std::thread::Builder::new().name("ember-provider".into()).spawn(move || provider::serve(listener, source)).ok();
        wbs_log::information("EMBER", &format!("WBS Ember tree on {}:{port}", if local { "127.0.0.1" } else { "every interface" }));
        // a late bind: announce now (at the start, SERVING is not set yet, and start() announces)
        announce();
    })
}

// ---- the API ----

/// Gives the devices for GET /api/plugins: the provider and the viewer, with counters only.
///
/// Why: the devices list and NMOS show the provider and the viewer, as for each Tap plugin.
pub fn devices() -> Vec<wbs_plugin::Device> {
    let (control, advertise) = {
        let module_state = state();
        (module_state.control, module_state.advertise)
    };
    let (open, known) = viewer::facts();
    vec![
        wbs_plugin::Device {
            id: "provider".into(),
            label: "WBS EMBER TREE".into(),
            kind: "ember-provider".into(),
            on: serving().is_some(),
            endpoints: vec!["/api/ember#control".into(), "/api/ember#advertise".into()],
            extra: json!({"port": serving().map(|served| served.0).unwrap_or_else(port), "local_only": serving().map(|served| served.1), "port_taken": port_taken(), "consumers": provider::count(), "control": control, "advertise": advertise}),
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

/// Gives the providers to pick from: this Tap's, the providers heard on Bonjour, and the providers added by hand.
///
/// Why: the viewer and the tester need a list. This Tap's provider is not listed twice.
fn providers() -> Vec<Value> {
    let mut providers_list = Vec::new();
    if let Some((port, _)) = serving() {
        providers_list.push(json!({"addr": format!("127.0.0.1:{port}"), "name": "WBS Ember tree · THIS TAP", "mine": true}));
    }
    let own_address = wbs_net::host_ip_version_4().to_string();
    for (address, name) in heard().values() {
        if !(address.starts_with(&format!("{own_address}:")) && serving().is_some_and(|(port, _)| address.ends_with(&format!(":{port}")))) {
            providers_list.push(json!({"addr": address, "name": name, "heard": true}));
        }
    }
    for manual_address in state().manual.iter() {
        providers_list.push(json!({"addr": manual_address, "name": manual_address, "manual": true}));
    }
    providers_list
}

/// Gives the reply of GET /api/ember. With `open=`, the viewer opens that provider and walks the `expand` paths.
///
/// Why: the face polls it while it shows. The poll keeps the viewer's connection open.
pub fn status(query: &str) -> Value {
    let open = wbs_plugin::reply::query_value(query, "open").filter(|address| !address.trim().is_empty());
    let expand: Vec<Vec<u32>> = wbs_plugin::reply::query_value(query, "expand")
        .map(|expand_text| expand_text.split(',').filter_map(viewer::parse_path).filter(|path| !path.is_empty()).collect())
        .unwrap_or_default();
    if let Some(address) = &open {
        viewer::want(address, &expand);
    }
    let (control, advertise, manual, events) = {
        let module_state = state();
        (module_state.control, module_state.advertise, module_state.manual.clone(), module_state.events.iter().map(|(time, text)| json!({"t": time, "msg": text})).collect::<Vec<_>>())
    };
    json!({
        "transmit": {
            "tree": tree::TREE, "port": serving().map(|served| served.0), "serving": serving().is_some(), "port_taken": port_taken(),
            "local_only": serving().map(|served| served.1), "control": control,
            "advertise": advertise, "announced": ANNOUNCED.lock().map(|announced| announced.is_some()).unwrap_or(false),
            "consumers": provider::status(),
        },
        "receive": {"providers": providers(), "manual": manual, "open": viewer::status(open.as_deref())},
        "test": tester::status(),
        "events": events,
        "announce": !quiet(),
    })
}

/// Reads the `path` of a POST: "1.2.3" or [1, 2, 3]. Why: set, connect and invoke take either form.
fn path_of(request: &Map<String, Value>) -> Result<Vec<u32>, String> {
    let path_value = request.get("path").ok_or("needs path")?;
    match path_value {
        Value::String(text) => viewer::parse_path(text).ok_or_else(|| format!("path {text}")),
        Value::Array(array) => array.iter().map(|item| item.as_u64().map(|number| number as u32).ok_or("path: numbers".to_string())).collect(),
        _ => Err("path: \"1.2.3\"".into()),
    }
}

/// Applies POST /api/ember: control, advertise, add, remove, test, set, connect or invoke. The reply is the GET reply.
///
/// Why: the face's keys send their changes here. Errors: a field that is not correct, or no provider open.
pub fn control(body: &Map<String, Value>) -> Result<Value, String> {
    let flag = |key: &str| body.get(key).and_then(|value| value.as_bool());
    let object = |key: &str| body.get(key).and_then(|value| value.as_object());
    // A write through the viewer goes to the provider that it has open (the address must be that provider).
    let opened = |request: &Map<String, Value>| -> Result<(), String> {
        if let Some(address) = request.get("addr").and_then(|value| value.as_str()) {
            viewer::keep(address);
        }
        Ok(())
    };
    if let Some(on) = flag("control") {
        let mut module_state = state();
        module_state.control = on;
        save(&module_state);
        drop(module_state);
        event(format!("control from consumers {}", if on { "ON: they may set, connect and invoke" } else { "off (read only)" }));
    } else if let Some(on) = flag("advertise") {
        let mut module_state = state();
        module_state.advertise = on;
        save(&module_state);
        drop(module_state);
        announce();
        event(format!("WBS Ember tree {}", if on { "announced" } else { "withdrawn" }));
    } else if let Some(typed) = body.get("add").and_then(|value| value.as_str()) {
        let address = connection::address_of(typed);
        if address.contains(char::is_whitespace) || !tree::clean(&address) {
            return Err("host:port".into());
        }
        let mut module_state = state();
        if !module_state.manual.contains(&address) {
            module_state.manual.push(address.clone());
            save(&module_state);
        }
        drop(module_state);
        event(format!("added {address}"));
    } else if let Some(address) = body.get("remove").and_then(|value| value.as_str()) {
        let mut module_state = state();
        module_state.manual.retain(|kept| kept != address);
        save(&module_state);
    } else if let Some(address) = body.get("test").and_then(|value| value.as_str()) {
        tester::start(address)?;
    } else if let Some(request) = object("set") {
        opened(request)?;
        viewer::ask(viewer::Ask::Set(path_of(request)?, request.get("value").cloned().unwrap_or(Value::Null)))?;
    } else if let Some(request) = object("connect") {
        opened(request)?;
        let target = request.get("target").and_then(|value| value.as_u64()).ok_or("connect needs target")? as u32;
        let sources: Vec<u32> = request.get("sources").and_then(|value| value.as_array()).map(|array| array.iter().filter_map(|item| item.as_u64().map(|number| number as u32)).collect()).unwrap_or_default();
        let operation = match request.get("operation").and_then(|value| value.as_str()).unwrap_or("absolute") {
            "connect" => glow::OPERATION_CONNECT,
            "disconnect" => glow::OPERATION_DISCONNECT,
            _ => glow::OPERATION_ABSOLUTE,
        };
        viewer::ask(viewer::Ask::Connect(path_of(request)?, target, sources, operation))?;
    } else if let Some(request) = object("invoke") {
        opened(request)?;
        let arguments = request.get("arguments").and_then(|value| value.as_array()).cloned().unwrap_or_default();
        viewer::ask(viewer::Ask::Invoke(path_of(request)?, arguments))?;
    } else {
        return Err("expected control, advertise, add, remove, test, set, connect or invoke".into());
    }
    Ok(status(""))
}

#[cfg(test)]
mod tests {
    /// Checks the two devices, and that no label has the unsaid word.
    #[test]
    fn devices_provider_and_viewer() {
        let devices = super::devices();
        assert_eq!(devices.iter().map(|device| device.id.as_str()).collect::<Vec<_>>(), ["provider", "viewer"]);
        assert!(!devices.iter().any(|device| device.label.to_lowercase().contains("cbc")));
    }
}
