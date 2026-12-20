// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Glow, the Ember+ DTD (2.50): nodes, parameters, matrices (targets, sources, connections, labels), functions
//! (invocations and their results) and commands (GetDirectory, Subscribe, Unsubscribe, Invoke), written as BER and
//! read back. The reader takes both forms that a provider can use: the nested form (numbers under their parents) and
//! the qualified form (each element by its whole path). Each element read comes out with its whole path.
//!
//! Why a separate file: the Glow codec is one job, between BER (ber.rs) and the tree (tree.rs). The provider, the
//! connection (conn.rs), the tree and the tester use it.

use crate::ber::{self, Tlv, APPLICATION, UNIVERSAL};
use serde_json::{json, Value as J};

// The APPLICATION tags of the Glow types.
/// The APPLICATION tag of a root.
pub const ROOT: u32 = 0;
/// The APPLICATION tag of a parameter.
pub const PARAMETER: u32 = 1;
/// The APPLICATION tag of a command.
pub const COMMAND: u32 = 2;
/// The APPLICATION tag of a node.
pub const NODE: u32 = 3;
/// The APPLICATION tag of an element collection.
pub const ELEMENT_COLLECTION: u32 = 4;
/// The APPLICATION tag of a string integer pair.
pub const STRING_INTEGER_PAIR: u32 = 7;
/// The APPLICATION tag of a string integer collection.
pub const STRING_INTEGER_COLLECTION: u32 = 8;
/// The APPLICATION tag of a qualified parameter.
pub const QUALIFIED_PARAMETER: u32 = 9;
/// The APPLICATION tag of a qualified node.
pub const QUALIFIED_NODE: u32 = 10;
/// The APPLICATION tag of a root element collection.
pub const ROOT_ELEMENT_COLLECTION: u32 = 11;
/// The APPLICATION tag of a matrix.
pub const MATRIX: u32 = 13;
/// The APPLICATION tag of a target.
pub const TARGET: u32 = 14;
/// The APPLICATION tag of a source.
pub const SOURCE: u32 = 15;
/// The APPLICATION tag of a connection.
pub const CONNECTION: u32 = 16;
/// The APPLICATION tag of a qualified matrix.
pub const QUALIFIED_MATRIX: u32 = 17;
/// The APPLICATION tag of a label.
pub const LABEL: u32 = 18;
/// The APPLICATION tag of a function.
pub const FUNCTION: u32 = 19;
/// The APPLICATION tag of a qualified function.
pub const QUALIFIED_FUNCTION: u32 = 20;
/// The APPLICATION tag of a tuple item.
pub const TUPLE_ITEM: u32 = 21;
/// The APPLICATION tag of an invocation.
pub const INVOCATION: u32 = 22;
/// The APPLICATION tag of an invocation result.
pub const INVOCATION_RESULT: u32 = 23;

// The command numbers.
/// The command subscribe.
pub const SUBSCRIBE: i64 = 30;
/// The command unsubscribe.
pub const UNSUBSCRIBE: i64 = 31;
/// The command get directory.
pub const GET_DIRECTORY: i64 = 32;
/// The command invoke.
pub const INVOKE: i64 = 33;

// The parameter types.
/// The parameter type integer.
pub const T_INTEGER: i64 = 1;
/// The parameter type real.
pub const T_REAL: i64 = 2;
/// The parameter type string.
pub const T_STRING: i64 = 3;
/// The parameter type boolean.
pub const T_BOOLEAN: i64 = 4;
/// The parameter type trigger.
pub const T_TRIGGER: i64 = 5;
/// The parameter type enum.
pub const T_ENUM: i64 = 6;
/// The parameter type octets.
pub const T_OCTETS: i64 = 7;

// The access values.
/// The access read.
pub const A_READ: i64 = 1;
/// The access write.
pub const A_WRITE: i64 = 2;
/// The access read write.
pub const A_READ_WRITE: i64 = 3;

// The matrix types and the connection operations.
/// The matrix type one to n.
pub const ONE_TO_N: i64 = 0;
/// The matrix type one to one.
pub const ONE_TO_ONE: i64 = 1;
/// The matrix type n to n.
pub const N_TO_N: i64 = 2;
/// The connection operation absolute.
pub const OP_ABSOLUTE: i64 = 0;
/// The connection operation connect.
pub const OP_CONNECT: i64 = 1;
/// The connection operation disconnect.
pub const OP_DISCONNECT: i64 = 2;

