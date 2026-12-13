// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The WBS Ember tree: the Tap as one Ember+ tree, built when asked for, from what the Tap holds now.
//!
//! Why a separate file: the layout of the tree and its writes are one job, apart from the TCP side (provider.rs) and
//! the live Tap (tap.rs). The tree reads the Tap only through the `Source` trait, so that the tests can use a fake.
//!
//!   1           WBS Ember tree
//!   1.1         identity          product, host, version, port, control (writes allowed)
//!   1.2         NMOS-IS-12        one node per IS-12 device (a Tap module, sorted by name), and under it its
//!                                 MS-05-02 objects by oid, the same oids its IS-12 control has (wbs_nmos_model::model):
//!     1.2.m.2   DeviceManager     module, uuid, serial, version, href (its IS-12 control)
//!     1.2.m.3   ClassManager      the control classes it uses
//!     1.2.m.o   an API block      (WbsApiEndpoint) path, methods, value (GET, when asked), lastResult, Post()
//!     1.2.m.o   a parameter       (Wbs*Parameter) boolean / real / enum / string, its range, step and unit;
//!                                 an action (WbsActionParameter) is the function Fire()
//!   1.3         connections
//!     1.3.1     router            matrix nToN: targets 1 … 44 (RTR 1-12, INS CH 1-24, INS SG 1-8), sources = the
//!                                 MXL flows (numbered as first seen, kept for the Tap's run), connections = routes
//!     1.3.2     names             the matrix's labels: 1 targets, 2 sources (a string per number)
//!     1.3.3     IS-05             one node for each NMOS receiver that the IS-05 rack lists: id, sender, active,
//!                                 transport, node
//!
//! Writes (a parameter's value, a matrix connection, a function) occur only while CONTROL is on (off by default).
//! Each write goes through the module's own POST. Nothing named for one broadcaster's set is in the tree (user,
//! 2026-12-12: "BE SURE to not use the name CBC in this transmitter and ember receiver"). Such a module, path, label
//! or value is left out (`clean`, `scrub`).

use crate::glow::{self, Connection, Element, Kind, Value};
use serde_json::{json, Value as J};
use std::collections::BTreeMap;
use std::sync::Arc;
use wbs_nmos_model::model::{self as is12, Device as Is12Device, Kind as ObjKind};
use wbs_plugin::params::{Kind as PKind, Param};

/// The name of the tree. Why: the user asked for it (user, 2026-12-12: "just call it WBS Ember tree").
pub const TREE: &str = "WBS Ember tree";
/// The max. length of a text value, in bytes. Why: a big API answer must not make a too big message.
const TEXT_MAX: usize = 8192;

/// The word that the tree must not carry, in any case. Why: the user asked for it (see the file comment).
const UNSAID: &str = "cbc";

/// True when `s` does not have the unsaid word. Why: each name and value is checked before it goes into the tree.
pub fn clean(s: &str) -> bool {
    !s.to_lowercase().contains(UNSAID)
}

/// Gives a JSON value without each key, string and entry that has the unsaid word.
///
/// Why: API answers go into the tree as text, and must be clean.
pub fn scrub(v: J) -> J {
    match v {
        J::String(s) if !clean(&s) => J::Null,
        J::Array(a) => J::Array(a.into_iter().filter(|x| !x.as_str().is_some_and(|s| !clean(s))).map(scrub).collect()),
        J::Object(m) => J::Object(m.into_iter().filter(|(k, x)| clean(k) && !x.as_str().is_some_and(|s| !clean(s))).map(|(k, x)| (k, scrub(x))).collect()),
        other => other,
    }
}

/// Gives a JSON value as clean text, cut at TEXT_MAX on a character boundary. Why: the tree's text values.
fn text(v: J) -> String {
    let s = match scrub(v) {
        J::String(s) => s,
        other => other.to_string(),
    };
    if s.len() > TEXT_MAX {
        let mut cut = TEXT_MAX;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        format!("{}…", &s[..cut])
    } else {
        s
    }
}

/// One module as the tree sees it: its IS-12 identity, endpoints and parameters.
///
/// Why: the tree builds the module's IS-12 device from it, with the same oids as its IS-12 control.
#[derive(Clone)]
pub struct Module {
    pub name: String,
    pub uuid: String,
    pub serial: String,
    pub version: String,
    pub href: String,
    pub endpoints: Vec<(String, bool, bool)>,
    pub params: Vec<Param>,
}

