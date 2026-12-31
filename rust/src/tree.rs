// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The WBS (Ward-Beck Systems) Ember tree: the Tap as one Ember+ tree, built when asked for, from what the Tap holds now.
//!
//! Why a separate file: the layout of the tree and its writes are one job, apart from the TCP (Transmission Control Protocol) side (provider.rs) and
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
//!     1.3.1     router            matrix nToN: targets 1 … 44 (the router outputs 1-12, the channel inserts
//!                                 1-24, the subgroup inserts 1-8), sources = the MXL (Media eXchange Layer) flows
//!                                 (numbered as first seen, kept for the Tap's run), connections = routes
//!     1.3.2     names             the matrix's labels: 1 targets, 2 sources (a string per number)
//!
//! No IS-05 branch: what other nodes' receivers take is not the Tap's own data, and a protocol does not serve another
//! protocol (user, 2026-12-17: "control protocols only pass on real data not data from others", "none contain
//! eachothers"; wbs_plugin::PROTOCOLS).
//!
//! Writes (a parameter's value, a matrix connection, a function) occur only while CONTROL is on (on by default; a saved choice wins).
//! Each write goes through the module's own POST. Nothing named for one broadcaster's set is in the tree (user,
//! 2026-12-12: "BE SURE to not use the name CBC in this transmitter and ember receiver"). Such a module, path, label
//! or value is left out (`clean`, `scrub`).

use crate::glow::{self, Connection, Contents, Element, FunctionContents, Kind, MatrixContents, NodeContents, ParameterContents, Value};
use serde_json::{json, Value as JsonValue};
use std::collections::BTreeMap;
use std::sync::Arc;
use wbs_nmos_model::model::{self as is12, Device as Is12Device, Kind as ObjectKind};
use wbs_plugin::params::{Kind as ParameterKind, Parameter};

/// The name of the tree. Why: the user asked for it (user, 2026-12-12: "just call it WBS Ember tree").
pub const TREE: &str = "WBS Ember tree";
/// The longest text value, in bytes. Why: a big API (Application Programming Interface) answer must not make a too big message.
const TEXT_MAXIMUM: usize = 8192;

/// The word that the tree must not carry, in any case. Why: the user asked for it (see the file comment).
const UNSAID: &str = "cbc";

/// True when `name` does not have the unsaid word. Why: each name and value is checked before it goes into the tree.
pub fn clean(name: &str) -> bool {
    !name.to_lowercase().contains(UNSAID)
}

/// Gives a JSON (JavaScript Object Notation) value without each key, string and entry that has the unsaid word.
///
/// Why: API answers go into the tree as text, and must be clean.
pub fn scrub(json_value: JsonValue) -> JsonValue {
    match json_value {
        JsonValue::String(text) if !clean(&text) => JsonValue::Null,
        JsonValue::Array(array) => JsonValue::Array(array.into_iter().filter(|item| item.as_str().is_none_or(clean)).map(scrub).collect()),
        JsonValue::Object(map) => JsonValue::Object(map.into_iter().filter(|(key, item)| clean(key) && item.as_str().is_none_or(clean)).map(|(key, item)| (key, scrub(item))).collect()),
        other => other,
    }
}