/// The value of a parameter (or an argument). Why: Glow carries these value types.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i64),
    Real(f64),
    Str(String),
    Bool(bool),
    Octets(Vec<u8>),
    Null,
}

impl Value {
    /// Gives the value as a BER TLV. Why: each value goes out so.
    pub fn tlv(&self) -> Tlv {
        match self {
            Value::Int(v) => Tlv::integer(*v),
            Value::Real(v) => Tlv::real(*v),
            Value::Str(s) => Tlv::utf8(s),
            Value::Bool(b) => Tlv::boolean(*b),
            Value::Octets(b) => Tlv::octets(b),
            Value::Null => Tlv::null(),
        }
    }
    /// Reads a value from a UNIVERSAL TLV (None for other types). Why: each value read from a message.
    pub fn of(t: &Tlv) -> Option<Value> {
        if t.class != UNIVERSAL {
            return None;
        }
        Some(match t.tag {
            ber::INTEGER => Value::Int(t.as_integer()?),
            ber::REAL => Value::Real(ber::real_of(t.bytes())?),
            ber::UTF8 => Value::Str(t.as_text()?),
            ber::BOOLEAN => Value::Bool(t.as_boolean()?),
            ber::OCTET_STRING => Value::Octets(t.bytes().to_vec()),
            ber::NULL => Value::Null,
            _ => return None,
        })
    }
    /// Gives the value as JSON (octets as hex, a non-finite real as text). Why: the API sends values as JSON.
    pub fn json(&self) -> J {
        match self {
            Value::Int(v) => json!(v),
            Value::Real(v) if v.is_finite() => json!(v),
            Value::Real(v) => json!(v.to_string()),
            Value::Str(s) => json!(s),
            Value::Bool(b) => json!(b),
            Value::Octets(b) => json!(b.iter().map(|x| format!("{x:02x}")).collect::<String>()),
            Value::Null => J::Null,
        }
    }
    /// Gives a JSON value in the parameter's type (None when it does not fit). Why: the face sends JSON values.
    pub fn from_json(v: &J, ptype: Option<i64>) -> Option<Value> {
        Some(match (ptype, v) {
            (_, J::Null) => Value::Null,
            (Some(T_BOOLEAN), J::Bool(b)) => Value::Bool(*b),
            (Some(T_BOOLEAN), J::String(s)) => Value::Bool(matches!(s.trim().to_lowercase().as_str(), "1" | "true" | "on" | "yes")),
            (Some(T_BOOLEAN), J::Number(n)) => Value::Bool(n.as_f64()? != 0.0),
            (Some(T_INTEGER | T_ENUM), J::Number(n)) => Value::Int(n.as_i64().or_else(|| n.as_f64().map(|f| f.round() as i64))?),
            (Some(T_INTEGER | T_ENUM), J::String(s)) => Value::Int(s.trim().parse().ok()?),
            (Some(T_REAL), J::Number(n)) => Value::Real(n.as_f64()?),
            (Some(T_REAL), J::String(s)) => Value::Real(s.trim().parse().ok()?),
            (Some(T_STRING), J::String(s)) => Value::Str(s.clone()),
            (Some(T_STRING), other) => Value::Str(other.to_string()),
            (_, J::Bool(b)) => Value::Bool(*b),
            (_, J::Number(n)) => n.as_i64().map(Value::Int).or_else(|| n.as_f64().map(Value::Real))?,
            (_, J::String(s)) => Value::Str(s.clone()),
            _ => return None,
        })
    }
    /// Gives the Glow type of the value (0 for Null). Why: a parameter with no type gets its value's type.
    pub fn type_of(&self) -> i64 {
        match self {
            Value::Int(_) => T_INTEGER,
            Value::Real(_) => T_REAL,
            Value::Str(_) => T_STRING,
            Value::Bool(_) => T_BOOLEAN,
            Value::Octets(_) => T_OCTETS,
            Value::Null => 0,
        }
    }
}

