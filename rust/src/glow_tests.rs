// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The tests of glow.rs, in their own file so that both stay readable.

use super::*;

/// Checks the round trip of each kind, nested and qualified.
#[test]
fn elements_round_trip_nested_and_qualified() {
    let mut node = Element::new(Kind::Node, vec![1], "WBS Ember tree").described("the Tap");
    node.contents = Contents::Node(NodeContents { is_online: Some(true), ..NodeContents::default() });
    let mut parameter = Element::new(Kind::Parameter, vec![1, 2], "level");
    parameter.contents = Contents::Parameter(ParameterContents {
        value: Some(Value::Real(-3.5)),
        minimum: Some(Value::Real(-20.0)),
        access: Some(ACCESS_READ_WRITE),
        parameter_type: Some(TYPE_REAL),
        format: Some("%.1f dB".into()),
        ..ParameterContents::default()
    });
    let mut enumerated = Element::new(Kind::Parameter, vec![1, 3], "mode");
    enumerated.contents = Contents::Parameter(ParameterContents { value: Some(Value::Integer(1)), parameter_type: Some(TYPE_ENUM), enum_map: vec![("A".into(), 0), ("B".into(), 1)], ..ParameterContents::default() });
    let mut function = Element::new(Kind::Function, vec![1, 4], "Post");
    function.contents = Contents::Function(FunctionContents { arguments: Some(vec![(TYPE_STRING, "body".into())]), result: Some(vec![(TYPE_STRING, "answer".into())]) });
    let mut matrix = Element::new(Kind::Matrix, vec![1, 5], "router");
    matrix.contents = Contents::Matrix(MatrixContents {
        matrix_type: Some(MANY_TO_MANY),
        target_count: Some(2),
        source_count: Some(3),
        targets: Some(vec![1, 2]),
        sources: Some(vec![1, 2, 3]),
        labels: vec![(vec![1, 6], "Primary".into())],
        connections: vec![Connection { target: 1, sources: vec![2, 3], operation: None, disposition: Some(0) }],
        ..MatrixContents::default()
    });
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
    assert!(matches!(&changes[0], Item::Element(element) if element.matrix().is_some_and(|matrix| matrix.connections[0].sources == vec![4] && matrix.connections[0].operation == Some(OPERATION_CONNECT))));
}

/// Gives the paths of the elements read. Why: the tests check which elements came out.
fn paths(decoded: &Decoded) -> Vec<(Kind, Vec<u32>)> {
    decoded.items.iter().filter_map(|item| if let Item::Element(element) = item { Some((element.kind(), element.path.clone())) } else { None }).collect()
}

