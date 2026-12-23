// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Glow, the Ember+ DTD (Document Type Definition) (2.50): nodes, parameters, matrices (targets, sources, connections, labels), functions
//! (invocations and their results) and commands (GetDirectory, Subscribe, Unsubscribe, Invoke), written as BER (Basic Encoding
//! Rules) and read back. The reader takes both forms that a provider can use: the nested form (numbers under their parents) and
//! the qualified form (each element by its whole path). Each element read comes out with its whole path.
//!
//! Why a separate file: the Glow codec is one job, between BER (ber.rs) and the tree (tree.rs). The provider, the
//! connection (connection.rs), the tree and the tester use it.

use crate::ber::{self, Tlv, APPLICATION, UNIVERSAL};
use serde_json::{json, Value as JsonValue};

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
/// The APPLICATION tag of a stream entry.
pub const STREAM_ENTRY: u32 = 5;
/// The APPLICATION tag of a stream collection.
pub const STREAM_COLLECTION: u32 = 6;
/// The APPLICATION tag of a string integer pair.
pub const STRING_INTEGER_PAIR: u32 = 7;
/// The APPLICATION tag of a string integer collection.
pub const STRING_INTEGER_COLLECTION: u32 = 8;
/// The APPLICATION tag of a stream description.
pub const STREAM_DESCRIPTION: u32 = 12;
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
/// The APPLICATION tag of a template.
pub const TEMPLATE: u32 = 24;
/// The APPLICATION tag of a qualified template.
pub const QUALIFIED_TEMPLATE: u32 = 25;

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
pub const TYPE_INTEGER: i64 = 1;
/// The parameter type real.
pub const TYPE_REAL: i64 = 2;
/// The parameter type string.
pub const TYPE_STRING: i64 = 3;
/// The parameter type boolean.
pub const TYPE_BOOLEAN: i64 = 4;
/// The parameter type trigger.
pub const TYPE_TRIGGER: i64 = 5;
/// The parameter type enum.
pub const TYPE_ENUM: i64 = 6;
/// The parameter type octets.
pub const TYPE_OCTETS: i64 = 7;

/// Gives the name of a parameter type. Why: a refusal says which type was expected.
pub fn type_name(parameter_type: i64) -> &'static str {
    ["null", "integer", "real", "string", "boolean", "trigger", "enum", "octets"].get(parameter_type as usize).copied().unwrap_or("unknown")
}

// The access values.
/// The access read.
pub const ACCESS_READ: i64 = 1;
/// The access write.
pub const ACCESS_WRITE: i64 = 2;
/// The access read write.
pub const ACCESS_READ_WRITE: i64 = 3;

// The matrix types and the connection operations.
/// The matrix type one to many (Glow oneToN).
pub const ONE_TO_MANY: i64 = 0;
/// The matrix type one to one.
pub const ONE_TO_ONE: i64 = 1;
/// The matrix type many to many (Glow nToN).
pub const MANY_TO_MANY: i64 = 2;
/// The connection operation absolute.
pub const OPERATION_ABSOLUTE: i64 = 0;
/// The connection operation connect.
pub const OPERATION_CONNECT: i64 = 1;
/// The connection operation disconnect.
pub const OPERATION_DISCONNECT: i64 = 2;

/// The value of a parameter (or an argument). Why: Glow carries these value types.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Integer(i64),
    Real(f64),
    Text(String),
    Boolean(bool),
    Octets(Vec<u8>),
    Null,
}