/// The kind of an element. Why: each kind has its own fields and tags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Node,
    Parameter,
    Matrix,
    Function,
}

impl Kind {
    /// Gives the name of the kind ("node" …). Why: the API names the kind of each element.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Node => "node",
            Kind::Parameter => "parameter",
            Kind::Matrix => "matrix",
            Kind::Function => "function",
        }
    }
}

/// One matrix connection: a target, its sources, the operation and the disposition.
///
/// Why: the router matrix sends and takes its crosspoints so.
#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    pub target: u32,
    pub sources: Vec<u32>,
    pub operation: Option<i64>,
    pub disposition: Option<i64>,
}

/// One element: all the fields that a kind can carry (the others stay None).
///
/// Why: one type for each kind keeps the tree, the reader and the writer simple.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub kind: Kind,
    pub path: Vec<u32>,
    pub identifier: Option<String>,
    pub description: Option<String>,
    pub is_online: Option<bool>,
    // Parameter fields.
    pub value: Option<Value>,
    pub minimum: Option<Value>,
    pub maximum: Option<Value>,
    pub access: Option<i64>,
    pub format: Option<String>,
    pub enumeration: Option<String>,
    pub step: Option<Value>,
    pub ptype: Option<i64>,
    pub enum_map: Vec<(String, i64)>,
    // Matrix fields.
    pub matrix_type: Option<i64>,
    pub addressing_mode: Option<i64>,
    pub target_count: Option<i64>,
    pub source_count: Option<i64>,
    pub max_total: Option<i64>,
    pub max_per_target: Option<i64>,
    pub labels: Vec<(Vec<u32>, String)>,
    pub targets: Option<Vec<u32>>,
    pub sources: Option<Vec<u32>>,
    pub connections: Vec<Connection>,
    // Function fields.
    pub args: Option<Vec<(i64, String)>>,
    pub result: Option<Vec<(i64, String)>>,
    /// The children sent with it (nested, by number).
    pub children: Vec<Element>,
}

impl Element {
    /// Gives an element with an identifier and no other fields. Why: the tree builds each element from it.
    pub fn new(kind: Kind, path: Vec<u32>, identifier: &str) -> Element {
        Element {
            kind, path, identifier: Some(identifier.to_string()), description: None, is_online: None, value: None, minimum: None, maximum: None,
            access: None, format: None, enumeration: None, step: None, ptype: None, enum_map: Vec::new(), matrix_type: None,
            addressing_mode: None, target_count: None, source_count: None, max_total: None, max_per_target: None, labels: Vec::new(),
            targets: None, sources: None, connections: Vec::new(), args: None, result: None, children: Vec::new(),
        }
    }
    /// Gives an element with no identifier. Why: commands and writes name an element by its path only.
    pub fn bare(kind: Kind, path: Vec<u32>) -> Element {
        let mut e = Element::new(kind, path, "");
        e.identifier = None;
        e
    }
    /// Gives the last number of the path (0 for the root). Why: a nested element goes out with its number.
    pub fn number(&self) -> u32 {
        self.path.last().copied().unwrap_or(0)
    }
    /// Gives the element with a description. Why: the tree describes most elements.
    pub fn described(mut self, d: impl Into<String>) -> Element {
        self.description = Some(d.into());
        self
    }