/// Gives a JSON value as clean text, cut at TEXT_MAXIMUM on a character boundary. Why: the tree's text values.
fn text(json_value: JsonValue) -> String {
    let text_value = match scrub(json_value) {
        JsonValue::String(string) => string,
        other => other.to_string(),
    };
    if text_value.len() > TEXT_MAXIMUM {
        let mut cut = TEXT_MAXIMUM;
        while !text_value.is_char_boundary(cut) {
            cut -= 1;
        }
        format!("{}…", &text_value[..cut])
    } else {
        text_value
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
    pub parameters: Vec<Parameter>,
}

/// What the tree asks of the Tap. Why: the live Tap (tap.rs) and the test fake both give it.
pub trait Source: Send + Sync {
    /// Gives the modules, sorted by name, without the unsaid word (shared, because the tree asks often).
    fn modules(&self) -> Arc<Vec<Module>>;
    /// Gives GET `path?query` (None: no such route).
    fn get(&self, path: &str, query: &str) -> Option<Result<JsonValue, String>>;
    /// Gives POST `path` with `body` (None: no such route).
    fn post(&self, path: &str, body: &JsonValue) -> Option<Result<JsonValue, String>>;
    /// Gives the value of an API block: a GET that never holds a consumer (a slow answer comes on a later ask).
    fn value_of(&self, path: &str) -> Option<Result<JsonValue, String>> {
        self.get(path, "")
    }
    /// Gives the value of a parameter.
    fn parameter_value(&self, path: &str) -> JsonValue;
    /// Sets a parameter (an action: fires it).
    fn parameter_set(&self, path: &str, value: &JsonValue) -> Result<JsonValue, String>;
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

/// Gives a read-only parameter with a value. Why: the identity values.
fn parameter(path: Vec<u32>, id: &str, value: Value) -> Element {
    let parameter_type = Some(match value.type_of() {
        0 => glow::TYPE_STRING,
        value_type => value_type,
    });
    Element::with_contents(path, id, Contents::Parameter(ParameterContents { parameter_type, value: Some(value), access: Some(glow::ACCESS_READ), ..ParameterContents::default() }))
}

/// Gives a read-only string parameter. Why: most fixed values of the tree are text.
fn string_parameter(path: Vec<u32>, id: &str, text: impl Into<String>) -> Element {
    let mut element = parameter(path, id, Value::Text(text.into()));
    if let Some(parameter) = element.parameter_to_change() {
        parameter.parameter_type = Some(glow::TYPE_STRING);
    }
    element
}

/// Gives an online node. Why: each branch of the tree.
fn node(path: Vec<u32>, id: &str, description: impl Into<String>) -> Element {
    Element::with_contents(path, id, Contents::Node(NodeContents { is_online: Some(true), ..NodeContents::default() })).described(description)
}

/// The tree of one consumer session, over a source, with its caches.
///
/// Why: a walk asks for the same devices and reads many times. The caches live as long as the session.
pub struct Tree<'a> {
    pub source: &'a dyn Source,
    /// The IS-12 device of each module, built once (its objects do not change; their values are read when asked).
    devices: std::cell::RefCell<BTreeMap<String, Arc<Is12Device>>>,
    /// The answers of the router, the flows and the IS-05 rack, kept for 1 s (a walk asks for them again and again).
    reads: std::cell::RefCell<BTreeMap<String, (std::time::Instant, Option<JsonValue>)>>,
}

impl<'a> Tree<'a> {
    /// Gives a tree over `source` with empty caches. Why: each consumer session has its own tree.
    pub fn new(source: &'a dyn Source) -> Tree<'a> {
        Tree { source, devices: Default::default(), reads: Default::default() }
    }

    /// Gives the modules on the tree (module number N is index N − 1). Why: the branch 1.2 numbers them so.
    fn modules(&self) -> Arc<Vec<Module>> {
        self.source.modules()
    }

    /// Gives module number `module_number` (1 …). Why: each path under 1.2 starts with it.
    fn module(&self, module_number: u32) -> Option<Module> {
        self.modules().get(module_number.checked_sub(1)? as usize).cloned()
    }

    /// Gives GET `path?query`, kept for 1 s. Why: the router, the flows and IS-05 are read many times in a walk.
    fn read(&self, path: &str, query: &str) -> Option<JsonValue> {
        let cache_key = format!("{path}?{query}");
        if let Some((read_at, cached)) = self.reads.borrow().get(&cache_key) {
            if read_at.elapsed() < std::time::Duration::from_secs(1) {
                return cached.clone();
            }
        }
        let answer = self.source.get(path, query).and_then(|result| result.ok());
        self.reads.borrow_mut().insert(cache_key, (std::time::Instant::now(), answer.clone()));
        answer
    }

    /// Gives the module's IS-12 device (built once): its objects by the oids that its IS-12 control gives them.
    ///
    /// Why: the tree must have the same oids as IS-12.
    fn device(&self, module: &Module) -> Arc<Is12Device> {
        if let Some(device) = self.devices.borrow().get(&module.name) {
            return device.clone();
        }
        let paths: Vec<(&str, bool, bool)> = module.endpoints.iter().map(|(path, get, post)| (path.as_str(), *get, *post)).collect();
        let mut device = Is12Device::new(&module.name, &module.uuid, &module.serial, &module.version, &paths);
        device.add_parameters(&module.parameters);
        let shared_device = Arc::new(device);
        self.devices.borrow_mut().insert(module.name.clone(), shared_device.clone());
        shared_device
    }

    /// True when an IS-12 object has no unsaid word in its role, description, path or label. Why: such objects are left out.
    fn object_clean(object: &is12::ModelObject) -> bool {
        clean(&object.role)
            && clean(&object.description)
            && match &object.kind {
                ObjectKind::Endpoint { path, .. } => clean(path),
                ObjectKind::Param(parameter) => clean(&parameter.path) && clean(&parameter.label),
                _ => true,
            }
    }

    /// Gives the element at `path` (without its children). Why: GetDirectory and the watch need single elements.
    pub fn element(&self, path: &[u32]) -> Option<Element> {
        if path.is_empty() {
            return None;
        }
        // One IS-12 object: make it alone (not its siblings, each with its value).
        if let [1, 2, module_number, oid] = path {
            let module = self.module(*module_number)?;
            let device = self.device(&module);
            let object = device.objects.get(oid).filter(|candidate| candidate.oid != 1 && Self::object_clean(candidate))?;
            return Some(self.object(&path[..3], &module, object));
        }
        let parent = &path[..path.len() - 1];
        self.children(parent)?.into_iter().find(|element| element.path == path)
    }

    /// Gives what GetDirectory on `path` answers: its children (for the root: the one node of the tree).
    ///
    /// Why: the provider answers each GetDirectory from it. None: no such path.
    pub fn children(&self, path: &[u32]) -> Option<Vec<Element>> {
        let child_path = |tail: &[u32]| [path, tail].concat();
        Some(match path {
            [] => vec![node(vec![1], TREE, format!("Ward-Beck Audio Tap on {}: its NMOS IS-12 devices and its connections", self.source.host()))],
            [1] => vec![
                node(child_path(&[1]), "identity", "This Tap"),
                node(child_path(&[2]), "NMOS-IS-12", "Every Tap module as its NMOS IS-12 device, its objects by oid"),
                node(child_path(&[3]), "connections", "The router's crosspoints"),
            ],
            [1, 1] => {
                let mut identity = vec![
                    string_parameter(child_path(&[1]), "product", "Ward-Beck Audio Tap"),
                    string_parameter(child_path(&[2]), "host", self.source.host()),
                    string_parameter(child_path(&[3]), "version", env!("CARGO_PKG_VERSION")),
                    parameter(child_path(&[4]), "port", Value::Integer(self.source.port() as i64)),
                    parameter(child_path(&[5]), "control", Value::Boolean(self.source.control())),
                ];
                identity[4].description = Some("Writes from consumers allowed (set on the Tap: POST /api/ember {\"control\": true})".into());
                identity
            }
            [1, 2] => self
                .modules()
                .iter()
                .enumerate()
                .map(|(index, module)| node(child_path(&[index as u32 + 1]), &module.name, format!("IS-12 device {} · {}", module.uuid, module.href)))
                .collect(),
            [1, 2, module_number] => {
                let module = self.module(*module_number)?;
                let device = self.device(&module);
                device.objects.values().filter(|object| object.oid != 1 && Self::object_clean(object)).map(|object| self.object(path, &module, object)).collect()
            }
            [1, 2, module_number, oid] => {
                let module = self.module(*module_number)?;
                let device = self.device(&module);
                let object = device.objects.get(oid).filter(|candidate| Self::object_clean(candidate))?;
                self.object_children(path, &module, &device, object)
            }
            [1, 3] => vec![self.router(), node(child_path(&[2]), "names", "The router's target and source names (its labels)")],
            [1, 3, 2] => vec![node(child_path(&[1]), "targets", "Router destinations"), node(child_path(&[2]), "sources", "Router sources (MXL flows)")],
            [1, 3, 2, 1] => self.router_outputs().into_iter().map(|(number, label, _)| string_parameter(child_path(&[number]), &format!("t{number}"), label)).collect(),
            [1, 3, 2, 2] => self.router_sources().into_iter().map(|(number, _, label)| string_parameter(child_path(&[number]), &format!("s{number}"), label)).collect(),
            _ => match self.element(path) {
                // A parameter, matrix or function has no children: the answer is the element itself.
                Some(element) if element.kind() != Kind::Node => Vec::new(),
                _ => return None,
            },
        })
    }

    /// Gives an IS-12 object as an element under the module's node. Why: branch 1.2.m.
    fn object(&self, module_path: &[u32], module: &Module, object: &is12::ModelObject) -> Element {
        let path = [module_path, &[object.oid]].concat();
        let description = format!("{} · oid {} · {}", is12::class_name(&object.class_id), object.oid, object.user_label.clone().unwrap_or_else(|| object.description.clone()));
        match &object.kind {
            ObjectKind::Param(parameter) => self.parameter_element(path, &object.role, parameter).described(description),
            _ => {
                let _ = module;
                node(path, &object.role, description)
            }
        }
    }

    /// Gives an IS-12 parameter as a Glow parameter (or a function for an action), with its range, step and unit.
    ///
    /// Why: a consumer shows and sets each parameter in its type.
    fn parameter_element(&self, path: Vec<u32>, role: &str, parameter: &Parameter) -> Element {
        let raw = self.source.parameter_value(&parameter.path);
        let access = Some(if parameter.set.is_some() { glow::ACCESS_READ_WRITE } else { glow::ACCESS_READ });
        let mut contents = ParameterContents { access, ..ParameterContents::default() };
        match &parameter.kind {
            ParameterKind::Bool => {
                contents.parameter_type = Some(glow::TYPE_BOOLEAN);
                contents.value = Some(Value::Boolean(wbs_truthy(&raw)));
            }
            ParameterKind::Number { min: minimum, max: maximum, unit, step } => {
                contents.parameter_type = Some(glow::TYPE_REAL);
                contents.value = Some(Value::Real(raw.as_f64().unwrap_or(*minimum)));
                contents.minimum = Some(Value::Real(*minimum));
                contents.maximum = Some(Value::Real(*maximum));
                contents.step = Some(Value::Real(*step));
                if !unit.is_empty() {
                    contents.format = Some(format!("%.2f {unit}"));
                }
            }
            ParameterKind::Enum(all_options) => {
                let options: Vec<&String> = all_options.iter().filter(|option| clean(option)).collect();
                contents.parameter_type = Some(glow::TYPE_ENUM);
                let now = raw.as_str().map(String::from).unwrap_or_else(|| raw.to_string());
                contents.value = Some(Value::Integer(options.iter().position(|option| **option == now).unwrap_or(0) as i64));
                contents.enum_map = options.iter().enumerate().map(|(index, option)| (option.to_string(), index as i64)).collect();
                contents.enumeration = Some(options.iter().map(|option| option.as_str()).collect::<Vec<_>>().join("\n"));
                contents.minimum = Some(Value::Integer(0));
                contents.maximum = Some(Value::Integer(options.len().saturating_sub(1) as i64));
            }
            ParameterKind::Text => {
                contents.parameter_type = Some(glow::TYPE_STRING);
                contents.value = Some(Value::Text(text(raw)));
            }
            ParameterKind::Action => {
                let function = FunctionContents { arguments: Some(Vec::new()), result: Some(vec![(glow::TYPE_STRING, "answer".into())]) };
                return Element::with_contents(path, role, Contents::Function(function));
            }
        }
        Element::with_contents(path, role, Contents::Parameter(contents))
    }

    /// Gives the children of an IS-12 object: the DeviceManager fields, the classes, or an API block's fields.
    ///
    /// Why: branch 1.2.m.o.
    fn object_children(&self, path: &[u32], module: &Module, device: &Is12Device, object: &is12::ModelObject) -> Vec<Element> {
        let child_path = |number: u32| [path, &[number]].concat();
        match &object.kind {
            ObjectKind::DeviceManager => vec![
                string_parameter(child_path(1), "module", module.name.clone()),
                string_parameter(child_path(2), "uuid", module.uuid.clone()),
                string_parameter(child_path(3), "serial", module.serial.clone()),
                string_parameter(child_path(4), "version", module.version.clone()),
                string_parameter(child_path(5), "href", module.href.clone()),
                string_parameter(child_path(6), "ncVersion", is12::NC_VERSION),
            ],
            ObjectKind::ClassManager => {
                let mut classes: Vec<Vec<i64>> = device.objects.values().filter(|object| Self::object_clean(object)).map(|object| object.class_id.clone()).collect();
                classes.sort();
                classes.dedup();
                classes
                    .iter()
                    .enumerate()
                    .map(|(index, class_identifier)| string_parameter(child_path(index as u32 + 1), &is12::class_name(class_identifier), class_identifier.iter().map(|part| part.to_string()).collect::<Vec<_>>().join(".")))
                    .collect()
            }
            ObjectKind::Endpoint { path: endpoint_path, get, post } => {
                let methods = match (get, post) {
                    (true, true) => "GET, POST",
                    (true, false) => "GET",
                    (false, true) => "POST",
                    _ => "",
                };
                let mut fields = vec![string_parameter(child_path(1), "path", endpoint_path.clone()), string_parameter(child_path(2), "methods", methods)];
                if *get {
                    let value_text = match self.source.value_of(endpoint_path) {
                        Some(Ok(answer)) => text(answer),
                        Some(Err(error)) => format!("error: {}", text(JsonValue::String(error))),
                        None => String::new(),
                    };
                    fields.push(string_parameter(child_path(3), "value", value_text).described("What GET answers now (JSON text)"));
                }
                if *post {
                    let function = FunctionContents { arguments: Some(vec![(glow::TYPE_STRING, "body".into())]), result: Some(vec![(glow::TYPE_STRING, "answer".into())]) };
                    fields.push(Element::with_contents(child_path(5), "Post", Contents::Function(function)).described(format!("POST a JSON body to {endpoint_path} (CONTROL on)")));
                }
                fields
            }
            _ => Vec::new(),
        }
    }

    /// Gives the router's destinations: (number, name, flows routed). Why: the matrix targets and connections.
    fn router_outputs(&self) -> Vec<(u32, String, Vec<String>)> {
        let Some(router) = self.read("/api/router", "") else { return Vec::new() };
        router["outputs"]
            .as_array()
            .map(|outputs| {
                outputs.iter()
                    .filter_map(|output| {
                        let number = output["out"].as_u64()? as u32;
                        let label = output["label"].as_str().filter(|label_text| clean(label_text)).unwrap_or("").to_string();
                        let inputs = output["inputs"].as_array().map(|inputs_array| inputs_array.iter().filter_map(|flow| flow.as_str().filter(|flow_text| clean(flow_text)).map(String::from)).collect()).unwrap_or_default();
                        Some((number, label, inputs))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Gives the router's sources: each MXL flow that can feed it, (number, flow id, name). Why: the matrix sources.
    fn router_sources(&self) -> Vec<(u32, String, String)> {
        let mut flows: BTreeMap<String, String> = BTreeMap::new();
        if let Some(mxl_answer) = self.read("/api/mxl", "") {
            let mut add = |flow: &JsonValue| {
                if let Some(id) = flow["flow_id"].as_str().filter(|id| !id.starts_with("wbs-router-") && clean(id)) {
                    let label = flow["label"].as_str().filter(|label_text| clean(label_text)).unwrap_or(id);
                    flows.insert(id.to_string(), label.to_string());
                }
            };
            mxl_answer["flows"].as_array().into_iter().flatten().for_each(&mut add);
            if let Some(domains) = mxl_answer["domains"].as_object() {
                domains.values().filter_map(|domain| domain["flows"].as_array()).flatten().for_each(&mut add);
            }
        }
        // A flow routed now is a source, also when the list does not have it.
        for (_, _, inputs) in self.router_outputs() {
            for flow in inputs {
                flows.entry(flow.clone()).or_insert(flow);
            }
        }
        let mut sources: Vec<(u32, String, String)> = flows.into_iter().map(|(id, label)| (self.source.source_number(&id), id, label)).collect();
        sources.sort();
        sources
    }

    /// Gives the router as an nToN matrix. Why: branch 1.3.1, the user asked for the connections.
    fn router(&self) -> Element {
        let outputs = self.router_outputs();
        let sources = self.router_sources();
        let number_of_flow: BTreeMap<&str, u32> = sources.iter().map(|(number, id, _)| (id.as_str(), *number)).collect();
        let matrix = MatrixContents {
            matrix_type: Some(glow::MANY_TO_MANY),
            addressing_mode: Some(1), // Non-linear: the sources are numbered in the order first seen.
            target_count: Some(outputs.len() as i64),
            source_count: Some(sources.len() as i64),
            labels: vec![(vec![1, 3, 2], "names".into())],
            targets: Some(outputs.iter().map(|output| output.0).collect()),
            sources: Some(sources.iter().map(|source| source.0).collect()),
            connections: outputs
                .iter()
                .map(|(target, _, inputs)| Connection { target: *target, sources: inputs.iter().filter_map(|flow| number_of_flow.get(flow.as_str()).copied()).collect(), operation: None, disposition: Some(0) })
                .collect(),
            ..MatrixContents::default()
        };
        Element::with_contents(vec![1, 3, 1], "router", Contents::Matrix(matrix)).described("The Tap's router: each destination the sum of the flows routed to it")
    }

    // ---- writes ----

    /// Sets the parameter at `path` to `value` for a consumer. Gives the changed element.
    ///
    /// Why: a consumer writes parameters. Errors: CONTROL off, not a parameter, an enum index out of range.
    pub fn set(&self, path: &[u32], value: &Value) -> Wrote {
        if !self.source.control() {
            return Err("CONTROL is off: the WBS Ember tree is read only".into());
        }
        let [1, 2, module_number, oid] = path else { return Err("read only".into()) };
        let module = self.module(*module_number).ok_or("no such module")?;
        let device = self.device(&module);
        let object = device.objects.get(oid).filter(|candidate| Self::object_clean(candidate)).ok_or("no such object")?;
        let ObjectKind::Param(parameter) = &object.kind else { return Err("not a parameter".into()) };
        let json_value = match (&parameter.kind, value) {
            (ParameterKind::Enum(all_options), Value::Integer(index)) => {
                let options: Vec<&String> = all_options.iter().filter(|option| clean(option)).collect();
                json!(options.get(*index as usize).ok_or("enum index out of range")?)
            }
            (_, other_value) => other_value.json(),
        };
        self.source.parameter_set(&parameter.path, &json_value)?;
        self.reads.borrow_mut().clear();
        Ok(vec![self.element(path).ok_or("gone")?])
    }

    /// Gives the path of the hold-to-talk key (a momentary parameter) at `path`, or None.
    ///
    /// Why: the provider releases such a key when the connection that holds it closes.
    pub fn momentary_key(&self, path: &[u32]) -> Option<String> {
        let [1, 2, module_number, oid] = path else { return None };
        let module = self.module(*module_number)?;
        let device = self.device(&module);
        let object = device.objects.get(oid).filter(|candidate| Self::object_clean(candidate))?;
        let ObjectKind::Param(parameter) = &object.kind else { return None };
        parameter.momentary.then(|| parameter.path.clone())
    }

    /// Releases the momentary key `key` at `path`. It gives the element as it is after. CONTROL is not asked.
    ///
    /// Why: a key that a consumer holds must close also when CONTROL went off while it was held.
    pub fn release(&self, key: &str, path: &[u32]) -> Wrote {
        self.source.parameter_set(key, &json!(false))?;
        self.reads.borrow_mut().clear();
        Ok(vec![self.element(path).ok_or("gone")?])
    }

    /// Changes the router's connections for a consumer (absolute, connect, disconnect). Gives the new matrix.
    ///
    /// Why: a consumer changes crosspoints. Errors: CONTROL off, an unknown target or source.
    pub fn connect(&self, path: &[u32], connections: &[Connection]) -> Wrote {
        if path != [1, 3, 1] {
            return Err("not a matrix".into());
        }
        if !self.source.control() {
            return Err("CONTROL is off: the WBS Ember tree is read only".into());
        }
        let flows: BTreeMap<u32, String> = self.router_sources().into_iter().map(|(number, id, _)| (number, id)).collect();
        let outputs = self.router_outputs();
        for connection in connections {
            let ids: Vec<String> = connection.sources.iter().filter_map(|number| flows.get(number).cloned()).collect();
            if ids.len() != connection.sources.len() {
                return Err(format!("target {}: unknown source", connection.target));
            }
            let now: Vec<String> = outputs.iter().find(|output| output.0 == connection.target).ok_or(format!("no target {}", connection.target))?.2.clone();
            let list: Vec<String> = match connection.operation.unwrap_or(glow::OPERATION_ABSOLUTE) {
                glow::OPERATION_CONNECT => now.iter().cloned().chain(ids.into_iter().filter(|flow| !now.contains(flow))).collect(),
                glow::OPERATION_DISCONNECT => now.into_iter().filter(|flow| !ids.contains(flow)).collect(),
                _ => ids,
            };
            match self.source.post("/api/router", &json!({"out": connection.target, "inputs": list})) {
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(error),
                None => return Err("no router".into()),
            }
        }
        self.reads.borrow_mut().clear();
        Ok(vec![self.router()])
    }

    /// Invokes the function at `path` for a consumer: an action, or an API block's Post(). Gives the result.
    ///
    /// Why: a consumer invokes functions. Errors: CONTROL off, no such function, a body that is not JSON.
    pub fn invoke(&self, path: &[u32], arguments: &[Value]) -> Result<Vec<Value>, String> {
        if !self.source.control() {
            return Err("CONTROL is off: the WBS Ember tree is read only".into());
        }
        let module = match path {
            [1, 2, module_number, _] | [1, 2, module_number, _, 5] => self.module(*module_number).ok_or("no such module")?,
            _ => return Err("no such function".into()),
        };
        let device = self.device(&module);
        let object = device.objects.get(&path[3]).filter(|candidate| Self::object_clean(candidate)).ok_or("no such object")?;
        let answer = match (&object.kind, path.len()) {
            (ObjectKind::Param(parameter), 4) if parameter.kind == ParameterKind::Action => self.source.parameter_set(&parameter.path, &JsonValue::Null)?,
            (ObjectKind::Endpoint { path: endpoint_path, post: true, .. }, 5) => {
                let body = match arguments.first() {
                    Some(Value::Text(body_text)) if !body_text.trim().is_empty() => serde_json::from_str(body_text).map_err(|parse_error| format!("body: {parse_error}"))?,
                    _ => json!({}),
                };
                self.source.post(endpoint_path, &body).ok_or("nobody answers")??
            }
            _ => return Err("no such function".into()),
        };
        self.reads.borrow_mut().clear();
        Ok(vec![Value::Text(text(answer))])
    }
}

/// Gives the modules as the tree wants them: sorted by name, without the unsaid word. Why: each source calls it.
pub fn sorted_clean(mut modules: Vec<Module>) -> Vec<Module> {
    modules.retain(|module| clean(&module.name));
    modules.sort_by(|first, second| first.name.cmp(&second.name));
    modules
}

/// True for true, a number ≠ 0, or "1" / "true" / "on" / "yes". Why: parameters give booleans in many forms.
fn wbs_truthy(json_value: &JsonValue) -> bool {
    match json_value {
        JsonValue::Bool(flag) => *flag,
        JsonValue::Number(number) => number.as_f64().is_some_and(|number_value| number_value != 0.0),
        JsonValue::String(text) => matches!(text.trim().to_lowercase().as_str(), "1" | "true" | "on" | "yes"),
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
        pub posts: Mutex<Vec<(String, JsonValue)>>,
        pub sets: Mutex<Vec<(String, JsonValue)>>,
        pub routes: Mutex<BTreeMap<u32, Vec<String>>>,
        /// True adds the module "zcoms" (sorted last): a hold-to-talk key at 1.2.3.4 and a latched key at 1.2.3.5.
        pub talk: bool,
    }

    impl Fake {
        /// Gives a fake with CONTROL `control`. Why: the tests check both states.
        pub fn new(control: bool) -> Fake {
            Fake { control, posts: Mutex::new(Vec::new()), sets: Mutex::new(Vec::new()), routes: Mutex::new(BTreeMap::from([(1, vec!["wbs-flow-ref-tone".to_string()]), (2, vec![])])), talk: false }
        }
    }

    /// A fixed source. Why: the tests know each value.
    impl Source for Fake {
        fn modules(&self) -> Arc<Vec<Module>> {
            let module_of = |name: &str, endpoints: Vec<(String, bool, bool)>, parameters: Vec<Parameter>| Module {
                name: name.into(), uuid: format!("uuid-{name}"), serial: "s".into(), version: "1".into(), href: format!("ws://h:9014/x-nmos/ncp/v1.0/{name}"), endpoints, parameters,
            };
            let mut all = vec![
                module_of("timer", vec![("/api/timer".into(), true, true)], vec![
                    Parameter::number("timer", "timer/a/level", "UDT-A · LEVEL", -20.0, 10.0, "dB", 0.5).read("/api/timer", "/level").write("/api/timer", r#"{"level": $v}"#),
                    Parameter::options("timer", "timer/a/mode", "UDT-A · MODE", &["UP", "DOWN", "CBC-MODE"]).read("/api/timer", "/mode").write("/api/timer", r#"{"mode": $v}"#),
                    Parameter::action("timer", "timer/a/start", "UDT-A · START").write("/api/timer", r#"{"start": true}"#),
                    Parameter::boolean("timer", "timer/cbc/thing", "CBC THING"),
                ]),
                module_of("cbc", vec![("/api/cbc".into(), true, false)], vec![]),
                module_of("anc", vec![("/api/anc".into(), true, false), ("/api/anc/cbc".into(), true, false)], vec![]),
            ];
            if self.talk {
                all.push(module_of("zcoms", vec![], vec![
                    Parameter::boolean("zcoms", "zcoms/talkback", "TALKBACK").write("/api/zcoms", r#"{"talkback": $v}"#).momentary(),
                    Parameter::boolean("zcoms", "zcoms/mic", "MIC ON").write("/api/zcoms", r#"{"mic": $v}"#),
                ]));
            }
            Arc::new(sorted_clean(all))
        }
        fn get(&self, path: &str, query: &str) -> Option<Result<JsonValue, String>> {
            Some(Ok(match path {
                "/api/router" => {
                    let routes = self.routes.lock().unwrap();
                    json!({"outputs": routes.iter().map(|(number, inputs)| json!({"out": number, "label": format!("ROUTER OUT {number}"), "inputs": inputs})).collect::<Vec<_>>()})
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
        fn post(&self, path: &str, body: &JsonValue) -> Option<Result<JsonValue, String>> {
            self.posts.lock().unwrap().push((path.into(), body.clone()));
            if path == "/api/router" {
                let output_number = body["out"].as_u64().unwrap() as u32;
                let inputs = body["inputs"].as_array().unwrap().iter().map(|input| input.as_str().unwrap().to_string()).collect();
                self.routes.lock().unwrap().insert(output_number, inputs);
            }
            Some(Ok(json!({"ok": true})))
        }
        fn parameter_value(&self, path: &str) -> JsonValue {
            match path {
                "timer/a/level" => json!(-3.0),
                "timer/a/mode" => json!("DOWN"),
                _ => JsonValue::Null,
            }
        }
        fn parameter_set(&self, path: &str, value: &JsonValue) -> Result<JsonValue, String> {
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
    pub fn walk(tree: &Tree) -> Vec<Element> {
        let mut out = Vec::new();
        let mut todo = vec![Vec::new()];
        while let Some(path) = todo.pop() {
            for child in tree.children(&path).unwrap_or_default() {
                if child.kind() == Kind::Node {
                    todo.push(child.path.clone());
                }
                out.push(child);
            }
        }
        out
    }

    /// Checks the tree: the IS-12 devices, the parameters, an API block, the router, IS-05, and no unsaid word.
    #[test]
    fn the_tree_holds_the_is12_devices_and_the_connections_and_never_the_unsaid_word() {
        let fake = Fake::new(false);
        let tree = Tree::new(&fake);
        assert_eq!(tree.children(&[]).unwrap()[0].identifier.as_deref(), Some(TREE));
        let all = walk(&tree);
        let bytes = glow::elements(&all);
        let lower = String::from_utf8_lossy(&bytes).to_lowercase();
        assert!(!lower.contains("cbc"), "the unsaid word went out");
        // The modules: anc, timer (sorted, without the module that is left out).
        let modules: Vec<String> = tree.children(&[1, 2]).unwrap().iter().map(|element| element.identifier.clone().unwrap()).collect();
        assert_eq!(modules, ["anc", "timer"]);
        // The objects of timer by IS-12 oid: 2 DeviceManager, 3 ClassManager, 4 /api/timer, then the parameters.
        let timer = tree.children(&[1, 2, 2]).unwrap();
        let ids: Vec<(u32, &str)> = timer.iter().map(|element| (element.number(), element.identifier.as_deref().unwrap())).collect();
        assert_eq!(ids, [(2, "DeviceManager"), (3, "ClassManager"), (4, "timer"), (5, "timer-a-level"), (6, "timer-a-mode"), (7, "timer-a-start")]);
        let level = &timer[3];
        let level = level.parameter().unwrap();
        assert_eq!((level.parameter_type, level.value.clone(), level.access), (Some(glow::TYPE_REAL), Some(Value::Real(-3.0)), Some(glow::ACCESS_READ_WRITE)));
        let mode = &timer[4];
        assert_eq!(mode.parameter().unwrap().enum_map, vec![("UP".to_string(), 0), ("DOWN".to_string(), 1)]);
        assert_eq!(mode.parameter().unwrap().value, Some(Value::Integer(1)));
        assert_eq!(timer[5].kind(), Kind::Function);
        // The API block: path, methods, value (scrubbed), Post().
        let endpoint_children = tree.children(&[1, 2, 2, 4]).unwrap();
        assert_eq!(endpoint_children.iter().map(|element| element.identifier.clone().unwrap()).collect::<Vec<_>>(), ["path", "methods", "value", "Post"]);
        assert_eq!(endpoint_children[2].parameter().unwrap().value, Some(Value::Text(r#"{"level":1.5,"plugins":["timer"]}"#.into())));
        // The router matrix: 2 targets, 2 sources, OUT 1 ← source 1.
        let router = tree.element(&[1, 3, 1]).unwrap();
        assert_eq!((router.matrix().unwrap().targets.clone(), router.matrix().unwrap().sources.clone()), (Some(vec![1, 2]), Some(vec![1, 2])));
        assert_eq!(router.matrix().unwrap().connections[0], Connection { target: 1, sources: vec![1], operation: None, disposition: Some(0) });
        assert_eq!(tree.children(&[1, 3, 2, 2]).unwrap()[1].parameter().unwrap().value, Some(Value::Text("8CH ID".into())));
        // No IS-05 branch: other nodes' receivers are not the Tap's data.
        assert_eq!(tree.children(&[1, 3]).unwrap().len(), 2);
        assert!(tree.children(&[1, 3, 3]).is_none_or(|children| children.is_empty()));
    }

    /// Checks that sets, invokes and connections occur only while CONTROL is on.
    #[test]
    fn writes_only_under_control() {
        let fake = Fake::new(false);
        let tree = Tree::new(&fake);
        assert!(tree.set(&[1, 2, 2, 5], &Value::Real(2.0)).is_err());
        assert!(tree.invoke(&[1, 2, 2, 7], &[]).is_err());
        let fake = Fake::new(true);
        let tree = Tree::new(&fake);
        tree.set(&[1, 2, 2, 5], &Value::Real(2.0)).unwrap();
        tree.set(&[1, 2, 2, 6], &Value::Integer(0)).unwrap();
        assert_eq!(*fake.sets.lock().unwrap(), vec![("timer/a/level".to_string(), json!(2.0)), ("timer/a/mode".to_string(), json!("UP"))]);
        assert!(tree.set(&[1, 2, 2, 6], &Value::Integer(2)).is_err());
        tree.invoke(&[1, 2, 2, 7], &[]).unwrap();
        let result = tree.invoke(&[1, 2, 2, 4, 5], &[Value::Text(r#"{"go": 1}"#.into())]).unwrap();
        assert_eq!(result, vec![Value::Text(r#"{"ok":true}"#.into())]);
        // Connect source 2 to OUT 2, then remove source 1 from OUT 1.
        let matrices = tree.connect(&[1, 3, 1], &[Connection { target: 2, sources: vec![2], operation: Some(glow::OPERATION_CONNECT), disposition: None }]).unwrap();
        assert_eq!(matrices[0].matrix().unwrap().connections[1].sources, vec![2]);
        let matrices = tree.connect(&[1, 3, 1], &[Connection { target: 1, sources: vec![1], operation: Some(glow::OPERATION_DISCONNECT), disposition: None }]).unwrap();
        assert!(matrices[0].matrix().unwrap().connections[0].sources.is_empty());
        assert!(tree.connect(&[1, 3, 1], &[Connection { target: 1, sources: vec![7], operation: None, disposition: None }]).is_err());
    }
}