impl Value {
    /// Gives the value as a BER TLV (Type-Length-Value). Why: each value goes out so.
    pub fn tlv(&self) -> Tlv {
        match self {
            Value::Integer(number) => Tlv::integer(*number),
            Value::Real(real) => Tlv::real(*real),
            Value::Text(text) => Tlv::utf8(text),
            Value::Boolean(flag) => Tlv::boolean(*flag),
            Value::Octets(octets) => Tlv::octets(octets),
            Value::Null => Tlv::null(),
        }
    }
    /// Reads a value from a UNIVERSAL TLV (None for other types). Why: each value read from a message.
    pub fn of(value_tlv: &Tlv) -> Option<Value> {
        if value_tlv.class != UNIVERSAL {
            return None;
        }
        Some(match value_tlv.tag {
            ber::INTEGER => Value::Integer(value_tlv.as_integer()?),
            ber::REAL => Value::Real(ber::real_of(value_tlv.bytes())?),
            ber::UTF8 => Value::Text(value_tlv.as_text()?),
            ber::BOOLEAN => Value::Boolean(value_tlv.as_boolean()?),
            ber::OCTET_STRING => Value::Octets(value_tlv.bytes().to_vec()),
            ber::NULL => Value::Null,
            _ => return None,
        })
    }
    /// Gives the value as JSON (octets as hexadecimal, a non-finite real as text). Why: the API (Application Programming
    /// Interface) sends values as JSON (JavaScript Object Notation).
    pub fn json(&self) -> JsonValue {
        match self {
            Value::Integer(number) => json!(number),
            Value::Real(real) if real.is_finite() => json!(real),
            Value::Real(real) => json!(real.to_string()),
            Value::Text(text) => json!(text),
            Value::Boolean(flag) => json!(flag),
            Value::Octets(octets) => json!(octets.iter().map(|byte| format!("{byte:02x}")).collect::<String>()),
            Value::Null => JsonValue::Null,
        }
    }
    /// Gives a JSON value in the parameter's type (None when it does not fit). Why: the face sends JSON values, and a
    /// value of another type must not reach the provider. With no type known, the JSON type decides.
    pub fn from_json(json_value: &JsonValue, parameter_type: Option<i64>) -> Option<Value> {
        Some(match (parameter_type, json_value) {
            (None | Some(TYPE_TRIGGER), JsonValue::Null) => Value::Null,
            (_, JsonValue::Null) => return None,
            (Some(TYPE_BOOLEAN), JsonValue::Bool(flag)) => Value::Boolean(*flag),
            (Some(TYPE_BOOLEAN), JsonValue::String(text)) => match text.trim().to_lowercase().as_str() {
                "1" | "true" | "on" | "yes" => Value::Boolean(true),
                "0" | "false" | "off" | "no" => Value::Boolean(false),
                _ => return None,
            },
            (Some(TYPE_BOOLEAN), JsonValue::Number(number)) => Value::Boolean(number.as_f64()? != 0.0),
            (Some(TYPE_INTEGER | TYPE_ENUM), JsonValue::Number(number)) => Value::Integer(number.as_i64().or_else(|| number.as_f64().filter(|real| real.abs() < i64::MAX as f64).map(|real| real.round() as i64))?),
            (Some(TYPE_INTEGER | TYPE_ENUM), JsonValue::String(text)) => Value::Integer(text.trim().parse().ok()?),
            (Some(TYPE_REAL), JsonValue::Number(number)) => Value::Real(number.as_f64()?),
            (Some(TYPE_REAL), JsonValue::String(text)) => Value::Real(text.trim().parse().ok()?),
            (Some(TYPE_STRING), JsonValue::String(text)) => Value::Text(text.clone()),
            (Some(TYPE_STRING), other) => Value::Text(other.to_string()),
            // Octets are shown as hexadecimal, and typed so.
            (Some(TYPE_OCTETS), JsonValue::String(text)) => {
                let digits: Vec<u32> = text.chars().filter(|character| !character.is_whitespace()).map(|character| character.to_digit(16)).collect::<Option<_>>()?;
                if !digits.len().is_multiple_of(2) {
                    return None;
                }
                Value::Octets(digits.chunks(2).map(|pair| (pair[0] * 16 + pair[1]) as u8).collect())
            }
            (Some(TYPE_INTEGER | TYPE_ENUM | TYPE_REAL | TYPE_BOOLEAN | TYPE_OCTETS), _) => return None,
            (_, JsonValue::Bool(flag)) => Value::Boolean(*flag),
            (_, JsonValue::Number(number)) => number.as_i64().map(Value::Integer).or_else(|| number.as_f64().map(Value::Real))?,
            (_, JsonValue::String(text)) => Value::Text(text.clone()),
            _ => return None,
        })
    }
    /// Gives the Glow type of the value (0 for Null). Why: a parameter with no type gets its value's type.
    pub fn type_of(&self) -> i64 {
        match self {
            Value::Integer(_) => TYPE_INTEGER,
            Value::Real(_) => TYPE_REAL,
            Value::Text(_) => TYPE_STRING,
            Value::Boolean(_) => TYPE_BOOLEAN,
            Value::Octets(_) => TYPE_OCTETS,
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
    /// A template definition (Glow DTD 2.40): the structure that other elements refer to.
    Template,
}

impl Kind {
    /// Gives the name of the kind ("node" …). Why: the API names the kind of each element.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Node => "node",
            Kind::Parameter => "parameter",
            Kind::Matrix => "matrix",
            Kind::Function => "function",
            Kind::Template => "template",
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

/// Where a matrix keeps the parameters of its targets, sources and connections (Glow ParametersLocation).
///
/// Why: a consumer links a crosspoint to its gain through it.
#[derive(Clone, Debug, PartialEq)]
pub enum ParametersLocation {
    /// The whole path of the node that holds them.
    BasePath(Vec<u32>),
    /// The number of that node below the matrix.
    Inline(i64),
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
    /// A node: the root of a device's tree inside a bigger tree.
    pub is_root: Option<bool>,
    /// The schemas that a node, parameter or matrix complies with, one on each line.
    pub schema_identifiers: Option<String>,
    /// The path of the template of the element.
    pub template_reference: Option<Vec<u32>>,
    // Parameter fields.
    pub value: Option<Value>,
    pub minimum: Option<Value>,
    pub maximum: Option<Value>,
    pub access: Option<i64>,
    pub format: Option<String>,
    pub enumeration: Option<String>,
    pub step: Option<Value>,
    pub parameter_type: Option<i64>,
    pub enum_map: Vec<(String, i64)>,
    /// The value shown is the value divided by the factor; so are the minimum, maximum, step and default.
    pub factor: Option<i64>,
    /// The formula from the device value to the value shown, a line feed, and the formula back.
    pub formula: Option<String>,
    pub default_value: Option<Value>,
    /// The stream that carries the parameter's changes (to a consumer that subscribed).
    pub stream_identifier: Option<i64>,
    /// Where the value is in an octet stream entry: (the StreamFormat number, the byte offset).
    pub stream_descriptor: Option<(i64, i64)>,
    // Matrix fields.
    pub matrix_type: Option<i64>,
    pub addressing_mode: Option<i64>,
    pub target_count: Option<i64>,
    pub source_count: Option<i64>,
    pub maximum_total: Option<i64>,
    pub maximum_per_target: Option<i64>,
    pub parameters_location: Option<ParametersLocation>,
    /// The number of the gain parameter of a connection, in the parameters of the matrix.
    pub gain_parameter_number: Option<i64>,
    pub labels: Vec<(Vec<u32>, String)>,
    pub targets: Option<Vec<u32>>,
    pub sources: Option<Vec<u32>>,
    pub connections: Vec<Connection>,
    // Function fields.
    pub arguments: Option<Vec<(i64, String)>>,
    pub result: Option<Vec<(i64, String)>>,
    /// Template field: the element that the template defines, then each element below it.
    pub template: Vec<Element>,
    /// The children sent with it (nested, by number).
    pub children: Vec<Element>,
}

impl Element {
    /// Gives an element with an identifier and no other fields. Why: the tree builds each element from it.
    pub fn new(kind: Kind, path: Vec<u32>, identifier: &str) -> Element {
        Element {
            kind, path, identifier: Some(identifier.to_string()), description: None, is_online: None, is_root: None, schema_identifiers: None, template_reference: None,
            factor: None, formula: None, default_value: None, parameters_location: None, gain_parameter_number: None, value: None, minimum: None, maximum: None,
            access: None, format: None, enumeration: None, step: None, parameter_type: None, enum_map: Vec::new(), stream_identifier: None, stream_descriptor: None, matrix_type: None,
            addressing_mode: None, target_count: None, source_count: None, maximum_total: None, maximum_per_target: None, labels: Vec::new(),
            targets: None, sources: None, connections: Vec::new(), arguments: None, result: None, template: Vec::new(), children: Vec::new(),
        }
    }
    /// Gives an element with no identifier. Why: commands and writes name an element by its path only.
    pub fn bare(kind: Kind, path: Vec<u32>) -> Element {
        let mut element = Element::new(kind, path, "");
        element.identifier = None;
        element
    }
    /// Gives the last number of the path (0 for the root). Why: a nested element goes out with its number.
    pub fn number(&self) -> u32 {
        self.path.last().copied().unwrap_or(0)
    }
    /// Gives the element with a description. Why: the tree describes most elements.
    pub fn described(mut self, description: impl Into<String>) -> Element {
        self.description = Some(description.into());
        self
    }

    /// Gives the contents SET of the element (None when it has no field). Why: `tlv` puts it in field [1].
    fn contents(&self) -> Option<Tlv> {
        let mut fields: Vec<Tlv> = Vec::new();
        let text_field = |field_number: u32, optional_text: &Option<String>| optional_text.as_ref().map(|text| Tlv::context_field(field_number, Tlv::utf8(text)));
        let integer_field = |field_number: u32, optional_integer: Option<i64>| optional_integer.map(|integer| Tlv::context_field(field_number, Tlv::integer(integer)));
        let value_field = |field_number: u32, optional_value: &Option<Value>| optional_value.as_ref().map(|value| Tlv::context_field(field_number, value.tlv()));
        fields.extend(text_field(0, &self.identifier));
        fields.extend(text_field(1, &self.description));
        let reference_field = |field_number: u32| self.template_reference.as_ref().map(|path| Tlv::context_field(field_number, Tlv::relative_oid(path)));
        match self.kind {
            Kind::Node => {
                fields.extend(self.is_root.map(|is_root| Tlv::context_field(2, Tlv::boolean(is_root))));
                fields.extend(self.is_online.map(|online| Tlv::context_field(3, Tlv::boolean(online))));
                fields.extend(text_field(4, &self.schema_identifiers));
                fields.extend(reference_field(5));
            }
            Kind::Parameter => {
                fields.extend(value_field(2, &self.value));
                fields.extend(value_field(3, &self.minimum));
                fields.extend(value_field(4, &self.maximum));
                fields.extend(integer_field(5, self.access));
                fields.extend(text_field(6, &self.format));
                fields.extend(text_field(7, &self.enumeration));
                fields.extend(integer_field(8, self.factor));
                fields.extend(text_field(10, &self.formula));
                fields.extend(value_field(12, &self.default_value));
                fields.extend(text_field(17, &self.schema_identifiers));
                fields.extend(reference_field(18));
                fields.extend(self.is_online.map(|online| Tlv::context_field(9, Tlv::boolean(online))));
                fields.extend(value_field(11, &self.step));
                fields.extend(integer_field(13, self.parameter_type));
                fields.extend(integer_field(14, self.stream_identifier));
                fields.extend(self.stream_descriptor.map(|(format, offset)| Tlv::context_field(16, Tlv::application(STREAM_DESCRIPTION, vec![Tlv::context_field(0, Tlv::integer(format)), Tlv::context_field(1, Tlv::integer(offset))]))));
                if !self.enum_map.is_empty() {
                    let pairs = self.enum_map.iter().map(|(name, number)| Tlv::context_field(0, Tlv::application(STRING_INTEGER_PAIR, vec![Tlv::context_field(0, Tlv::utf8(name)), Tlv::context_field(1, Tlv::integer(*number))]))).collect();
                    fields.push(Tlv::context_field(15, Tlv::application(STRING_INTEGER_COLLECTION, pairs)));
                }
            }
            Kind::Matrix => {
                fields.extend(integer_field(2, self.matrix_type));
                fields.extend(integer_field(3, self.addressing_mode));
                fields.extend(integer_field(4, self.target_count));
                fields.extend(integer_field(5, self.source_count));
                fields.extend(integer_field(6, self.maximum_total));
                fields.extend(integer_field(7, self.maximum_per_target));
                fields.extend(self.parameters_location.as_ref().map(|location| {
                    Tlv::context_field(8, match location {
                        ParametersLocation::BasePath(path) => Tlv::relative_oid(path),
                        ParametersLocation::Inline(number) => Tlv::integer(*number),
                    })
                }));
                fields.extend(integer_field(9, self.gain_parameter_number));
                fields.extend(text_field(11, &self.schema_identifiers));
                fields.extend(reference_field(12));
                if !self.labels.is_empty() {
                    let label_list = self.labels.iter().map(|(base_path, description)| Tlv::context_field(0, Tlv::application(LABEL, vec![Tlv::context_field(0, Tlv::relative_oid(base_path)), Tlv::context_field(1, Tlv::utf8(description))]))).collect();
                    fields.push(Tlv::context_field(10, Tlv::sequence(label_list)));
                }
            }
            Kind::Function => {
                let tuple = |tuple_items: &Vec<(i64, String)>| Tlv::sequence(tuple_items.iter().map(|(item_type, name)| Tlv::context_field(0, Tlv::application(TUPLE_ITEM, vec![Tlv::context_field(0, Tlv::integer(*item_type)), Tlv::context_field(1, Tlv::utf8(name))]))).collect());
                fields.extend(self.arguments.as_ref().map(|arguments| Tlv::context_field(2, tuple(arguments))));
                fields.extend(self.result.as_ref().map(|result_items| Tlv::context_field(3, tuple(result_items))));
                fields.extend(reference_field(4));
            }
            // A template has no contents SET: `tlv` writes its fields.
            Kind::Template => return None,
        }
        (!fields.is_empty()).then(|| Tlv::set(fields))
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
            (Kind::Template, false) => TEMPLATE,
            (Kind::Template, true) => QUALIFIED_TEMPLATE,
        };
        let mut fields = vec![if qualified { Tlv::context_field(0, Tlv::relative_oid(&self.path)) } else { Tlv::context_field(0, Tlv::integer(self.number() as i64)) }];
        fields.extend(self.contents().map(|contents| Tlv::context_field(1, contents)));
        if self.kind == Kind::Template {
            if let Some(defined) = self.template.first() {
                let mut element = defined.clone();
                element.children = self.template[1..].iter().filter(|below| below.path.len() == element.path.len() + 1).cloned().collect();
                fields.push(Tlv::context_field(1, element.tlv(false)));
            }
            fields.extend(self.description.as_ref().map(|description| Tlv::context_field(2, Tlv::utf8(description))));
        }
        if !self.children.is_empty() {
            fields.push(Tlv::context_field(2, collection(self.children.iter().map(|child| child.tlv(false)).collect())));
        }
        if self.kind == Kind::Matrix {
            let numbered = |tag: u32, numbers: &Vec<u32>| Tlv::sequence(numbers.iter().map(|number| Tlv::context_field(0, Tlv::application(tag, vec![Tlv::context_field(0, Tlv::integer(*number as i64))]))).collect());
            fields.extend(self.targets.as_ref().map(|targets| Tlv::context_field(3, numbered(TARGET, targets))));
            fields.extend(self.sources.as_ref().map(|sources| Tlv::context_field(4, numbered(SOURCE, sources))));
            if !self.connections.is_empty() {
                let connection_list = self.connections.iter().map(|connection| Tlv::context_field(0, connection_tlv(connection))).collect();
                fields.push(Tlv::context_field(5, Tlv::sequence(connection_list)));
            }
        }
        Tlv::application(tag, fields)
    }

    /// Gives the element as JSON (the fields that it has). Why: the viewer sends the tree to the face so.
    pub fn json(&self) -> JsonValue {
        let mut map = serde_json::Map::new();
        map.insert("path".into(), json!(self.path));
        map.insert("kind".into(), json!(self.kind.name()));
        let mut put = |key: &str, value: JsonValue| {
            if !value.is_null() {
                map.insert(key.into(), value);
            }
        };
        put("identifier", json!(self.identifier.as_ref().or_else(|| self.template.first().and_then(|defined| defined.identifier.as_ref()))));
        if !self.template.is_empty() {
            put("template", json!(self.template.iter().map(Element::json).collect::<Vec<_>>()));
        }
        put("description", json!(self.description));
        put("isOnline", json!(self.is_online));
        put("isRoot", json!(self.is_root));
        put("schemaIdentifiers", json!(self.schema_identifiers));
        put("templateReference", json!(self.template_reference));
        put("factor", json!(self.factor));
        put("formula", json!(self.formula));
        put("default", self.default_value.as_ref().map(Value::json).unwrap_or(JsonValue::Null));
        put("parametersLocation", match &self.parameters_location {
            Some(ParametersLocation::BasePath(path)) => json!(path),
            Some(ParametersLocation::Inline(number)) => json!(number),
            None => JsonValue::Null,
        });
        put("gainParameterNumber", json!(self.gain_parameter_number));
        put("value", self.value.as_ref().map(Value::json).unwrap_or(JsonValue::Null));
        put("minimum", self.minimum.as_ref().map(Value::json).unwrap_or(JsonValue::Null));
        put("maximum", self.maximum.as_ref().map(Value::json).unwrap_or(JsonValue::Null));
        put("step", self.step.as_ref().map(Value::json).unwrap_or(JsonValue::Null));
        put("access", json!(self.access));
        put("format", json!(self.format));
        put("type", json!(self.parameter_type));
        put("streamIdentifier", json!(self.stream_identifier));
        put("streamDescriptor", json!(self.stream_descriptor.map(|(format, offset)| json!({"format": format, "offset": offset}))));
        let names: Vec<(String, i64)> = if !self.enum_map.is_empty() {
            self.enum_map.clone()
        } else {
            self.enumeration.as_ref().map(|enumeration| enumeration.split('\n').enumerate().map(|(index, name)| (name.to_string(), index as i64)).collect()).unwrap_or_default()
        };
        if !names.is_empty() {
            put("enum", json!(names.iter().map(|(name, number)| json!([name, number])).collect::<Vec<_>>()));
        }
        put("matrixType", json!(self.matrix_type));
        put("targetCount", json!(self.target_count));
        put("sourceCount", json!(self.source_count));
        if !self.labels.is_empty() {
            put("labels", json!(self.labels.iter().map(|(base_path, description)| json!({"basePath": base_path, "description": description})).collect::<Vec<_>>()));
        }
        put("targets", json!(self.targets));
        put("sources", json!(self.sources));
        if !self.connections.is_empty() {
            put("connections", json!(self.connections.iter().map(|connection| json!({"target": connection.target, "sources": connection.sources, "disposition": connection.disposition})).collect::<Vec<_>>()));
        }
        put("arguments", json!(self.arguments.as_ref().map(|arguments| arguments.iter().map(|(argument_type, name)| json!({"type": argument_type, "name": name})).collect::<Vec<_>>())));
        put("result", json!(self.result.as_ref().map(|result_items| result_items.iter().map(|(result_type, name)| json!({"type": result_type, "name": name})).collect::<Vec<_>>())));
        JsonValue::Object(map)
    }
}

/// Gives a Connection as Glow. Why: matrices and connection changes carry it.
fn connection_tlv(connection: &Connection) -> Tlv {
    let mut fields = vec![Tlv::context_field(0, Tlv::integer(connection.target as i64)), Tlv::context_field(1, Tlv::relative_oid(&connection.sources))];
    fields.extend(connection.operation.map(|operation| Tlv::context_field(2, Tlv::integer(operation))));
    fields.extend(connection.disposition.map(|disposition| Tlv::context_field(3, Tlv::integer(disposition))));
    Tlv::application(CONNECTION, fields)
}

/// Gives an ElementCollection. Why: children and commands go in one.
fn collection(items: Vec<Tlv>) -> Tlv {
    Tlv::application(ELEMENT_COLLECTION, items.into_iter().map(|item| Tlv::context_field(0, item)).collect())
}

/// Gives a Glow message: Root ▸ RootElementCollection of `items`. Why: each message has this root.
pub fn root(items: Vec<Tlv>) -> Vec<u8> {
    Tlv::application(ROOT, vec![Tlv::application(ROOT_ELEMENT_COLLECTION, items.into_iter().map(|item| Tlv::context_field(0, item)).collect())]).encode()
}

/// Gives a Glow message of qualified elements. Why: changes and writes go out so.
pub fn elements(element_list: &[Element]) -> Vec<u8> {
    root(element_list.iter().map(|element| element.tlv(true)).collect())
}

/// Gives a Command (GetDirectory with all the fields, or an Invoke with its invocation). Why: `command` uses it.
pub fn command_tlv(command_number: i64, invocation: Option<(i32, &[Value])>) -> Tlv {
    let mut fields = vec![Tlv::context_field(0, Tlv::integer(command_number))];
    if command_number == GET_DIRECTORY {
        // Each field (dirFieldMask all = -1).
        fields.push(Tlv::context_field(1, Tlv::integer(-1)));
    }
    if let Some((id, arguments)) = invocation {
        let tuple = Tlv::sequence(arguments.iter().map(|argument| Tlv::context_field(0, argument.tlv())).collect());
        fields.push(Tlv::context_field(2, Tlv::application(INVOCATION, vec![Tlv::context_field(0, Tlv::integer(id as i64)), Tlv::context_field(1, tuple)])));
    }
    Tlv::application(COMMAND, fields)
}

/// Gives a command on the element at `path` (the root when empty), of `kind`. Why: the consumer's requests.
pub fn command(path: &[u32], kind: Kind, command_number: i64, invocation: Option<(i32, &[Value])>) -> Vec<u8> {
    let command_item = command_tlv(command_number, invocation);
    if path.is_empty() {
        return root(vec![command_item]);
    }
    let mut element = Element::bare(kind, path.to_vec());
    element.kind = kind;
    let mut element_tlv = element.tlv(true);
    if let ber::TlvValue::Constructed(children) = &mut element_tlv.value {
        children.push(Tlv::context_field(2, collection(vec![command_item])));
    }
    root(vec![element_tlv])
}

/// Gives a matrix connection change: `target` gets `sources` by `operation`. Why: the viewer changes crosspoints.
pub fn connect(path: &[u32], target: u32, sources: &[u32], operation: i64) -> Vec<u8> {
    let mut matrix = Element::bare(Kind::Matrix, path.to_vec());
    matrix.connections = vec![Connection { target, sources: sources.to_vec(), operation: Some(operation), disposition: None }];
    elements(&[matrix])
}

/// Gives an InvocationResult. Why: the provider answers each Invoke.
pub fn invocation_result(id: i32, success: bool, result: &[Value]) -> Vec<u8> {
    let tuple = Tlv::sequence(result.iter().map(|value| Tlv::context_field(0, value.tlv())).collect());
    Tlv::application(ROOT, vec![Tlv::application(INVOCATION_RESULT, vec![Tlv::context_field(0, Tlv::integer(id as i64)), Tlv::context_field(1, Tlv::boolean(success)), Tlv::context_field(2, tuple)])]).encode()
}

/// Gives a Glow message with a StreamCollection of (stream identifier, value). Why: a provider sends stream values so.
pub fn streams(entries: &[(i64, Value)]) -> Vec<u8> {
    let entry_list = entries.iter().map(|(identifier, value)| Tlv::context_field(0, Tlv::application(STREAM_ENTRY, vec![Tlv::context_field(0, Tlv::integer(*identifier)), Tlv::context_field(1, value.tlv())]))).collect();
    Tlv::application(ROOT, vec![Tlv::application(STREAM_COLLECTION, entry_list)]).encode()
}

/// Gives the number of bytes of a value in a StreamFormat (None: not a format of the DTD).
///
/// Why: a format number holds the type (bits 3 and up: unsigned, signed, float), the size (bits 1 and 2) and the byte order (bit 0).
pub fn stream_size(format: i64) -> Option<usize> {
    matches!(format, 0 | 2..=8 | 10..=15 | 20..=23).then(|| 1 << ((format >> 1) & 3))
}

/// Reads the value of a StreamFormat at `offset` of an octet stream entry (None: unknown format, or past the end).
///
/// Why: several parameters can share one stream identifier, each at its own offset.
pub fn stream_value(format: i64, offset: i64, octets: &[u8]) -> Option<Value> {
    let size = stream_size(format)?;
    let start = usize::try_from(offset).ok()?;
    let part = octets.get(start..start.checked_add(size)?)?;
    let little_endian = format & 1 == 1;
    let mut bits: u64 = 0;
    for position in 0..size {
        bits = (bits << 8) | part[if little_endian { size - 1 - position } else { position }] as u64;
    }
    Some(match (format >> 3, size) {
        // An unsigned value above the largest integer goes out as a real.
        (0, _) => i64::try_from(bits).map(Value::Integer).unwrap_or(Value::Real(bits as f64)),
        (1, _) => {
            let unused_bits = 64 - 8 * size as u32;
            Value::Integer(((bits << unused_bits) as i64) >> unused_bits)
        }
        (_, 4) => Value::Real(f32::from_bits(bits as u32) as f64),
        _ => Value::Real(f64::from_bits(bits)),
    })
}

// ---- reading ----

/// One item that a Glow message held. Why: the provider and the consumer act on each kind.
// An Element is 576 bytes, the others 65: a message holds a few items, read and dropped at once, so no box.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Element(Element),
    /// A command on the element at `path` (of `kind`; the root when the path is empty).
    Command { path: Vec<u32>, kind: Option<Kind>, command_number: i64, invocation: Option<(i32, Vec<Value>)> },
    InvocationResult { id: i32, success: bool, result: Vec<Value> },
    /// One entry of a StreamCollection: the new value of the stream `identifier`.
    Stream { identifier: i64, value: Value },
}

/// The largest number of warnings kept of one message. Why: a bad message must not fill the memory.
const WARNINGS_MAXIMUM: usize = 100;

/// What a Glow message held: the items that could be read, and a warning for each part that was skipped.
///
/// Why: one element that this reader does not know (a newer DTD) must not hide its siblings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decoded {
    pub items: Vec<Item>,
    pub warnings: Vec<String>,
}