    /// Gives the contents SET of the element (None when it has no field). Why: `tlv` puts it in field [1].
    fn contents(&self) -> Option<Tlv> {
        let mut f: Vec<Tlv> = Vec::new();
        let s = |n: u32, v: &Option<String>| v.as_ref().map(|s| Tlv::context_field(n, Tlv::utf8(s)));
        let i = |n: u32, v: Option<i64>| v.map(|x| Tlv::context_field(n, Tlv::integer(x)));
        let v = |n: u32, v: &Option<Value>| v.as_ref().map(|x| Tlv::context_field(n, x.tlv()));
        f.extend(s(0, &self.identifier));
        f.extend(s(1, &self.description));
        match self.kind {
            Kind::Node => f.extend(self.is_online.map(|b| Tlv::context_field(3, Tlv::boolean(b)))),
            Kind::Parameter => {
                f.extend(v(2, &self.value));
                f.extend(v(3, &self.minimum));
                f.extend(v(4, &self.maximum));
                f.extend(i(5, self.access));
                f.extend(s(6, &self.format));
                f.extend(s(7, &self.enumeration));
                f.extend(self.is_online.map(|b| Tlv::context_field(9, Tlv::boolean(b))));
                f.extend(v(11, &self.step));
                f.extend(i(13, self.ptype));
                if !self.enum_map.is_empty() {
                    let pairs = self.enum_map.iter().map(|(k, n)| Tlv::context_field(0, Tlv::application(STRING_INTEGER_PAIR, vec![Tlv::context_field(0, Tlv::utf8(k)), Tlv::context_field(1, Tlv::integer(*n))]))).collect();
                    f.push(Tlv::context_field(15, Tlv::application(STRING_INTEGER_COLLECTION, pairs)));
                }
            }
            Kind::Matrix => {
                f.extend(i(2, self.matrix_type));
                f.extend(i(3, self.addressing_mode));
                f.extend(i(4, self.target_count));
                f.extend(i(5, self.source_count));
                f.extend(i(6, self.max_total));
                f.extend(i(7, self.max_per_target));
                if !self.labels.is_empty() {
                    let l = self.labels.iter().map(|(p, d)| Tlv::context_field(0, Tlv::application(LABEL, vec![Tlv::context_field(0, Tlv::relative_oid(p)), Tlv::context_field(1, Tlv::utf8(d))]))).collect();
                    f.push(Tlv::context_field(10, Tlv::sequence(l)));
                }
            }
            Kind::Function => {
                let tuple = |t: &Vec<(i64, String)>| Tlv::sequence(t.iter().map(|(ty, n)| Tlv::context_field(0, Tlv::application(TUPLE_ITEM, vec![Tlv::context_field(0, Tlv::integer(*ty)), Tlv::context_field(1, Tlv::utf8(n))]))).collect());
                f.extend(self.args.as_ref().map(|a| Tlv::context_field(2, tuple(a))));
                f.extend(self.result.as_ref().map(|a| Tlv::context_field(3, tuple(a))));
            }
        }
        (!f.is_empty()).then(|| Tlv::set(f))
    }

    /// Gives the element as Glow: qualified (its whole path) or nested (its number). Why: both forms are sent.
    pub fn tlv(&self, qualified: bool) -> Tlv {
        let tag = match (self.kind, qualified) {
            (Kind::Node, false) => NODE,
            (Kind::Node, true) => QUALIFIED_NODE,
            (Kind::Parameter, false) => PARAMETER,
            (Kind::Parameter, true) => QUALIFIED_PARAMETER,
            (Kind::Matrix, false) => MATRIX,
            (Kind::Matrix, true) => QUALIFIED_MATRIX,
            (Kind::Function, false) => FUNCTION,
            (Kind::Function, true) => QUALIFIED_FUNCTION,
        };
        let mut f = vec![if qualified { Tlv::context_field(0, Tlv::relative_oid(&self.path)) } else { Tlv::context_field(0, Tlv::integer(self.number() as i64)) }];
        f.extend(self.contents().map(|c| Tlv::context_field(1, c)));
        if !self.children.is_empty() {
            f.push(Tlv::context_field(2, collection(self.children.iter().map(|c| c.tlv(false)).collect())));
        }
        if self.kind == Kind::Matrix {
            let numbered = |tag: u32, v: &Vec<u32>| Tlv::sequence(v.iter().map(|n| Tlv::context_field(0, Tlv::application(tag, vec![Tlv::context_field(0, Tlv::integer(*n as i64))]))).collect());
            f.extend(self.targets.as_ref().map(|t| Tlv::context_field(3, numbered(TARGET, t))));
            f.extend(self.sources.as_ref().map(|s| Tlv::context_field(4, numbered(SOURCE, s))));
            if !self.connections.is_empty() {
                let c = self.connections.iter().map(|c| Tlv::context_field(0, connection_tlv(c))).collect();
                f.push(Tlv::context_field(5, Tlv::sequence(c)));
            }
        }
        Tlv::application(tag, f)
    }

