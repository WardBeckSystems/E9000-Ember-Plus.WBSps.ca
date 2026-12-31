// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The plugin of Ember+ for the Tap host: the route /api/ember, the devices and the start (the WBS (Ward-Beck Systems) Ember tree and its
//! Bonjour finder).
//!
//! Why a separate file: the connection to the host is one job, apart from the module (lib.rs). The host calls `plug`.

use wbs_plugin::reply::loads_object;
use wbs_plugin::{json_reply, Plugin, RouteResult};

/// The Ember+ plugin. Why: the host finds the route, the devices and the start through the `Plugin` trait.
struct Ember;

impl Plugin for Ember {
    wbs_plugin::endpoints!();
    fn name(&self) -> &'static str {
        "ember"
    }
    fn devices(&self) -> Vec<wbs_plugin::Device> {
        crate::devices()
    }
    fn start(&self) {
        crate::start();
    }
    fn get(&self, path: &str, query: &str) -> Option<RouteResult> {
        (path == "/api/ember").then(|| Ok(json_reply(&crate::status(query))))
    }
    fn post(&self, path: &str, body: &str) -> Option<RouteResult> {
        (path == "/api/ember").then(|| loads_object(body).and_then(|request| crate::control(&request)).map(|reply| json_reply(&reply)))
    }
}

/// Registers the plugin with the host. Why: the Tap calls this once at the start; without it, /api/ember does not exist.
pub fn plug() {
    wbs_plugin::register(&Ember);
}