/// What the tree asks of the Tap. Why: the live Tap (tap.rs) and the test fake both give it.
pub trait Source: Send + Sync {
    /// Gives the modules, sorted by name, without the unsaid word (shared, because the tree asks often).
    fn modules(&self) -> Arc<Vec<Module>>;
    /// Gives GET `path?query` (None: no such route).
    fn get(&self, path: &str, query: &str) -> Option<Result<J, String>>;
    /// Gives POST `path` with `body` (None: no such route).
    fn post(&self, path: &str, body: &J) -> Option<Result<J, String>>;
    /// Gives the value of an API block: a GET that never holds a consumer (a slow answer comes on a later ask).
    fn value_of(&self, path: &str) -> Option<Result<J, String>> {
        self.get(path, "")
    }
    /// Gives the value of a parameter.
    fn param_value(&self, path: &str) -> J;
    /// Sets a parameter (an action: fires it).
    fn param_set(&self, path: &str, value: &J) -> Result<J, String>;
    /// True when writes are permitted (CONTROL).
    fn control(&self) -> bool;
    /// Gives the host name.
    fn host(&self) -> String;
    /// Gives the provider's port.
    fn port(&self) -> u16;
    /// Gives the number of a router source (an MXL flow): given once, then kept.
    fn source_number(&self, flow: &str) -> u32;
}

/// What a write did: the elements changed (to send to each consumer), or why not. Why: the provider broadcasts them.
pub type Wrote = Result<Vec<Element>, String>;

/// Gives a read-only parameter with a value. Why: the identity and IS-05 values.
fn param(path: Vec<u32>, id: &str, v: Value) -> Element {
    let mut e = Element::new(Kind::Parameter, path, id);
    e.ptype = Some(match v.type_of() {
        0 => glow::T_STRING,
        t => t,
    });
    e.value = Some(v);
    e.access = Some(glow::A_READ);
    e
}

/// Gives a read-only string parameter. Why: most fixed values of the tree are text.
fn sparam(path: Vec<u32>, id: &str, s: impl Into<String>) -> Element {
    let mut e = param(path, id, Value::Str(s.into()));
    e.ptype = Some(glow::T_STRING);
    e
}

/// Gives an online node. Why: each branch of the tree.
fn node(path: Vec<u32>, id: &str, description: impl Into<String>) -> Element {
    let mut e = Element::new(Kind::Node, path, id).described(description);
    e.is_online = Some(true);
    e
}

/// The tree of one consumer session, over a source, with its caches.
///
/// Why: a walk asks for the same devices and reads many times. The caches live as long as the session.
pub struct Tree<'a> {
    pub src: &'a dyn Source,
    /// The IS-12 device of each module, built once (its objects do not change; their values are read when asked).
    devices: std::cell::RefCell<BTreeMap<String, Arc<Is12Device>>>,
    /// The answers of the router, the flows and the IS-05 rack, kept for 1 s (a walk asks for them again and again).
    reads: std::cell::RefCell<BTreeMap<String, (std::time::Instant, Option<J>)>>,
}