    /// Gives the element as JSON (the fields that it has). Why: the viewer sends the tree to the face so.
    pub fn json(&self) -> J {
        let mut m = serde_json::Map::new();
        m.insert("path".into(), json!(self.path));
        m.insert("kind".into(), json!(self.kind.name()));
        let mut put = |k: &str, v: J| {
            if !v.is_null() {
                m.insert(k.into(), v);
            }
        };
        put("identifier", json!(self.identifier));
        put("description", json!(self.description));
        put("isOnline", json!(self.is_online));
        put("value", self.value.as_ref().map(Value::json).unwrap_or(J::Null));
        put("minimum", self.minimum.as_ref().map(Value::json).unwrap_or(J::Null));
        put("maximum", self.maximum.as_ref().map(Value::json).unwrap_or(J::Null));
        put("step", self.step.as_ref().map(Value::json).unwrap_or(J::Null));
        put("access", json!(self.access));
        put("format", json!(self.format));
        put("type", json!(self.ptype));
        let names: Vec<(String, i64)> = if !self.enum_map.is_empty() {
            self.enum_map.clone()
        } else {
            self.enumeration.as_ref().map(|e| e.split('\n').enumerate().map(|(i, s)| (s.to_string(), i as i64)).collect()).unwrap_or_default()
        };
        if !names.is_empty() {
            put("enum", json!(names.iter().map(|(k, n)| json!([k, n])).collect::<Vec<_>>()));
        }
        put("matrixType", json!(self.matrix_type));
        put("targetCount", json!(self.target_count));
        put("sourceCount", json!(self.source_count));
        if !self.labels.is_empty() {
            put("labels", json!(self.labels.iter().map(|(p, d)| json!({"basePath": p, "description": d})).collect::<Vec<_>>()));
        }
        put("targets", json!(self.targets));
        put("sources", json!(self.sources));
        if !self.connections.is_empty() {
            put("connections", json!(self.connections.iter().map(|c| json!({"target": c.target, "sources": c.sources, "disposition": c.disposition})).collect::<Vec<_>>()));
        }
        put("arguments", json!(self.args.as_ref().map(|a| a.iter().map(|(t, n)| json!({"type": t, "name": n})).collect::<Vec<_>>())));
        put("result", json!(self.result.as_ref().map(|a| a.iter().map(|(t, n)| json!({"type": t, "name": n})).collect::<Vec<_>>())));
        J::Object(m)
    }
}

/// Gives a Connection as Glow. Why: matrices and connection changes carry it.
fn connection_tlv(c: &Connection) -> Tlv {
    let mut f = vec![Tlv::context_field(0, Tlv::integer(c.target as i64)), Tlv::context_field(1, Tlv::relative_oid(&c.sources))];
    f.extend(c.operation.map(|o| Tlv::context_field(2, Tlv::integer(o))));
    f.extend(c.disposition.map(|d| Tlv::context_field(3, Tlv::integer(d))));
    Tlv::application(CONNECTION, f)
}

/// Gives an ElementCollection. Why: children and commands go in one.
fn collection(items: Vec<Tlv>) -> Tlv {
    Tlv::application(ELEMENT_COLLECTION, items.into_iter().map(|t| Tlv::context_field(0, t)).collect())
}

/// Gives a Glow message: Root ▸ RootElementCollection of `items`. Why: each message has this root.
pub fn root(items: Vec<Tlv>) -> Vec<u8> {
    Tlv::application(ROOT, vec![Tlv::application(ROOT_ELEMENT_COLLECTION, items.into_iter().map(|t| Tlv::context_field(0, t)).collect())]).encode()
}

/// Gives a Glow message of qualified elements. Why: changes and writes go out so.
pub fn elements(els: &[Element]) -> Vec<u8> {
    root(els.iter().map(|e| e.tlv(true)).collect())
}

/// Gives a Command (GetDirectory with all the fields, or an Invoke with its invocation). Why: `command` uses it.
pub fn command_tlv(cmd: i64, invocation: Option<(i32, &[Value])>) -> Tlv {
    let mut f = vec![Tlv::context_field(0, Tlv::integer(cmd))];
    if cmd == GET_DIRECTORY {
        // Each field (dirFieldMask all = -1).
        f.push(Tlv::context_field(1, Tlv::integer(-1)));
    }
    if let Some((id, args)) = invocation {
        let tuple = Tlv::sequence(args.iter().map(|v| Tlv::context_field(0, v.tlv())).collect());
        f.push(Tlv::context_field(2, Tlv::application(INVOCATION, vec![Tlv::context_field(0, Tlv::integer(id as i64)), Tlv::context_field(1, tuple)])));
    }
    Tlv::application(COMMAND, f)
}