impl Decoded {
    /// Adds a warning (at most `WARNINGS_MAXIMUM`). Why: each skipped part is told.
    fn warn(&mut self, warning: String) {
        if self.warnings.len() < WARNINGS_MAXIMUM {
            self.warnings.push(warning);
        }
    }
}

/// Reads a Glow message into items, each element with its whole path. Why: each message received.
///
/// Errors: the message is not BER, or not a Glow root. A part that cannot be read gives a warning.
pub fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    let (root_tlv, _) = ber::read(bytes).map_err(|read_error| read_error.to_string())?;
    if (root_tlv.class, root_tlv.tag) != (APPLICATION, ROOT) {
        return Err(format!("not a Glow root (tag {} class {})", root_tlv.tag, root_tlv.class));
    }
    let mut out = Decoded::default();
    for inner in root_tlv.kids() {
        match (inner.class, inner.tag) {
            (APPLICATION, ROOT_ELEMENT_COLLECTION) => {
                for wrapper in inner.kids() {
                    for element in wrapper.kids() {
                        walk(element, &[], None, &mut out);
                    }
                }
            }
            (APPLICATION, INVOCATION_RESULT) => out.items.push(result_of(inner)),
            (APPLICATION, STREAM_COLLECTION) => {
                for entry in inner.kids().iter().filter_map(|wrapper| wrapper.kids().first()) {
                    let identifier = entry.field(0).and_then(Tlv::as_integer);
                    match (identifier, entry.field(1).and_then(Value::of)) {
                        (Some(identifier), Some(value)) if (entry.class, entry.tag) == (APPLICATION, STREAM_ENTRY) => out.items.push(Item::Stream { identifier, value }),
                        _ => out.warn("a stream entry that cannot be read skipped".into()),
                    }
                }
            }
            _ => out.warn(format!("unknown root content (tag {} class {}) skipped", inner.tag, inner.class)),
        }
    }
    Ok(out)
}

