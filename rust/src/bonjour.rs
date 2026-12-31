// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Bonjour for Ember+: the announcement of the WBS (Ward-Beck Systems) Ember tree as `_ember._tcp`, and the finder of other providers.
//!
//! Why a separate file: Bonjour is one job, apart from the API (Application Programming Interface) (lib.rs) and the provider (provider.rs). lib.rs calls
//! `announce` and `browse`, and reads `heard` and `ANNOUNCED`.

use crate::{port, quiet, serving, state, tree, SERVICE};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

/// Gives the one Bonjour daemon (None when it does not start). Why: the announcement and the finder share it.
fn mdns() -> Option<&'static mdns_sd::ServiceDaemon> {
    static DAEMON: OnceLock<Option<mdns_sd::ServiceDaemon>> = OnceLock::new();
    DAEMON.get_or_init(|| match mdns_sd::ServiceDaemon::new() {
        Ok(daemon) => Some(daemon),
        Err(error) => {
            wbs_log::warn("EMBER", &format!("Bonjour off: {error}"));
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
    static HEARD: OnceLock<Mutex<BTreeMap<String, (String, String)>>> = OnceLock::new();
    HEARD.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Announces the tree, or withdraws it, so that the announcement agrees with the settings.
///
/// Why: the tree is announced only while ADVERTISE is on, the install profile announces, and the tree is served on
/// the network (not on this machine only).
pub(crate) fn announce() {
    let want = state().advertise && !quiet() && serving().is_some_and(|(_, local)| !local);
    let mut announced = ANNOUNCED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // Nothing to announce and nothing to withdraw: no Bonjour daemon (it joins 224.0.0.251; Tap #9 local only).
    if !want && announced.is_none() {
        return;
    }
    let Some(daemon) = mdns() else { return };
    if want && announced.is_none() {
        let name = format!("WBS Ember tree {}", wbs_sdp::host_name());
        let properties = [("dtd", "glow"), ("tree", "WBS Ember tree")];
        if let Ok(service_information) = mdns_sd::ServiceInfo::new(SERVICE, &name, &wbs_sdp::mdns_host(), wbs_net::host_ip_version_4().to_string(), port(), &properties[..]) {
            let full = service_information.get_fullname().to_string();
            if daemon.register(service_information).is_ok() {
                *announced = Some(full);
            }
        }
    } else if !want {
        if let Some(full) = announced.take() {
            if let Ok(receiver) = daemon.unregister(&full) {
                let _ = receiver.recv_timeout(Duration::from_millis(500));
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
    let Some(daemon) = mdns() else { return };
    let Ok(receiver) = daemon.browse(SERVICE) else { return };
    while let Ok(event) = receiver.recv() {
        match event {
            mdns_sd::ServiceEvent::ServiceResolved(service_information) => {
                let addresses = service_information.get_addresses_v4();
                let Some(chosen_address) = addresses.iter().find(|address| !address.is_loopback()).or(addresses.iter().next()) else { continue };
                let full = service_information.get_fullname().to_string();
                let name = full.split("._").next().unwrap_or(&full).replace("\\032", " ");
                if tree::clean(&name) {
                    heard().insert(full, (format!("{chosen_address}:{}", service_information.get_port()), name));
                }
            }
            mdns_sd::ServiceEvent::ServiceRemoved(_, full) => {
                heard().remove(&full);
            }
            _ => {}
        }
    }
}