/// Gives a command on the element at `path` (the root when empty), of `kind`. Why: the consumer's requests.
pub fn command(path: &[u32], kind: Kind, cmd: i64, invocation: Option<(i32, &[Value])>) -> Vec<u8> {
    let c = command_tlv(cmd, invocation);
    if path.is_empty() {
        return root(vec![c]);
    }
    let mut e = Element::bare(kind, path.to_vec());
    e.kind = kind;
    let mut t = e.tlv(true);
    if let ber::TlvValue::Constructed(k) = &mut t.value {
        k.push(Tlv::context_field(2, collection(vec![c])));
    }
    root(vec![t])
}

/// Gives a matrix connection change: `target` gets `sources` by `operation`. Why: the viewer changes crosspoints.
pub fn connect(path: &[u32], target: u32, sources: &[u32], operation: i64) -> Vec<u8> {
    let mut m = Element::bare(Kind::Matrix, path.to_vec());
    m.connections = vec![Connection { target, sources: sources.to_vec(), operation: Some(operation), disposition: None }];
    elements(&[m])
}

/// Gives an InvocationResult. Why: the provider answers each Invoke.
pub fn invocation_result(id: i32, success: bool, result: &[Value]) -> Vec<u8> {
    let tuple = Tlv::sequence(result.iter().map(|v| Tlv::context_field(0, v.tlv())).collect());
    Tlv::application(ROOT, vec![Tlv::application(INVOCATION_RESULT, vec![Tlv::context_field(0, Tlv::integer(id as i64)), Tlv::context_field(1, Tlv::boolean(success)), Tlv::context_field(2, tuple)])]).encode()
}

// ---- reading ----

/// One item that a Glow message held. Why: the provider and the consumer act on each kind.
// An Element is 576 bytes, the others 65: a message holds a few items, read and dropped at once, so no box.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Element(Element),
    /// A command on the element at `path` (of `kind`; the root when the path is empty).
    Command { path: Vec<u32>, kind: Option<Kind>, cmd: i64, invocation: Option<(i32, Vec<Value>)> },
    InvocationResult { id: i32, success: bool, result: Vec<Value> },
}

/// Reads a Glow message into items, each element with its whole path. Why: each message received.
pub fn decode(bytes: &[u8]) -> Result<Vec<Item>, String> {
    let (t, _) = ber::read(bytes).map_err(|e| e.to_string())?;
    if (t.class, t.tag) != (APPLICATION, ROOT) {
        return Err(format!("not a Glow root (tag {} class {})", t.tag, t.class));
    }
    let mut out = Vec::new();
    for inner in t.kids() {
        match (inner.class, inner.tag) {
            (APPLICATION, ROOT_ELEMENT_COLLECTION) => {
                for w in inner.kids() {
                    for e in w.kids() {
                        walk(e, &[], None, &mut out)?;
                    }
                }
            }
            (APPLICATION, INVOCATION_RESULT) => out.push(result_of(inner)),
            (APPLICATION, 6) => {} // Streams: not used here.
            _ => return Err(format!("unknown root content (tag {})", inner.tag)),
        }
    }
    Ok(out)
}

/// Reads an InvocationResult. Why: `decode` uses it.
fn result_of(t: &Tlv) -> Item {
    Item::InvocationResult {
        id: t.field(0).and_then(Tlv::as_integer).unwrap_or(0) as i32,
        success: t.field(1).and_then(Tlv::as_boolean).unwrap_or(true),
        result: t.field(2).map(|s| s.kids().iter().filter_map(|w| w.kids().first().and_then(Value::of)).collect()).unwrap_or_default(),
    }
}

