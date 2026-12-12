// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Ember+ plugs in /api/ember and starts the WBS Ember tree (the provider) and its Bonjour finder.

use wbs_plugin::reply::loads_obj;
use wbs_plugin::{json_reply, Plugin, RouteResult};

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
        (path == "/api/ember").then(|| loads_obj(body).and_then(|d| crate::control(&d)).map(|v| json_reply(&v)))
    }
}

/// Plug Ember+ into the host.
pub fn plug() {
    wbs_plugin::register(&Ember);
}