/// Checks that a template is read, and that an unknown element at the root drops only itself (issue #2).
#[test]
fn a_template_is_read_and_an_unknown_root_element_is_skipped() {
    let mut template = Element::bare(Kind::Template, vec![1, 9]);
    template.description = Some("a strip".into());
    let mut strip = Element::new(Kind::Node, vec![1, 9], "strip");
    strip.contents = Contents::Node(NodeContents { is_online: Some(true), ..NodeContents::default() });
    template.contents = Contents::Template(TemplateContents { elements: vec![strip, Element::new(Kind::Parameter, vec![1, 9, 1], "gain")] });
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

/// Checks the round trip of the factor, formula, default and schema fields of each kind, and the JSON (JavaScript Object Notation) of a factor (issue #5).
#[test]
fn the_other_fields_round_trip() {
    let mut gain = Element::new(Kind::Parameter, vec![1, 1], "gain");
    gain.contents = Contents::Parameter(ParameterContents {
        parameter_type: Some(TYPE_INTEGER),
        value: Some(Value::Integer(-640)),
        factor: Some(32),
        formula: Some("$/32\n$*32".into()),
        default_value: Some(Value::Integer(-640)),
        schema_identifiers: Some("de.example.gain\nde.example.level".into()),
        ..ParameterContents::default()
    });
    gain.template_reference = Some(vec![9, 1]);
    let mut node = Element::new(Kind::Node, vec![1, 2], "strip");
    node.contents = Contents::Node(NodeContents { is_root: Some(true), is_online: Some(true), schema_identifiers: Some("de.example.strip".into()) });
    node.template_reference = Some(vec![9, 2]);
    let mut matrix = Element::new(Kind::Matrix, vec![1, 3], "mixer");
    matrix.contents = Contents::Matrix(MatrixContents {
        parameters_location: Some(ParametersLocation::BasePath(vec![1, 4])),
        gain_parameter_number: Some(1),
        schema_identifiers: Some("de.example.matrix".into()),
        ..MatrixContents::default()
    });
    matrix.template_reference = Some(vec![9, 3]);
    let mut inline = matrix.clone();
    inline.path = vec![1, 5];
    inline.matrix_to_change().unwrap().parameters_location = Some(ParametersLocation::Inline(7));
    let mut function = Element::new(Kind::Function, vec![1, 6], "reset");
    function.template_reference = Some(vec![9, 4]);
    let sent = [gain.clone(), node, matrix, inline, function];
    let decoded = decode(&elements(&sent)).unwrap();
    assert_eq!(decoded.items, sent.into_iter().map(Item::Element).collect::<Vec<_>>());
    let gain_json = gain.json();
    assert_eq!((&gain_json["factor"], &gain_json["default"], &gain_json["formula"]), (&json!(32), &json!(-640), &json!("$/32\n$*32")));
}

/// Checks that a second element of the same kind changes only the fields that it carries, for each kind.
#[test]
fn a_partial_element_changes_only_what_it_carries() {
    let connection = |target: u32, source: u32| Connection { target, sources: vec![source], operation: None, disposition: None };
    let template_of = |identifier: &str| Contents::Template(TemplateContents { elements: vec![Element::new(Kind::Node, vec![9], identifier)] });
    // (the contents held, the contents received, the contents expected)
    let cases = [
        (
            Contents::Node(NodeContents { is_root: Some(true), is_online: Some(false), ..NodeContents::default() }),
            Contents::Node(NodeContents { is_online: Some(true), ..NodeContents::default() }),
            Contents::Node(NodeContents { is_root: Some(true), is_online: Some(true), ..NodeContents::default() }),
        ),
        (
            Contents::Parameter(ParameterContents { value: Some(Value::Integer(1)), minimum: Some(Value::Integer(0)), enum_map: vec![("A".into(), 0)], ..ParameterContents::default() }),
            Contents::Parameter(ParameterContents { value: Some(Value::Integer(2)), ..ParameterContents::default() }),
            Contents::Parameter(ParameterContents { value: Some(Value::Integer(2)), minimum: Some(Value::Integer(0)), enum_map: vec![("A".into(), 0)], ..ParameterContents::default() }),
        ),
        (
            Contents::Matrix(MatrixContents { matrix_type: Some(ONE_TO_ONE), labels: vec![(vec![1], "Primary".into())], connections: vec![connection(1, 1), connection(3, 3)], ..MatrixContents::default() }),
            Contents::Matrix(MatrixContents { matrix_type: Some(MANY_TO_MANY), target_count: Some(4), connections: vec![connection(3, 4), connection(2, 2)], ..MatrixContents::default() }),
            Contents::Matrix(MatrixContents { matrix_type: Some(MANY_TO_MANY), target_count: Some(4), labels: vec![(vec![1], "Primary".into())], connections: vec![connection(1, 1), connection(2, 2), connection(3, 4)], ..MatrixContents::default() }),
        ),
        (
            Contents::Function(FunctionContents { arguments: Some(vec![(TYPE_STRING, "body".into())]), result: None }),
            Contents::Function(FunctionContents { arguments: None, result: Some(vec![(TYPE_STRING, "answer".into())]) }),
            Contents::Function(FunctionContents { arguments: Some(vec![(TYPE_STRING, "body".into())]), result: Some(vec![(TYPE_STRING, "answer".into())]) }),
        ),
        (template_of("strip"), Contents::empty(Kind::Template), template_of("strip")),
        (template_of("strip"), template_of("bus"), template_of("bus")),
    ];
    for (mut held, received, expected) in cases {
        held.update(&received);
        assert_eq!(held, expected);
    }
    // Contents of another kind replace the old ones whole.
    let mut held = Contents::Parameter(ParameterContents { value: Some(Value::Integer(1)), ..ParameterContents::default() });
    held.update(&Contents::empty(Kind::Node));
    assert_eq!(held, Contents::empty(Kind::Node));
}

/// Checks that the JSON has the fields that more than one kind carries, for each kind that carries them.
#[test]
fn the_shared_fields_are_in_the_json_of_each_kind() {
    let schema = || Some("de.example.schema".to_string());
    for contents in [
        Contents::Node(NodeContents { schema_identifiers: schema(), ..NodeContents::default() }),
        Contents::Parameter(ParameterContents { schema_identifiers: schema(), ..ParameterContents::default() }),
        Contents::Matrix(MatrixContents { schema_identifiers: schema(), ..MatrixContents::default() }),
    ] {
        assert_eq!(Element::with_contents(vec![1], "element", contents).json()["schemaIdentifiers"], json!("de.example.schema"));
    }
    for contents in [
        Contents::Node(NodeContents { is_online: Some(false), ..NodeContents::default() }),
        Contents::Parameter(ParameterContents { is_online: Some(false), ..ParameterContents::default() }),
    ] {
        assert_eq!(Element::with_contents(vec![1], "element", contents).json()["isOnline"], json!(false));
    }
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

/// An element with a path longer than any tree is skipped with its children, and the message still reads.
#[test]
fn a_path_without_end_is_skipped() {
    let mut node = Element::new(Kind::Node, vec![1; 5_000], "deep");
    node.children = vec![Element::new(Kind::Parameter, vec![1; 5_001], "level")];
    let decoded = decode(&elements(&[node, Element::new(Kind::Node, vec![1; 64], "good")])).unwrap();
    let paths: Vec<usize> = decoded.items.iter().filter_map(|item| if let Item::Element(element) = item { Some(element.path.len()) } else { None }).collect();
    assert_eq!(paths, [64]);
}