impl<'a> Tree<'a> {
    /// Gives a tree over `src` with empty caches. Why: each consumer session has its own tree.
    pub fn new(src: &'a dyn Source) -> Tree<'a> {
        Tree { src, devices: Default::default(), reads: Default::default() }
    }

    /// Gives the modules on the tree (number n is index n − 1). Why: the branch 1.2 numbers them so.
    fn modules(&self) -> Arc<Vec<Module>> {
        self.src.modules()
    }

    /// Gives module number `n` (1 …). Why: each path under 1.2 starts with it.
    fn module(&self, n: u32) -> Option<Module> {
        self.modules().get(n.checked_sub(1)? as usize).cloned()
    }

    /// Gives GET `path?query`, kept for 1 s. Why: the router, the flows and IS-05 are read many times in a walk.
    fn read(&self, path: &str, query: &str) -> Option<J> {
        let k = format!("{path}?{query}");
        if let Some((t, v)) = self.reads.borrow().get(&k) {
            if t.elapsed() < std::time::Duration::from_secs(1) {
                return v.clone();
            }
        }
        let v = self.src.get(path, query).and_then(|r| r.ok());
        self.reads.borrow_mut().insert(k, (std::time::Instant::now(), v.clone()));
        v
    }

    /// Gives the module's IS-12 device (built once): its objects by the oids that its IS-12 control gives them.
    ///
    /// Why: the tree must have the same oids as IS-12.
    fn device(&self, m: &Module) -> Arc<Is12Device> {
        if let Some(d) = self.devices.borrow().get(&m.name) {
            return d.clone();
        }
        let paths: Vec<(&str, bool, bool)> = m.endpoints.iter().map(|(p, g, po)| (p.as_str(), *g, *po)).collect();
        let mut d = Is12Device::new(&m.name, &m.uuid, &m.serial, &m.version, &paths);
        d.add_params(&m.params);
        let d = Arc::new(d);
        self.devices.borrow_mut().insert(m.name.clone(), d.clone());
        d
    }

    /// True when an IS-12 object has no unsaid word in its role, description, path or label. Why: such objects are left out.
    fn obj_clean(o: &is12::Obj) -> bool {
        clean(&o.role)
            && clean(&o.description)
            && match &o.kind {
                ObjKind::Endpoint { path, .. } => clean(path),
                ObjKind::Param(p) => clean(&p.path) && clean(&p.label),
                _ => true,
            }
    }

    /// Gives the element at `path` (without its children). Why: GetDirectory and the watch need single elements.
    pub fn element(&self, path: &[u32]) -> Option<Element> {
        if path.is_empty() {
            return None;
        }
        // One IS-12 object: make it alone (not its siblings, each with its value).
        if let [1, 2, m, oid] = path {
            let module = self.module(*m)?;
            let d = self.device(&module);
            let o = d.objs.get(oid).filter(|o| o.oid != 1 && Self::obj_clean(o))?;
            return Some(self.object(&path[..3], &module, o));
        }
        let parent = &path[..path.len() - 1];
        self.children(parent)?.into_iter().find(|e| e.path == path)
    }

    /// Gives what GetDirectory on `path` answers: its children (for the root: the one node of the tree).
    ///
    /// Why: the provider answers each GetDirectory from it. None: no such path.
    pub fn children(&self, path: &[u32]) -> Option<Vec<Element>> {
        let p = |tail: &[u32]| [path, tail].concat();
        Some(match path {
            [] => vec![node(vec![1], TREE, format!("Ward-Beck Audio Tap on {}: its NMOS IS-12 devices and its connections", self.src.host()))],
            [1] => vec![
                node(p(&[1]), "identity", "This Tap"),
                node(p(&[2]), "NMOS-IS-12", "Every Tap module as its NMOS IS-12 device, its objects by oid"),
                node(p(&[3]), "connections", "The router's crosspoints, and the NMOS IS-05 receivers' connections"),
            ],
            [1, 1] => {
                let mut c = vec![
                    sparam(p(&[1]), "product", "Ward-Beck Audio Tap"),
                    sparam(p(&[2]), "host", self.src.host()),
                    sparam(p(&[3]), "version", env!("CARGO_PKG_VERSION")),
                    param(p(&[4]), "port", Value::Int(self.src.port() as i64)),
                    param(p(&[5]), "control", Value::Bool(self.src.control())),
                ];
                c[4].description = Some("Writes from consumers allowed (set on the Tap: POST /api/ember {\"control\": true})".into());
                c
            }
            [1, 2] => self
                .modules()
                .iter()
                .enumerate()
                .map(|(i, m)| node(p(&[i as u32 + 1]), &m.name, format!("IS-12 device {} · {}", m.uuid, m.href)))
                .collect(),
            [1, 2, m] => {
                let m = self.module(*m)?;
                let d = self.device(&m);
                d.objs.values().filter(|o| o.oid != 1 && Self::obj_clean(o)).map(|o| self.object(path, &m, o)).collect()
            }
            [1, 2, m, oid] => {
                let m = self.module(*m)?;
                let d = self.device(&m);
                let o = d.objs.get(oid).filter(|o| Self::obj_clean(o))?;
                self.object_children(path, &m, &d, o)
            }
            [1, 3] => vec![self.router(), node(p(&[2]), "names", "The router's target and source names (its labels)"), node(p(&[3]), "IS-05", "The NMOS receivers and what each takes")],
            [1, 3, 2] => vec![node(p(&[1]), "targets", "Router destinations"), node(p(&[2]), "sources", "Router sources (MXL flows)")],
            [1, 3, 2, 1] => self.router_outputs().into_iter().map(|(n, label, _)| sparam(p(&[n]), &format!("t{n}"), label)).collect(),
            [1, 3, 2, 2] => self.router_sources().into_iter().map(|(n, _, label)| sparam(p(&[n]), &format!("s{n}"), label)).collect(),
            [1, 3, 3] => self.receivers().into_iter().map(|(n, r)| node(p(&[n]), &text(r["label"].clone()), text(r["id"].clone()))).collect(),
            [1, 3, 3, n] => {
                let r = self.receivers().into_iter().find(|(k, _)| k == n)?.1;
                let active = !r["active"].is_null() && r["active"] != json!(false);
                vec![
                    sparam(p(&[1]), "id", text(r["id"].clone())),
                    sparam(p(&[2]), "sender", text(r["sender_id"].clone()).replace("null", "")),
                    param(p(&[3]), "active", Value::Bool(active)),
                    sparam(p(&[4]), "transport", text(r["transport"].clone())),
                    sparam(p(&[5]), "node", text(r["node"].clone())),
                    sparam(p(&[6]), "device", text(r["device"].clone())),
                ]
            }
            _ => match self.element(path) {
                // A parameter, matrix or function has no children: the answer is the element itself.
                Some(e) if e.kind != Kind::Node => Vec::new(),
                _ => return None,
            },
        })
    }

    /// Gives an IS-12 object as an element under the module's node. Why: branch 1.2.m.
    fn object(&self, module_path: &[u32], m: &Module, o: &is12::Obj) -> Element {
        let path = [module_path, &[o.oid]].concat();
        let desc = format!("{} · oid {} · {}", is12::class_name(&o.class_id), o.oid, o.user_label.clone().unwrap_or_else(|| o.description.clone()));
        match &o.kind {
            ObjKind::Param(p) => self.param_element(path, &o.role, p).described(desc),
            _ => {
                let _ = m;
                node(path, &o.role, desc)
            }
        }
    }

    /// Gives an IS-12 parameter as a Glow parameter (or a function for an action), with its range, step and unit.
    ///
    /// Why: a consumer shows and sets each parameter in its type.
    fn param_element(&self, path: Vec<u32>, role: &str, p: &Param) -> Element {
        let raw = self.src.param_value(&p.path);
        let mut e = Element::new(Kind::Parameter, path.clone(), role);
        e.access = Some(if p.set.is_some() { glow::A_READ_WRITE } else { glow::A_READ });
        match &p.kind {
            PKind::Bool => {
                e.ptype = Some(glow::T_BOOLEAN);
                e.value = Some(Value::Bool(wbs_truthy(&raw)));
            }
            PKind::Number { min, max, unit, step } => {
                e.ptype = Some(glow::T_REAL);
                e.value = Some(Value::Real(raw.as_f64().unwrap_or(*min)));
                e.minimum = Some(Value::Real(*min));
                e.maximum = Some(Value::Real(*max));
                e.step = Some(Value::Real(*step));
                if !unit.is_empty() {
                    e.format = Some(format!("%.2f {unit}"));
                }
            }
            PKind::Enum(opts) => {
                let opts: Vec<&String> = opts.iter().filter(|o| clean(o)).collect();
                e.ptype = Some(glow::T_ENUM);
                let now = raw.as_str().map(String::from).unwrap_or_else(|| raw.to_string());
                e.value = Some(Value::Int(opts.iter().position(|o| **o == now).unwrap_or(0) as i64));
                e.enum_map = opts.iter().enumerate().map(|(i, o)| (o.to_string(), i as i64)).collect();
                e.enumeration = Some(opts.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n"));
                e.minimum = Some(Value::Int(0));
                e.maximum = Some(Value::Int(opts.len().saturating_sub(1) as i64));
            }
            PKind::Text => {
                e.ptype = Some(glow::T_STRING);
                e.value = Some(Value::Str(text(raw)));
            }
            PKind::Action => {
                let mut f = Element::new(Kind::Function, path, role);
                f.args = Some(Vec::new());
                f.result = Some(vec![(glow::T_STRING, "answer".into())]);
                return f;
            }
        }
        e
    }

    /// Gives the children of an IS-12 object: the DeviceManager fields, the classes, or an API block's fields.
    ///
    /// Why: branch 1.2.m.o.
    fn object_children(&self, path: &[u32], m: &Module, d: &Is12Device, o: &is12::Obj) -> Vec<Element> {
        let p = |n: u32| [path, &[n]].concat();
        match &o.kind {
            ObjKind::DeviceManager => vec![
                sparam(p(1), "module", m.name.clone()),
                sparam(p(2), "uuid", m.uuid.clone()),
                sparam(p(3), "serial", m.serial.clone()),
                sparam(p(4), "version", m.version.clone()),
                sparam(p(5), "href", m.href.clone()),
                sparam(p(6), "ncVersion", is12::NC_VERSION),
            ],
            ObjKind::ClassManager => {
                let mut classes: Vec<Vec<i64>> = d.objs.values().filter(|o| Self::obj_clean(o)).map(|o| o.class_id.clone()).collect();
                classes.sort();
                classes.dedup();
                classes
                    .iter()
                    .enumerate()
                    .map(|(i, c)| sparam(p(i as u32 + 1), &is12::class_name(c), c.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(".")))
                    .collect()
            }
            ObjKind::Endpoint { path: api, get, post } => {
                let methods = match (get, post) {
                    (true, true) => "GET, POST",
                    (true, false) => "GET",
                    (false, true) => "POST",
                    _ => "",
                };
                let mut c = vec![sparam(p(1), "path", api.clone()), sparam(p(2), "methods", methods)];
                if *get {
                    let v = match self.src.value_of(api) {
                        Some(Ok(v)) => text(v),
                        Some(Err(e)) => format!("error: {}", text(J::String(e))),
                        None => String::new(),
                    };
                    c.push(sparam(p(3), "value", v).described("What GET answers now (JSON text)"));
                }
                if *post {
                    let mut f = Element::new(Kind::Function, p(5), "Post").described(format!("POST a JSON body to {api} (CONTROL on)"));
                    f.args = Some(vec![(glow::T_STRING, "body".into())]);
                    f.result = Some(vec![(glow::T_STRING, "answer".into())]);
                    c.push(f);
                }
                c
            }
            _ => Vec::new(),
        }
    }

    /// Gives the router's destinations: (number, name, flows routed). Why: the matrix targets and connections.
    fn router_outputs(&self) -> Vec<(u32, String, Vec<String>)> {
        let Some(r) = self.read("/api/router", "") else { return Vec::new() };
        r["outputs"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|o| {
                        let n = o["out"].as_u64()? as u32;
                        let label = o["label"].as_str().filter(|l| clean(l)).unwrap_or("").to_string();
                        let inputs = o["inputs"].as_array().map(|i| i.iter().filter_map(|f| f.as_str().filter(|f| clean(f)).map(String::from)).collect()).unwrap_or_default();
                        Some((n, label, inputs))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Gives the router's sources: each MXL flow that can feed it, (number, flow id, name). Why: the matrix sources.
    fn router_sources(&self) -> Vec<(u32, String, String)> {
        let mut flows: BTreeMap<String, String> = BTreeMap::new();
        if let Some(m) = self.read("/api/mxl", "") {
            let mut add = |f: &J| {
                if let Some(id) = f["flow_id"].as_str().filter(|id| !id.starts_with("wbs-router-") && clean(id)) {
                    let label = f["label"].as_str().filter(|l| clean(l)).unwrap_or(id);
                    flows.insert(id.to_string(), label.to_string());
                }
            };
            m["flows"].as_array().into_iter().flatten().for_each(&mut add);
            if let Some(d) = m["domains"].as_object() {
                d.values().filter_map(|d| d["flows"].as_array()).flatten().for_each(&mut add);
            }
        }
        // A flow routed now is a source, also when the list does not have it.
        for (_, _, inputs) in self.router_outputs() {
            for f in inputs {
                flows.entry(f.clone()).or_insert(f);
            }
        }
        let mut v: Vec<(u32, String, String)> = flows.into_iter().map(|(id, l)| (self.src.source_number(&id), id, l)).collect();
        v.sort();
        v
    }

    /// Gives the router as an nToN matrix. Why: branch 1.3.1, the user asked for the connections.
    fn router(&self) -> Element {
        let outs = self.router_outputs();
        let srcs = self.router_sources();
        let num: BTreeMap<&str, u32> = srcs.iter().map(|(n, id, _)| (id.as_str(), *n)).collect();
        let mut m = Element::new(Kind::Matrix, vec![1, 3, 1], "router").described("The Tap's router: each destination the sum of the flows routed to it");
        m.matrix_type = Some(glow::N_TO_N);
        m.addressing_mode = Some(1); // Non-linear: the sources are numbered in the order first seen.
        m.target_count = Some(outs.len() as i64);
        m.source_count = Some(srcs.len() as i64);
        m.labels = vec![(vec![1, 3, 2], "names".into())];
        m.targets = Some(outs.iter().map(|o| o.0).collect());
        m.sources = Some(srcs.iter().map(|s| s.0).collect());
        m.connections = outs
            .iter()
            .map(|(n, _, inputs)| Connection { target: *n, sources: inputs.iter().filter_map(|f| num.get(f.as_str()).copied()).collect(), operation: None, disposition: Some(0) })
            .collect();
        m
    }

    /// Gives the receivers of the IS-05 rack, all pages (max. 64): (number, row), in the rack's order. Why: branch 1.3.3.
    fn receivers(&self) -> Vec<(u32, J)> {
        let mut out = Vec::new();
        let mut page = 0;
        loop {
            let Some(v) = self.read("/api/is05", &format!("receivers={page}")) else { break };
            let r = &v["receivers"];
            for row in r["rows"].as_array().into_iter().flatten() {
                if row["label"].as_str().is_some_and(clean) && row["id"].as_str().is_some_and(clean) {
                    out.push(row.clone());
                }
            }
            page += 1;
            if page >= r["pages"].as_u64().unwrap_or(0) || page >= 64 {
                break;
            }
        }
        out.into_iter().enumerate().map(|(i, r)| (i as u32 + 1, r)).collect()
    }

    // ---- writes ----

    /// Sets the parameter at `path` to `v` for a consumer. Gives the changed element.
    ///
    /// Why: a consumer writes parameters. Errors: CONTROL off, not a parameter, an enum index out of range.
    pub fn set(&self, path: &[u32], v: &Value) -> Wrote {
        if !self.src.control() {
            return Err("CONTROL is off: the WBS Ember tree is read only".into());
        }
        let [1, 2, m, oid] = path else { return Err("read only".into()) };
        let module = self.module(*m).ok_or("no such module")?;
        let d = self.device(&module);
        let o = d.objs.get(oid).filter(|o| Self::obj_clean(o)).ok_or("no such object")?;
        let ObjKind::Param(p) = &o.kind else { return Err("not a parameter".into()) };
        let j = match (&p.kind, v) {
            (PKind::Enum(opts), Value::Int(i)) => {
                let opts: Vec<&String> = opts.iter().filter(|o| clean(o)).collect();
                json!(opts.get(*i as usize).ok_or("enum index out of range")?)
            }
            (_, v) => v.json(),
        };
        self.src.param_set(&p.path, &j)?;
        self.reads.borrow_mut().clear();
        Ok(vec![self.element(path).ok_or("gone")?])
    }

    /// Changes the router's connections for a consumer (absolute, connect, disconnect). Gives the new matrix.
    ///
    /// Why: a consumer changes crosspoints. Errors: CONTROL off, an unknown target or source.
    pub fn connect(&self, path: &[u32], conns: &[Connection]) -> Wrote {
        if path != [1, 3, 1] {
            return Err("not a matrix".into());
        }
        if !self.src.control() {
            return Err("CONTROL is off: the WBS Ember tree is read only".into());
        }
        let flows: BTreeMap<u32, String> = self.router_sources().into_iter().map(|(n, id, _)| (n, id)).collect();
        let outs = self.router_outputs();
        for c in conns {
            let ids: Vec<String> = c.sources.iter().filter_map(|n| flows.get(n).cloned()).collect();
            if ids.len() != c.sources.len() {
                return Err(format!("target {}: unknown source", c.target));
            }
            let now: Vec<String> = outs.iter().find(|o| o.0 == c.target).ok_or(format!("no target {}", c.target))?.2.clone();
            let list: Vec<String> = match c.operation.unwrap_or(glow::OP_ABSOLUTE) {
                glow::OP_CONNECT => now.iter().cloned().chain(ids.into_iter().filter(|i| !now.contains(i))).collect(),
                glow::OP_DISCONNECT => now.into_iter().filter(|i| !ids.contains(i)).collect(),
                _ => ids,
            };
            match self.src.post("/api/router", &json!({"out": c.target, "inputs": list})) {
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(e),
                None => return Err("no router".into()),
            }
        }
        self.reads.borrow_mut().clear();
        Ok(vec![self.router()])
    }

    /// Invokes the function at `path` for a consumer: an action, or an API block's Post(). Gives the result.
    ///
    /// Why: a consumer invokes functions. Errors: CONTROL off, no such function, a body that is not JSON.
    pub fn invoke(&self, path: &[u32], args: &[Value]) -> Result<Vec<Value>, String> {
        if !self.src.control() {
            return Err("CONTROL is off: the WBS Ember tree is read only".into());
        }
        let module = match path {
            [1, 2, m, _] | [1, 2, m, _, 5] => self.module(*m).ok_or("no such module")?,
            _ => return Err("no such function".into()),
        };
        let d = self.device(&module);
        let o = d.objs.get(&path[3]).filter(|o| Self::obj_clean(o)).ok_or("no such object")?;
        let answer = match (&o.kind, path.len()) {
            (ObjKind::Param(p), 4) if p.kind == PKind::Action => self.src.param_set(&p.path, &J::Null)?,
            (ObjKind::Endpoint { path: api, post: true, .. }, 5) => {
                let body = match args.first() {
                    Some(Value::Str(s)) if !s.trim().is_empty() => serde_json::from_str(s).map_err(|e| format!("body: {e}"))?,
                    _ => json!({}),
                };
                self.src.post(api, &body).ok_or("nobody answers")??
            }
            _ => return Err("no such function".into()),
        };
        self.reads.borrow_mut().clear();
        Ok(vec![Value::Str(text(answer))])
    }
}

/// Gives the modules as the tree wants them: sorted by name, without the unsaid word. Why: each source calls it.
pub fn sorted_clean(mut m: Vec<Module>) -> Vec<Module> {
    m.retain(|m| clean(&m.name));
    m.sort_by(|a, b| a.name.cmp(&b.name));
    m
}

/// True for true, a number ≠ 0, or "1" / "true" / "on" / "yes". Why: parameters give booleans in many forms.
fn wbs_truthy(v: &J) -> bool {
    match v {
        J::Bool(b) => *b,
        J::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        J::String(s) => matches!(s.trim().to_lowercase().as_str(), "1" | "true" | "on" | "yes"),
        _ => false,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A fake Tap: three modules (one left out), a router, flows, IS-05 pages, and a record of the writes.
    ///
    /// Why: the tests of the tree and the wire tests need a known source.
    pub struct Fake {
        pub control: bool,
        pub posts: Mutex<Vec<(String, J)>>,
        pub sets: Mutex<Vec<(String, J)>>,
        pub routes: Mutex<BTreeMap<u32, Vec<String>>>,
    }

    impl Fake {
        /// Gives a fake with CONTROL `control`. Why: the tests check both states.
        pub fn new(control: bool) -> Fake {
            Fake { control, posts: Mutex::new(Vec::new()), sets: Mutex::new(Vec::new()), routes: Mutex::new(BTreeMap::from([(1, vec!["wbs-flow-ref-tone".to_string()]), (2, vec![])])) }
        }
    }

    /// A fixed source. Why: the tests know each value.
    impl Source for Fake {
        fn modules(&self) -> Arc<Vec<Module>> {
            let m = |name: &str, eps: Vec<(String, bool, bool)>, params: Vec<Param>| Module {
                name: name.into(), uuid: format!("uuid-{name}"), serial: "s".into(), version: "1".into(), href: format!("ws://h:9014/x-nmos/ncp/v1.0/{name}"), endpoints: eps, params,
            };
            let all = vec![
                m("timer", vec![("/api/timer".into(), true, true)], vec![
                    Param::number("timer", "timer/a/level", "UDT-A · LEVEL", -20.0, 10.0, "dB", 0.5).read("/api/timer", "/level").write("/api/timer", r#"{"level": $v}"#),
                    Param::options("timer", "timer/a/mode", "UDT-A · MODE", &["UP", "DOWN", "CBC-MODE"]).read("/api/timer", "/mode").write("/api/timer", r#"{"mode": $v}"#),
                    Param::action("timer", "timer/a/start", "UDT-A · START").write("/api/timer", r#"{"start": true}"#),
                    Param::boolean("timer", "timer/cbc/thing", "CBC THING"),
                ]),
                m("cbc", vec![("/api/cbc".into(), true, false)], vec![]),
                m("anc", vec![("/api/anc".into(), true, false), ("/api/anc/cbc".into(), true, false)], vec![]),
            ];
            Arc::new(sorted_clean(all))
        }
        fn get(&self, path: &str, query: &str) -> Option<Result<J, String>> {
            Some(Ok(match path {
                "/api/router" => {
                    let r = self.routes.lock().unwrap();
                    json!({"outputs": r.iter().map(|(n, i)| json!({"out": n, "label": format!("ROUTER OUT {n}"), "inputs": i})).collect::<Vec<_>>()})
                }
                "/api/mxl" => json!({"flows": [{"flow_id": "wbs-flow-ref-tone", "label": "REF TONE"}, {"flow_id": "wbs-flow-cbc-set", "label": "x"}, {"flow_id": "wbs-flow-8ch-id", "label": "8CH ID"}, {"flow_id": "wbs-router-out-1"}]}),
                "/api/is05" => {
                    let page: u32 = query.trim_start_matches("receivers=").parse().unwrap_or(0);
                    json!({"receivers": {"pages": 2, "rows": if page == 0 { json!([{"id": "r1", "label": "INS CH 1", "active": false, "sender_id": null, "transport": "mxl"}]) } else { json!([{"id": "r2", "label": "RX 2", "active": {"x": 1}, "sender_id": "s9"}, {"id": "r3", "label": "CBC RX"}]) }}})
                }
                "/api/timer" => json!({"level": 1.5, "plugins": ["timer", "cbc"], "cbc": 1}),
                _ => return None,
            }))
        }
        fn post(&self, path: &str, body: &J) -> Option<Result<J, String>> {
            self.posts.lock().unwrap().push((path.into(), body.clone()));
            if path == "/api/router" {
                let n = body["out"].as_u64().unwrap() as u32;
                let i = body["inputs"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
                self.routes.lock().unwrap().insert(n, i);
            }
            Some(Ok(json!({"ok": true})))
        }
        fn param_value(&self, path: &str) -> J {
            match path {
                "timer/a/level" => json!(-3.0),
                "timer/a/mode" => json!("DOWN"),
                _ => J::Null,
            }
        }
        fn param_set(&self, path: &str, value: &J) -> Result<J, String> {
            self.sets.lock().unwrap().push((path.into(), value.clone()));
            Ok(json!({"ok": true}))
        }
        fn control(&self) -> bool {
            self.control
        }
        fn host(&self) -> String {
            "test-host".into()
        }
        fn port(&self) -> u16 {
            9000
        }
        fn source_number(&self, flow: &str) -> u32 {
            match flow {
                "wbs-flow-ref-tone" => 1,
                "wbs-flow-8ch-id" => 2,
                _ => 99,
            }
        }
    }

    /// Gives each element of the tree, walked as a consumer does. Why: the tests check the whole tree.
    pub fn walk(t: &Tree) -> Vec<Element> {
        let mut out = Vec::new();
        let mut todo = vec![Vec::new()];
        while let Some(p) = todo.pop() {
            for c in t.children(&p).unwrap_or_default() {
                if c.kind == Kind::Node {
                    todo.push(c.path.clone());
                }
                out.push(c);
            }
        }
        out
    }

    /// Checks the tree: the IS-12 devices, the parameters, an API block, the router, IS-05, and no unsaid word.
    #[test]
    fn the_tree_holds_the_is12_devices_and_the_connections_and_never_the_unsaid_word() {
        let f = Fake::new(false);
        let t = Tree::new(&f);
        assert_eq!(t.children(&[]).unwrap()[0].identifier.as_deref(), Some(TREE));
        let all = walk(&t);
        let bytes = glow::elements(&all);
        let lower = String::from_utf8_lossy(&bytes).to_lowercase();
        assert!(!lower.contains("cbc"), "the unsaid word went out");
        // The modules: anc, timer (sorted, without the module that is left out).
        let mods: Vec<String> = t.children(&[1, 2]).unwrap().iter().map(|e| e.identifier.clone().unwrap()).collect();
        assert_eq!(mods, ["anc", "timer"]);
        // The objects of timer by IS-12 oid: 2 DeviceManager, 3 ClassManager, 4 /api/timer, then the parameters.
        let timer = t.children(&[1, 2, 2]).unwrap();
        let ids: Vec<(u32, &str)> = timer.iter().map(|e| (e.number(), e.identifier.as_deref().unwrap())).collect();
        assert_eq!(ids, [(2, "DeviceManager"), (3, "ClassManager"), (4, "timer"), (5, "timer-a-level"), (6, "timer-a-mode"), (7, "timer-a-start")]);
        let level = &timer[3];
        assert_eq!((level.ptype, level.value.clone(), level.access), (Some(glow::T_REAL), Some(Value::Real(-3.0)), Some(glow::A_READ_WRITE)));
        let mode = &timer[4];
        assert_eq!(mode.enum_map, vec![("UP".to_string(), 0), ("DOWN".to_string(), 1)]);
        assert_eq!(mode.value, Some(Value::Int(1)));
        assert_eq!(timer[5].kind, Kind::Function);
        // The API block: path, methods, value (scrubbed), Post().
        let ep = t.children(&[1, 2, 2, 4]).unwrap();
        assert_eq!(ep.iter().map(|e| e.identifier.clone().unwrap()).collect::<Vec<_>>(), ["path", "methods", "value", "Post"]);
        assert_eq!(ep[2].value, Some(Value::Str(r#"{"level":1.5,"plugins":["timer"]}"#.into())));
        // The router matrix: 2 targets, 2 sources, OUT 1 ← source 1.
        let r = t.element(&[1, 3, 1]).unwrap();
        assert_eq!((r.targets.clone(), r.sources.clone()), (Some(vec![1, 2]), Some(vec![1, 2])));
        assert_eq!(r.connections[0], Connection { target: 1, sources: vec![1], operation: None, disposition: Some(0) });
        assert_eq!(t.children(&[1, 3, 2, 2]).unwrap()[1].value, Some(Value::Str("8CH ID".into())));
        // IS-05: both pages, without the receiver that is left out.
        let rx = t.children(&[1, 3, 3]).unwrap();
        assert_eq!(rx.len(), 2);
        assert_eq!(t.children(&[1, 3, 3, 2]).unwrap()[2].value, Some(Value::Bool(true)));
    }

    /// Checks that sets, invokes and connections occur only while CONTROL is on.
    #[test]
    fn writes_only_under_control() {
        let f = Fake::new(false);
        let t = Tree::new(&f);
        assert!(t.set(&[1, 2, 2, 5], &Value::Real(2.0)).is_err());
        assert!(t.invoke(&[1, 2, 2, 7], &[]).is_err());
        let f = Fake::new(true);
        let t = Tree::new(&f);
        t.set(&[1, 2, 2, 5], &Value::Real(2.0)).unwrap();
        t.set(&[1, 2, 2, 6], &Value::Int(0)).unwrap();
        assert_eq!(*f.sets.lock().unwrap(), vec![("timer/a/level".to_string(), json!(2.0)), ("timer/a/mode".to_string(), json!("UP"))]);
        assert!(t.set(&[1, 2, 2, 6], &Value::Int(2)).is_err());
        t.invoke(&[1, 2, 2, 7], &[]).unwrap();
        let r = t.invoke(&[1, 2, 2, 4, 5], &[Value::Str(r#"{"go": 1}"#.into())]).unwrap();
        assert_eq!(r, vec![Value::Str(r#"{"ok":true}"#.into())]);
        // Connect source 2 to OUT 2, then remove source 1 from OUT 1.
        let m = t.connect(&[1, 3, 1], &[Connection { target: 2, sources: vec![2], operation: Some(glow::OP_CONNECT), disposition: None }]).unwrap();
        assert_eq!(m[0].connections[1].sources, vec![2]);
        let m = t.connect(&[1, 3, 1], &[Connection { target: 1, sources: vec![1], operation: Some(glow::OP_DISCONNECT), disposition: None }]).unwrap();
        assert!(m[0].connections[0].sources.is_empty());
        assert!(t.connect(&[1, 3, 1], &[Connection { target: 1, sources: vec![7], operation: None, disposition: None }]).is_err());
    }
}
