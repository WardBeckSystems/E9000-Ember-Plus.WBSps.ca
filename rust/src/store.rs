// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The shared state of the Ember+ module, its settings in ember.json and its event list.
//!
//! Why a separate file: the state and its file are one job, apart from the API (lib.rs) and Bonjour (bonjour.rs).
//! lib.rs, bonjour.rs, tap.rs and the threads (provider.rs, viewer.rs, tester.rs) use it through lib.rs.

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, OnceLock};
use wbs_common::now_f64;

/// The max. number of events that the state keeps. Why: GET /api/ember sends the list; it must not grow without end.
const EVENTS: usize = 100;

/// The state of the module: CONTROL, the Bonjour announcement, the providers added by hand and the events.
///
/// Why: the API, the provider and the viewer read and change it under one lock.
pub(crate) struct State {
    /// Writes from consumers are permitted (off by default).
    pub control: bool,
    /// Announce the WBS Ember tree on Bonjour.
    pub advertise: bool,
    /// The providers added by hand ("host:port").
    pub manual: Vec<String>,
    /// (time, text), the newest last.
    pub events: VecDeque<(f64, String)>,
}

/// Gives the path of ember.json: WBS_EMBER_FILE, else beside the Tap log. Why: the tests and the user can move it.
fn save_path() -> std::path::PathBuf {
    std::env::var("WBS_EMBER_FILE").map(Into::into).unwrap_or_else(|_| wbs_log::log_path().with_file_name("ember.json"))
}

/// Locks the state. The first call reads ember.json. A poisoned lock still gives the state.
///
/// Why: each part of the module uses the same state. The defaults are CONTROL off and the announcement on.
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

/// Writes CONTROL, the announcement and the providers added by hand to ember.json.
///
/// Why: the settings must stay after a restart of the Tap. A write error goes to the log.
pub(crate) fn save(st: &State) {
    let v = json!({"control": st.control, "advertise": st.advertise, "manual": st.manual});
    if let Err(e) = std::fs::write(save_path(), serde_json::to_string_pretty(&v).unwrap_or_default()) {
        wbs_log::warn("EMBER", &format!("save {}: {e}", save_path().display()));
    }
}

/// Writes an event to the Tap log and to the event list (max. 100).
///
/// Why: the face shows the last events (consumers, writes, tests). Do not call it while the state is locked.
pub(crate) fn event(msg: String) {
    wbs_log::info("EMBER", &msg);
    let mut st = state();
    st.events.push_back((now_f64(), msg));
    while st.events.len() > EVENTS {
        st.events.pop_front();
    }
}
