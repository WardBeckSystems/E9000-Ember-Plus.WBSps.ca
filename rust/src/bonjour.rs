// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Bonjour for Ember+: the announcement of the WBS Ember tree as `_ember._tcp`, and the finder of other providers.
//!
//! Why a separate file: Bonjour is one job, apart from the API (lib.rs) and the provider (provider.rs). lib.rs calls
//! `announce` and `browse`, and reads `heard` and `ANNOUNCED`.

use crate::{port, quiet, serving, state, tree, SERVICE};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

/// Gives the one Bonjour daemon (None when it does not start). Why: the announcement and the finder share it.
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

/// The full Bonjour name of the announcement (None: not announced). Why: the withdrawal needs the name, and GET shows it.
pub(crate) static ANNOUNCED: Mutex<Option<String>> = Mutex::new(None);

/// Gives the providers heard on Bonjour: full name → (host:port, name).
///
/// Why: the viewer offers each provider on the network as a pick.
pub(crate) fn heard() -> MutexGuard<'static, BTreeMap<String, (String, String)>> {
    static H: OnceLock<Mutex<BTreeMap<String, (String, String)>>> = OnceLock::new();
    H.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// Announces the tree, or withdraws it, so that the announcement agrees with the settings.
///
/// Why: the tree is announced only while ADVERTISE is on, the install profile announces, and the tree is served on
/// the network (not on this machine only).
pub(crate) fn announce() {
    let want = state().advertise && !quiet() && serving().is_some_and(|(_, local)| !local);
    let mut a = ANNOUNCED.lock().unwrap_or_else(|e| e.into_inner());
    // Nothing to announce and nothing to withdraw: no Bonjour daemon (it joins 224.0.0.251; Tap #9 local only).
    if !want && a.is_none() {
        return;
    }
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

/// Listens for `_ember._tcp` providers until the daemon stops, and keeps them in `heard`.
///
/// Why: the viewer lists each provider on the network. A name with the unsaid word is not kept.
pub(crate) fn browse() {
    // Local only (Tap #9): no Bonjour browse.
    if !wbs_common::profile::receive() {
        return;
    }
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