/// Reads one element (or command) under `parent`, and its children. Why: `decode` uses it for both forms.
fn walk(t: &Tlv, parent: &[u32], parent_kind: Option<Kind>, out: &mut Vec<Item>) -> Result<(), String> {
    if t.class != APPLICATION {
        return Err(format!("element of class {}", t.class));
    }
    let (kind, qualified) = match t.tag {
        NODE => (Kind::Node, false),
        QUALIFIED_NODE => (Kind::Node, true),
        PARAMETER => (Kind::Parameter, false),
        QUALIFIED_PARAMETER => (Kind::Parameter, true),
        MATRIX => (Kind::Matrix, false),
        QUALIFIED_MATRIX => (Kind::Matrix, true),
        FUNCTION => (Kind::Function, false),
        QUALIFIED_FUNCTION => (Kind::Function, true),
        COMMAND => {
            let cmd = t.field(0).and_then(Tlv::as_integer).ok_or("command without a number")?;
            let invocation = t.field(2).map(|inv| {
                let id = inv.field(0).and_then(Tlv::as_integer).unwrap_or(0) as i32;
                let args = inv.field(1).map(|s| s.kids().iter().filter_map(|w| w.kids().first().and_then(Value::of)).collect()).unwrap_or_default();
                (id, args)
            });
            out.push(Item::Command { path: parent.to_vec(), kind: parent_kind, cmd, invocation });
            return Ok(());
        }
        TARGET | SOURCE => return Ok(()),
        x => return Err(format!("unknown element (application tag {x})")),
    };
    let path = if qualified {
        t.field(0).and_then(Tlv::as_relative_oid).ok_or("qualified element without a path")?
    } else {
        let n = t.field(0).and_then(Tlv::as_integer).ok_or("element without a number")?;
        let mut p = parent.to_vec();
        p.push(u32::try_from(n).map_err(|_| format!("element number {n}"))?);
        p
    };
    let mut e = Element::bare(kind, path.clone());
    if let Some(c) = t.field(1) {
        let s = |n| c.field(n).and_then(Tlv::as_text);
        let i = |n| c.field(n).and_then(Tlv::as_integer);
        let v = |n| c.field(n).and_then(Value::of);
        e.identifier = s(0);
        e.description = s(1);
        match kind {
            Kind::Node => e.is_online = c.field(3).and_then(Tlv::as_boolean),
            Kind::Parameter => {
                e.value = v(2);
                e.minimum = v(3);
                e.maximum = v(4);
                e.access = i(5);
                e.format = s(6);
                e.enumeration = s(7);
                e.is_online = c.field(9).and_then(Tlv::as_boolean);
                e.step = v(11);
                e.ptype = i(13);
                if let Some(m) = c.field(15) {
                    e.enum_map = m.kids().iter().filter_map(|w| w.kids().first()).filter_map(|p| Some((p.field(0)?.as_text()?, p.field(1)?.as_integer()?))).collect();
                }
            }
            Kind::Matrix => {
                e.matrix_type = i(2);
                e.addressing_mode = i(3);
                e.target_count = i(4);
                e.source_count = i(5);
                e.max_total = i(6);
                e.max_per_target = i(7);
                if let Some(l) = c.field(10) {
                    e.labels = l.kids().iter().filter_map(|w| w.kids().first()).filter_map(|x| Some((x.field(0)?.as_relative_oid()?, x.field(1)?.as_text()?))).collect();
                }
            }
            Kind::Function => {
                let tuple = |t: &Tlv| t.kids().iter().filter_map(|w| w.kids().first()).map(|x| (x.field(0).and_then(Tlv::as_integer).unwrap_or(0), x.field(1).and_then(Tlv::as_text).unwrap_or_default())).collect();
                e.args = c.field(2).map(tuple);
                e.result = c.field(3).map(tuple);
            }
        }
    }
    if kind == Kind::Matrix {
        let numbers = |t: &Tlv| t.kids().iter().filter_map(|w| w.kids().first()).filter_map(|x| x.field(0)?.as_integer()).map(|n| n as u32).collect();
        e.targets = t.field(3).map(numbers);
        e.sources = t.field(4).map(numbers);
        if let Some(cs) = t.field(5) {
            e.connections = cs
                .kids()
                .iter()
                .filter_map(|w| w.kids().first())
                .filter_map(|c| {
                    Some(Connection {
                        target: c.field(0)?.as_integer()? as u32,
                        sources: c.field(1).and_then(Tlv::as_relative_oid).unwrap_or_default(),
                        operation: c.field(2).and_then(Tlv::as_integer),
                        disposition: c.field(3).and_then(Tlv::as_integer),
                    })
                })
                .collect();
        }
    }
    out.push(Item::Element(e));
    if let Some(ch) = t.field(2) {
        for w in ch.kids() {
            for k in w.kids() {
                walk(k, &path, Some(kind), out)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the round trip of each kind, nested and qualified.
    #[test]
    fn elements_round_trip_nested_and_qualified() {
        let mut n = Element::new(Kind::Node, vec![1], "WBS Ember tree").described("the Tap");
        n.is_online = Some(true);
        let mut p = Element::new(Kind::Parameter, vec![1, 2], "level");
        p.value = Some(Value::Real(-3.5));
        p.minimum = Some(Value::Real(-20.0));
        p.access = Some(A_READ_WRITE);
        p.ptype = Some(T_REAL);
        p.format = Some("%.1f dB".into());
        let mut en = Element::new(Kind::Parameter, vec![1, 3], "mode");
        en.value = Some(Value::Int(1));
        en.ptype = Some(T_ENUM);
        en.enum_map = vec![("A".into(), 0), ("B".into(), 1)];
        let mut f = Element::new(Kind::Function, vec![1, 4], "Post");
        f.args = Some(vec![(T_STRING, "body".into())]);
        f.result = Some(vec![(T_STRING, "answer".into())]);
        let mut m = Element::new(Kind::Matrix, vec![1, 5], "router");
        m.matrix_type = Some(N_TO_N);
        m.target_count = Some(2);
        m.source_count = Some(3);
        m.targets = Some(vec![1, 2]);
        m.sources = Some(vec![1, 2, 3]);
        m.labels = vec![(vec![1, 6], "Primary".into())];
        m.connections = vec![Connection { target: 1, sources: vec![2, 3], operation: None, disposition: Some(0) }];
        n.children = vec![p.clone(), en.clone(), f.clone(), m.clone()];
        let bytes = root(vec![n.tlv(false)]);
        let items = decode(&bytes).unwrap();
        let els: Vec<Element> = items.into_iter().filter_map(|i| if let Item::Element(e) = i { Some(e) } else { None }).collect();
        assert_eq!(els.len(), 5);
        let mut bare_n = n.clone();
        bare_n.children.clear();
        assert_eq!(els[0], bare_n);
        assert_eq!(els[1], p);
        assert_eq!(els[2], en);
        assert_eq!(els[3], f);
        assert_eq!(els[4], m);
        // The qualified form.
        let items = decode(&elements(&[p.clone()])).unwrap();
        assert_eq!(items, vec![Item::Element(p)]);
    }

    /// Checks the commands, an invocation, its result and a connection change.
    #[test]
    fn commands_and_results() {
        assert_eq!(decode(&command(&[], Kind::Node, GET_DIRECTORY, None)).unwrap(), vec![Item::Command { path: vec![], kind: None, cmd: GET_DIRECTORY, invocation: None }]);
        let c = decode(&command(&[1, 2, 7], Kind::Node, GET_DIRECTORY, None)).unwrap();
        assert!(matches!(&c[1], Item::Command { path, kind: Some(Kind::Node), cmd: GET_DIRECTORY, .. } if path == &vec![1, 2, 7]));
        let c = decode(&command(&[1, 4], Kind::Function, INVOKE, Some((9, &[Value::Str("{}".into())])))).unwrap();
        assert!(matches!(&c[1], Item::Command { cmd: INVOKE, invocation: Some((9, a)), .. } if a == &vec![Value::Str("{}".into())]));
        let r = decode(&invocation_result(9, false, &[Value::Str("no".into())])).unwrap();
        assert_eq!(r, vec![Item::InvocationResult { id: 9, success: false, result: vec![Value::Str("no".into())] }]);
        let c = decode(&connect(&[2, 1], 3, &[4], OP_CONNECT)).unwrap();
        assert!(matches!(&c[0], Item::Element(e) if e.connections[0].sources == vec![4] && e.connections[0].operation == Some(OP_CONNECT)));
    }
}