/// Reads an InvocationResult. Why: `decode` uses it.
fn result_of(result_tlv: &Tlv) -> Item {
    Item::InvocationResult {
        id: result_tlv.field(0).and_then(Tlv::as_integer).unwrap_or(0) as i32,
        success: result_tlv.field(1).and_then(Tlv::as_boolean).unwrap_or(true),
        result: result_tlv.field(2).map(|tuple| tuple.kids().iter().filter_map(|wrapper| wrapper.kids().first().and_then(Value::of)).collect()).unwrap_or_default(),
    }
}

/// Reads one element (or command) under `parent`, and its children. Why: `decode` uses it for both forms.
fn walk(element_tlv: &Tlv, parent: &[u32], parent_kind: Option<Kind>, out: &mut Decoded) {
    let place = || if parent.is_empty() { "root".to_string() } else { parent.iter().map(u32::to_string).collect::<Vec<_>>().join(".") };
    if element_tlv.class != APPLICATION {
        out.warn(format!("under {}: an element of class {} skipped", place(), element_tlv.class));
        return;
    }
    let (kind, qualified) = match element_tlv.tag {
        NODE => (Kind::Node, false),
        QUALIFIED_NODE => (Kind::Node, true),
        PARAMETER => (Kind::Parameter, false),
        QUALIFIED_PARAMETER => (Kind::Parameter, true),
        MATRIX => (Kind::Matrix, false),
        QUALIFIED_MATRIX => (Kind::Matrix, true),
        FUNCTION => (Kind::Function, false),
        QUALIFIED_FUNCTION => (Kind::Function, true),
        TEMPLATE => (Kind::Template, false),
        QUALIFIED_TEMPLATE => (Kind::Template, true),
        COMMAND => {
            let Some(command_number) = element_tlv.field(0).and_then(Tlv::as_integer) else {
                out.warn(format!("under {}: a command without a number skipped", place()));
                return;
            };
            let invocation = element_tlv.field(2).map(|invocation_tlv| {
                let id = invocation_tlv.field(0).and_then(Tlv::as_integer).unwrap_or(0) as i32;
                let arguments = invocation_tlv.field(1).map(|tuple| tuple.kids().iter().filter_map(|wrapper| wrapper.kids().first().and_then(Value::of)).collect()).unwrap_or_default();
                (id, arguments)
            });
            out.items.push(Item::Command { path: parent.to_vec(), kind: parent_kind, command_number, invocation });
            return;
        }
        TARGET | SOURCE => return,
        other_tag => {
            out.warn(format!("under {}: an unknown element (application tag {other_tag}) skipped", place()));
            return;
        }
    };
    let path = if qualified {
        let Some(element_path) = element_tlv.field(0).and_then(Tlv::as_relative_oid).filter(|element_path| !element_path.is_empty()) else {
            out.warn(format!("under {}: a qualified element without a good path skipped", place()));
            return;
        };
        element_path
    } else {
        let number = element_tlv.field(0).and_then(Tlv::as_integer);
        let Some(number) = number.and_then(|number| u32::try_from(number).ok()) else {
            out.warn(format!("under {}: an element with the number {} skipped", place(), number.map_or("missing".to_string(), |number| number.to_string())));
            return;
        };
        let mut element_path = parent.to_vec();
        element_path.push(number);
        element_path
    };
    let mut element = Element::bare(kind, path.clone());
    if kind == Kind::Template {
        // The template's element is read apart: it is a definition, not an element of the tree.
        element.description = element_tlv.field(2).and_then(Tlv::as_text);
        if let Some(definition) = element_tlv.field(1) {
            let mut inside = Decoded::default();
            walk(definition, &path[..path.len() - 1], None, &mut inside);
            element.template = inside.items.into_iter().filter_map(|item| if let Item::Element(defined) = item { Some(defined) } else { None }).collect();
            for warning in inside.warnings {
                out.warn(warning);
            }
        }
        out.items.push(Item::Element(element));
        return;
    }
    if let Some(contents) = element_tlv.field(1) {
        let text_field = |field_number| contents.field(field_number).and_then(Tlv::as_text);
        let integer_field = |field_number| contents.field(field_number).and_then(Tlv::as_integer);
        let value_field = |field_number| contents.field(field_number).and_then(Value::of);
        element.identifier = text_field(0);
        element.description = text_field(1);
        let reference_field = |field_number| contents.field(field_number).and_then(Tlv::as_relative_oid);
        match kind {
            Kind::Node => {
                element.is_root = contents.field(2).and_then(Tlv::as_boolean);
                element.is_online = contents.field(3).and_then(Tlv::as_boolean);
                element.schema_identifiers = text_field(4);
                element.template_reference = reference_field(5);
            }
            Kind::Parameter => {
                element.value = value_field(2);
                element.minimum = value_field(3);
                element.maximum = value_field(4);
                element.access = integer_field(5);
                element.format = text_field(6);
                element.enumeration = text_field(7);
                element.factor = integer_field(8);
                element.formula = text_field(10);
                element.default_value = value_field(12);
                element.schema_identifiers = text_field(17);
                element.template_reference = reference_field(18);
                element.is_online = contents.field(9).and_then(Tlv::as_boolean);
                element.step = value_field(11);
                element.parameter_type = integer_field(13);
                element.stream_identifier = integer_field(14);
                element.stream_descriptor = contents.field(16).and_then(|description| Some((description.field(0)?.as_integer()?, description.field(1)?.as_integer()?)));
                if let Some(enumeration_collection) = contents.field(15) {
                    element.enum_map = enumeration_collection.kids().iter().filter_map(|wrapper| wrapper.kids().first()).filter_map(|pair| Some((pair.field(0)?.as_text()?, pair.field(1)?.as_integer()?))).collect();
                }
            }
            Kind::Matrix => {
                element.matrix_type = integer_field(2);
                element.addressing_mode = integer_field(3);
                element.target_count = integer_field(4);
                element.source_count = integer_field(5);
                element.maximum_total = integer_field(6);
                element.maximum_per_target = integer_field(7);
                element.parameters_location = contents.field(8).and_then(|location| location.as_relative_oid().map(ParametersLocation::BasePath).or_else(|| location.as_integer().map(ParametersLocation::Inline)));
                element.gain_parameter_number = integer_field(9);
                element.schema_identifiers = text_field(11);
                element.template_reference = reference_field(12);
                if let Some(label_collection) = contents.field(10) {
                    element.labels = label_collection.kids().iter().filter_map(|wrapper| wrapper.kids().first()).filter_map(|label| Some((label.field(0)?.as_relative_oid()?, label.field(1)?.as_text()?))).collect();
                }
            }
            Kind::Function => {
                let tuple = |tuple: &Tlv| tuple.kids().iter().filter_map(|wrapper| wrapper.kids().first()).map(|item| (item.field(0).and_then(Tlv::as_integer).unwrap_or(0), item.field(1).and_then(Tlv::as_text).unwrap_or_default())).collect();
                element.arguments = contents.field(2).map(tuple);
                element.result = contents.field(3).map(tuple);
                element.template_reference = reference_field(4);
            }
            Kind::Template => {}
        }
    }
    if kind == Kind::Matrix {
        let numbers = |collection: &Tlv| collection.kids().iter().filter_map(|wrapper| wrapper.kids().first()).filter_map(|item| item.field(0)?.as_integer()).map(|number| number as u32).collect();
        element.targets = element_tlv.field(3).map(numbers);
        element.sources = element_tlv.field(4).map(numbers);
        if let Some(connection_collection) = element_tlv.field(5) {
            element.connections = connection_collection
                .kids()
                .iter()
                .filter_map(|wrapper| wrapper.kids().first())
                .filter_map(|connection| {
                    Some(Connection {
                        target: connection.field(0)?.as_integer()? as u32,
                        sources: connection.field(1).and_then(Tlv::as_relative_oid).unwrap_or_default(),
                        operation: connection.field(2).and_then(Tlv::as_integer),
                        disposition: connection.field(3).and_then(Tlv::as_integer),
                    })
                })
                .collect();
        }
    }
    out.items.push(Item::Element(element));
    if let Some(child_collection) = element_tlv.field(2) {
        for wrapper in child_collection.kids() {
            for child in wrapper.kids() {
                walk(child, &path, Some(kind), out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the round trip of each kind, nested and qualified.
    #[test]
    fn elements_round_trip_nested_and_qualified() {
        let mut node = Element::new(Kind::Node, vec![1], "WBS Ember tree").described("the Tap");
        node.is_online = Some(true);
        let mut parameter = Element::new(Kind::Parameter, vec![1, 2], "level");
        parameter.value = Some(Value::Real(-3.5));
        parameter.minimum = Some(Value::Real(-20.0));
        parameter.access = Some(ACCESS_READ_WRITE);
        parameter.parameter_type = Some(TYPE_REAL);
        parameter.format = Some("%.1f dB".into());
        let mut enumerated = Element::new(Kind::Parameter, vec![1, 3], "mode");
        enumerated.value = Some(Value::Integer(1));
        enumerated.parameter_type = Some(TYPE_ENUM);
        enumerated.enum_map = vec![("A".into(), 0), ("B".into(), 1)];
        let mut function = Element::new(Kind::Function, vec![1, 4], "Post");
        function.arguments = Some(vec![(TYPE_STRING, "body".into())]);
        function.result = Some(vec![(TYPE_STRING, "answer".into())]);
        let mut matrix = Element::new(Kind::Matrix, vec![1, 5], "router");
        matrix.matrix_type = Some(MANY_TO_MANY);
        matrix.target_count = Some(2);
        matrix.source_count = Some(3);
        matrix.targets = Some(vec![1, 2]);
        matrix.sources = Some(vec![1, 2, 3]);
        matrix.labels = vec![(vec![1, 6], "Primary".into())];
        matrix.connections = vec![Connection { target: 1, sources: vec![2, 3], operation: None, disposition: Some(0) }];
        node.children = vec![parameter.clone(), enumerated.clone(), function.clone(), matrix.clone()];
        let bytes = root(vec![node.tlv(false)]);
        let items = decode(&bytes).unwrap().items;
        let read_elements: Vec<Element> = items.into_iter().filter_map(|item| if let Item::Element(element) = item { Some(element) } else { None }).collect();
        assert_eq!(read_elements.len(), 5);
        let mut bare_node = node.clone();
        bare_node.children.clear();
        assert_eq!(read_elements[0], bare_node);
        assert_eq!(read_elements[1], parameter);
        assert_eq!(read_elements[2], enumerated);
        assert_eq!(read_elements[3], function);
        assert_eq!(read_elements[4], matrix);
        // The qualified form.
        let items = decode(&elements(&[parameter.clone()])).unwrap().items;
        assert_eq!(items, vec![Item::Element(parameter)]);
    }

    /// Checks the commands, an invocation, its result and a connection change.
    #[test]
    fn commands_and_results() {
        assert_eq!(decode(&command(&[], Kind::Node, GET_DIRECTORY, None)).unwrap().items, vec![Item::Command { path: vec![], kind: None, command_number: GET_DIRECTORY, invocation: None }]);
        let commands = decode(&command(&[1, 2, 7], Kind::Node, GET_DIRECTORY, None)).unwrap().items;
        assert!(matches!(&commands[1], Item::Command { path, kind: Some(Kind::Node), command_number: GET_DIRECTORY, .. } if path == &vec![1, 2, 7]));
        let commands = decode(&command(&[1, 4], Kind::Function, INVOKE, Some((9, &[Value::Text("{}".into())])))).unwrap().items;
        assert!(matches!(&commands[1], Item::Command { command_number: INVOKE, invocation: Some((9, arguments)), .. } if arguments == &vec![Value::Text("{}".into())]));
        let results = decode(&invocation_result(9, false, &[Value::Text("no".into())])).unwrap().items;
        assert_eq!(results, vec![Item::InvocationResult { id: 9, success: false, result: vec![Value::Text("no".into())] }]);
        let changes = decode(&connect(&[2, 1], 3, &[4], OPERATION_CONNECT)).unwrap().items;
        assert!(matches!(&changes[0], Item::Element(element) if element.connections[0].sources == vec![4] && element.connections[0].operation == Some(OPERATION_CONNECT)));
    }

    /// Gives the paths of the elements read. Why: the tests check which elements came out.
    fn paths(decoded: &Decoded) -> Vec<(Kind, Vec<u32>)> {
        decoded.items.iter().filter_map(|item| if let Item::Element(element) = item { Some((element.kind, element.path.clone())) } else { None }).collect()
    }

    /// Checks that a template is read, and that an unknown element at the root drops only itself (issue #2).
    #[test]
    fn a_template_is_read_and_an_unknown_root_element_is_skipped() {
        let mut template = Element::bare(Kind::Template, vec![1, 9]);
        template.description = Some("a strip".into());
        let mut strip = Element::new(Kind::Node, vec![1, 9], "strip");
        strip.is_online = Some(true);
        template.template = vec![strip, Element::new(Kind::Parameter, vec![1, 9, 1], "gain")];
        let unknown = Tlv::application(99, vec![Tlv::context_field(0, Tlv::integer(1))]);
        let node = Element::new(Kind::Node, vec![1], "node");
        let parameter = Element::new(Kind::Parameter, vec![2], "gain");
        let decoded = decode(&root(vec![template.tlv(true), unknown, node.tlv(true), parameter.tlv(true)])).unwrap();
        assert_eq!(decoded.items, vec![Item::Element(template), Item::Element(node), Item::Element(parameter)]);
        assert_eq!(decoded.warnings.len(), 1, "{:?}", decoded.warnings);
    }

    /// Checks that an unknown element, a bad number, another class and unknown root content drop only themselves (issue #2).
    #[test]
    fn a_bad_element_does_not_drop_its_siblings() {
        let parameter = |number: u32| Element::new(Kind::Parameter, vec![1, number], "gain");
        let children = |middle: Tlv| {
            let mut node = Element::new(Kind::Node, vec![1], "node").tlv(false);
            if let ber::TlvValue::Constructed(fields) = &mut node.value {
                fields.push(Tlv::context_field(2, collection(vec![parameter(1).tlv(false), middle, parameter(3).tlv(false)])));
            }
            decode(&root(vec![node])).unwrap()
        };
        let negative = Tlv::application(PARAMETER, vec![Tlv::context_field(0, Tlv::integer(-1))]);
        for middle in [Tlv::application(99, Vec::new()), negative, Tlv::integer(5), Tlv::application(QUALIFIED_NODE, Vec::new()), Tlv::application(COMMAND, Vec::new())] {
            let decoded = children(middle);
            assert_eq!(paths(&decoded), [(Kind::Node, vec![1]), (Kind::Parameter, vec![1, 1]), (Kind::Parameter, vec![1, 3])]);
            assert_eq!(decoded.warnings.len(), 1, "{:?}", decoded.warnings);
        }
        let message = Tlv::application(ROOT, vec![Tlv::application(77, Vec::new())]).encode();
        assert_eq!(decode(&message).unwrap().warnings.len(), 1);
        assert!(decode(&Tlv::application(NODE, Vec::new()).encode()).is_err());
    }

    /// Checks each of the 18 stream formats, a negative value, an offset and the end of the octets (issue #4).
    #[test]
    fn stream_values_read_in_each_format() {
        let unsigned: u64 = 0x0102_0304_0506_0708;
        for (format, size) in [(0, 1), (2, 2), (4, 4), (6, 8), (8, 1), (10, 2), (12, 4), (14, 8)] {
            // The value is the last `size` bytes of the pattern.
            let big = unsigned.to_be_bytes()[8 - size..].to_vec();
            let expected = Some(Value::Integer((unsigned & (u64::MAX >> (64 - 8 * size))) as i64));
            let mut padded = vec![0xEE; 3];
            padded.extend(&big);
            assert_eq!(stream_value(format, 3, &padded), expected, "format {format}");
            if size > 1 {
                let little: Vec<u8> = big.iter().rev().copied().collect();
                assert_eq!(stream_value(format + 1, 0, &little), expected, "format {}", format + 1);
            }
        }
        for (format, size) in [(8, 1), (10, 2), (12, 4), (14, 8)] {
            assert_eq!(stream_value(format, 0, &vec![0xFF; size]), Some(Value::Integer(-1)), "format {format}");
            // The same bytes unsigned; 64 bits are above the largest integer.
            let all_ones = u64::MAX >> (64 - 8 * size);
            assert_eq!(stream_value(format - 8, 0, &vec![0xFF; size]), Some(i64::try_from(all_ones).map(Value::Integer).unwrap_or(Value::Real(all_ones as f64))), "format {}", format - 8);
        }
        assert_eq!(stream_value(20, 0, &(-1.5f32).to_be_bytes()), Some(Value::Real(-1.5)));
        assert_eq!(stream_value(21, 0, &(-1.5f32).to_le_bytes()), Some(Value::Real(-1.5)));
        assert_eq!(stream_value(22, 0, &(0.1f64).to_be_bytes()), Some(Value::Real(0.1)));
        assert_eq!(stream_value(23, 0, &(0.1f64).to_le_bytes()), Some(Value::Real(0.1)));
        assert_eq!(stream_value(21, 1, &[0; 4]), None);
        assert_eq!(stream_value(21, -1, &[0; 8]), None);
        assert_eq!(stream_value(1, 0, &[0; 8]), None);
        assert_eq!((0..32).filter(|format| stream_size(*format).is_some()).count(), 18);
    }

    /// Checks the round trip of the factor, formula, default and schema fields of each kind, and the JSON of a factor (issue #5).
    #[test]
    fn the_other_fields_round_trip() {
        let mut gain = Element::new(Kind::Parameter, vec![1, 1], "gain");
        gain.parameter_type = Some(TYPE_INTEGER);
        gain.value = Some(Value::Integer(-640));
        gain.factor = Some(32);
        gain.formula = Some("$/32\n$*32".into());
        gain.default_value = Some(Value::Integer(-640));
        gain.schema_identifiers = Some("de.example.gain\nde.example.level".into());
        gain.template_reference = Some(vec![9, 1]);
        let mut node = Element::new(Kind::Node, vec![1, 2], "strip");
        node.is_root = Some(true);
        node.is_online = Some(true);
        node.schema_identifiers = Some("de.example.strip".into());
        node.template_reference = Some(vec![9, 2]);
        let mut matrix = Element::new(Kind::Matrix, vec![1, 3], "mixer");
        matrix.parameters_location = Some(ParametersLocation::BasePath(vec![1, 4]));
        matrix.gain_parameter_number = Some(1);
        matrix.schema_identifiers = Some("de.example.matrix".into());
        matrix.template_reference = Some(vec![9, 3]);
        let mut inline = matrix.clone();
        inline.path = vec![1, 5];
        inline.parameters_location = Some(ParametersLocation::Inline(7));
        let mut function = Element::new(Kind::Function, vec![1, 6], "reset");
        function.template_reference = Some(vec![9, 4]);
        let sent = [gain.clone(), node, matrix, inline, function];
        let decoded = decode(&elements(&sent)).unwrap();
        assert_eq!(decoded.items, sent.into_iter().map(Item::Element).collect::<Vec<_>>());
        let gain_json = gain.json();
        assert_eq!((&gain_json["factor"], &gain_json["default"], &gain_json["formula"]), (&json!(32), &json!(-640), &json!("$/32\n$*32")));
    }

    /// Checks that a JSON value of the wrong type gives no value (issue #7).
    #[test]
    fn a_value_that_does_not_fit_is_refused() {
        for (value, parameter_type) in [(json!("abc"), TYPE_INTEGER), (json!(true), TYPE_INTEGER), (json!(null), TYPE_INTEGER), (json!("abc"), TYPE_REAL), (json!("abc"), TYPE_BOOLEAN), (json!("0g"), TYPE_OCTETS), (json!("abc"), TYPE_OCTETS), (json!(1e300), TYPE_INTEGER)] {
            assert_eq!(Value::from_json(&value, Some(parameter_type)), None, "{value} as {}", type_name(parameter_type));
        }
        assert_eq!(Value::from_json(&json!("off"), Some(TYPE_BOOLEAN)), Some(Value::Boolean(false)));
        assert_eq!(Value::from_json(&json!("0a ff"), Some(TYPE_OCTETS)), Some(Value::Octets(vec![10, 255])));
        assert_eq!(Value::from_json(&json!(null), Some(TYPE_TRIGGER)), Some(Value::Null));
    }
}
