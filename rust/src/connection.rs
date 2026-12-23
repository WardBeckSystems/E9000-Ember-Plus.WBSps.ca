// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! One consumer connection to an Ember+ provider (for the viewer and the tester): S101 in and out, the provider's
//! keep-alives answered, the messages decoded, and the tree that it told of, kept by path.
//!
//! Why a separate file: the consumer side of the protocol is one job. The viewer (viewer.rs) and the tester
//! (tester.rs) both use it.

use crate::glow::{self, Element, Item, Kind, Value};
use crate::s101::{self, Decoder, Message};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

/// The longest time that one write can make no progress. Why: a provider that stops reading must give an error, not a blocked thread.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// A consumer connection and what it learned. Why: the viewer and the tester need the tree and the counts.
pub struct ConsumerConnection {
    stream: TcpStream,
    pub decoder: Decoder,
    /// Each element known, by path.
    pub tree: BTreeMap<Vec<u32>, Element>,
    /// The directories asked (path → when), and the time each took to answer.
    pub asked: BTreeMap<Vec<u32>, Instant>,
    pub answered: BTreeMap<Vec<u32>, Duration>,
    /// The parameters of each stream, by stream identifier.
    pub streams: BTreeMap<i64, BTreeSet<Vec<u32>>>,
    /// The shortest octet stream entry received of each stream identifier, in bytes.
    pub stream_lengths: BTreeMap<i64, usize>,
    /// The invocation results: id → (success, result).
    pub results: BTreeMap<i32, (bool, Vec<Value>)>,
    pub keepalive_sent: Option<Instant>,
    /// The first keep-alive request sent since the provider was last heard.
    unanswered_since: Option<Instant>,
    pub keepalive_round_trip: Option<Duration>,
    pub messages: u64,
    pub decode_errors: Vec<String>,
    /// The parts of messages that were skipped (the rest of each message was read).
    pub decode_warnings: Vec<String>,
    pub bytes_in: u64,
    next_invocation: i32,
}

/// Gives "host:port" (the port 9000 when there is no port). Why: the user can type a host only.
pub fn address_of(typed: &str) -> String {
    let address = typed.trim().trim_start_matches("tcp://").trim_end_matches('/');
    if address.rsplit_once(':').is_some_and(|(_, port)| port.parse::<u16>().is_ok()) {
        address.to_string()
    } else {
        format!("{address}:9000")
    }
}

impl ConsumerConnection {
    /// Opens a TCP (Transmission Control Protocol) connection to `typed_address` in at most `timeout`. Why: each viewer and test needs its own connection.
    pub fn open(typed_address: &str, timeout: Duration) -> Result<ConsumerConnection, String> {
        let address = address_of(typed_address);
        let socket_address = address.to_socket_addrs().map_err(|error| format!("{address}: {error}"))?.next().ok_or(format!("{address}: no address"))?;
        let stream = TcpStream::connect_timeout(&socket_address, timeout).map_err(|error| format!("{address}: {error}"))?;
        stream.set_nodelay(true).ok();
        stream.set_write_timeout(Some(WRITE_TIMEOUT)).map_err(|error| format!("{address}: {error}"))?;
        Ok(ConsumerConnection {
            stream, decoder: Decoder::default(), tree: BTreeMap::new(), asked: BTreeMap::new(), answered: BTreeMap::new(), results: BTreeMap::new(),
            streams: BTreeMap::new(), stream_lengths: BTreeMap::new(), keepalive_sent: None, unanswered_since: None, keepalive_round_trip: None, messages: 0, decode_errors: Vec::new(), decode_warnings: Vec::new(), bytes_in: 0, next_invocation: 1,
        })
    }

    /// Sends a Glow payload in S101 frames. Why: each command and write goes out so.
    fn send(&mut self, payload: &[u8]) -> Result<(), String> {
        for frame in s101::ember_frames(payload) {
            self.write(&frame)?;
        }
        Ok(())
    }

    /// Writes bytes to the provider. Why: each write has the same time limit and error.
    ///
    /// Errors: the connection is lost, or the provider took no data for `WRITE_TIMEOUT`. A frame can then be cut, so the
    /// connection must be dropped.
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.stream.write_all(bytes).map_err(|error| match error.kind() {
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => "the provider stopped taking data".to_string(),
            _ => error.to_string(),
        })
    }

    /// Sends a keep-alive request and notes the time. Why: the keep-alive time shows that the provider is alive.
    pub fn keepalive(&mut self) -> Result<(), String> {
        let now = Instant::now();
        self.keepalive_sent = Some(now);
        self.unanswered_since.get_or_insert(now);
        self.write(&s101::keepalive_request())
    }

    /// True when a keep-alive request is out and nothing at all came from the provider for `limit` since.
    ///
    /// Why: a provider that lost power sends no end of connection. Any byte is a sign of life, so a provider that is busy
    /// sending a big tree is not cut off.
    pub fn keepalive_overdue(&self, limit: Duration) -> bool {
        self.unanswered_since.is_some_and(|since| since.elapsed() > limit)
    }

    /// Sends GetDirectory on `path` (the root when empty). Why: the walk asks each node for its children.
    pub fn get_directory(&mut self, path: &[u32]) -> Result<(), String> {
        let kind = self.tree.get(path).map(|element| element.kind).unwrap_or(Kind::Node);
        self.asked.insert(path.to_vec(), Instant::now());
        self.send(&glow::command(path, kind, glow::GET_DIRECTORY, None))
    }

    /// Sends Subscribe or Unsubscribe on `path`. Why: a consumer can ask for the changes of a parameter.
    pub fn subscribe(&mut self, path: &[u32], on: bool) -> Result<(), String> {
        let kind = self.tree.get(path).map(|element| element.kind).unwrap_or(Kind::Parameter);
        self.send(&glow::command(path, kind, if on { glow::SUBSCRIBE } else { glow::UNSUBSCRIBE }, None))
    }

    /// Sends a new value for the parameter at `path`. Why: the viewer sets parameters.
    pub fn set(&mut self, path: &[u32], value: Value) -> Result<(), String> {
        let mut element = Element::bare(Kind::Parameter, path.to_vec());
        element.value = Some(value);
        self.send(&glow::elements(&[element]))
    }

    /// Sends a connection change of the matrix at `path`. Why: the viewer changes crosspoints.
    pub fn connect(&mut self, path: &[u32], target: u32, sources: &[u32], operation: i64) -> Result<(), String> {
        self.send(&glow::connect(path, target, sources, operation))
    }

    /// Invokes the function at `path`. Gives the id of the invocation. Why: the result comes later with that id.
    pub fn invoke(&mut self, path: &[u32], arguments: &[Value]) -> Result<i32, String> {
        let id = self.next_invocation;
        self.next_invocation += 1;
        self.send(&glow::command(path, Kind::Function, glow::INVOKE, Some((id, arguments))))?;
        Ok(id)
    }

    /// Reads for at most `wait`. Gives the elements that came, and adds them to the tree. Answers the keep-alives.
    ///
    /// Why: the viewer and the tester call it in a loop. Errors: the provider closed the connection.
    pub fn pump(&mut self, wait: Duration) -> Result<Vec<Element>, String> {
        self.stream.set_read_timeout(Some(wait.max(Duration::from_millis(1)))).ok();
        let mut buffer = [0u8; 16384];
        let byte_count = match self.stream.read(&mut buffer) {
            Ok(0) => return Err("the provider closed the connection".into()),
            Ok(byte_count) => byte_count,
            Err(error) if matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Ok(Vec::new()),
            Err(error) => return Err(error.to_string()),
        };
        self.bytes_in += byte_count as u64;
        self.unanswered_since = None;
        let mut got = Vec::new();
        for message in self.decoder.push(&buffer[..byte_count]) {
            match message {
                Message::Oversized => return Err(format!("a message over {} bytes: closed", s101::MAXIMUM_MESSAGE)),
                Message::KeepaliveRequest => {
                    self.write(&s101::keepalive_response())?;
                }
                Message::KeepaliveResponse => {
                    if let Some(sent_at) = self.keepalive_sent.take() {
                        self.keepalive_round_trip = Some(sent_at.elapsed());
                    }
                }
                Message::Ember(payload) => {
                    self.messages += 1;
                    match glow::decode(&payload) {
                        Ok(decoded) => {
                            let room = 20usize.saturating_sub(self.decode_warnings.len());
                            self.decode_warnings.extend(decoded.warnings.into_iter().take(room));
                            for item in decoded.items {
                                match item {
                                    Item::Element(element) => {
                                        got.push(element.clone());
                                        self.merge(element);
                                    }
                                    Item::InvocationResult { id, success, result } => {
                                        self.results.insert(id, (success, result));
                                    }
                                    Item::Stream { identifier, value } => self.stream(identifier, value),
                                    Item::Command { .. } => {}
                                }
                            }
                        }
                        Err(error) => {
                            if self.decode_errors.len() < 20 {
                                self.decode_errors.push(error);
                            }
                        }
                    }
                }
            }
        }
        // A directory is answered when an element at it or below it came.
        for element in &got {
            for depth in 0..=element.path.len() {
                let prefix = &element.path[..depth];
                if let Some(asked_at) = self.asked.get(prefix) {
                    self.answered.entry(prefix.to_vec()).or_insert_with(|| asked_at.elapsed());
                }
            }
        }
        Ok(got)
    }

    /// Adds an element to the tree. The new fields replace the old fields.
    ///
    /// Why: a provider can send only the fields that changed.
    fn merge(&mut self, element: Element) {
        if let Some(identifier) = element.stream_identifier {
            // A parameter is in one stream only.
            for paths in self.streams.values_mut() {
                paths.remove(&element.path);
            }
            self.streams.entry(identifier).or_default().insert(element.path.clone());
        }
        let Some(old) = self.tree.get_mut(&element.path) else {
            self.tree.insert(element.path.clone(), element);
            return;
        };
        // A node that comes online was not walked: what was asked while it was offline does not count.
        if old.is_online == Some(false) && element.is_online == Some(true) {
            self.asked.remove(&element.path);
            self.answered.remove(&element.path);
        }
        macro_rules! over {
            ($($field:ident),*) => { $( if element.$field.is_some() { old.$field = element.$field.clone(); } )* };
        }
        if !element.template.is_empty() {
            old.template = element.template.clone();
        }
        over!(identifier, description, is_online, is_root, schema_identifiers, template_reference, factor, formula, default_value, parameters_location, gain_parameter_number, value, minimum, maximum, access, format, enumeration, step, parameter_type, stream_identifier, stream_descriptor, matrix_type, addressing_mode, target_count, source_count, maximum_total, maximum_per_target, targets, sources, arguments, result);
        if !element.enum_map.is_empty() {
            old.enum_map = element.enum_map.clone();
        }
        if !element.labels.is_empty() {
            old.labels = element.labels.clone();
        }
        // Connections: each target in the message replaces that target's connection.
        for connection in &element.connections {
            old.connections.retain(|kept| kept.target != connection.target);
            old.connections.push(connection.clone());
        }
        old.connections.sort_by_key(|connection| connection.target);
        old.kind = element.kind;
    }

    /// Sets the value of each parameter of a stream from one stream entry.
    ///
    /// Why: fast values (meters) come so. An integer, real or boolean entry is the value itself. An octet entry holds the
    /// values of several parameters, each in the format and at the offset of its stream descriptor.
    fn stream(&mut self, identifier: i64, value: Value) {
        if let Value::Octets(octets) = &value {
            let shortest = self.stream_lengths.entry(identifier).or_insert(octets.len());
            *shortest = (*shortest).min(octets.len());
        }
        for path in self.streams.get(&identifier).into_iter().flatten() {
            let Some(element) = self.tree.get_mut(path) else { continue };
            let new_value = match (&value, element.stream_descriptor) {
                (Value::Octets(octets), Some((format, offset))) => glow::stream_value(format, offset, octets),
                // Octets with no descriptor are the value of an octet parameter only.
                (Value::Octets(_), None) if element.parameter_type != Some(glow::TYPE_OCTETS) => None,
                _ => Some(value.clone()),
            };
            if new_value.is_some() {
                element.value = new_value;
            }
        }
    }

    /// Gives the nodes (and matrices) known whose directory was not asked, apart from the offline ones. Why: the tester
    /// walks the whole tree; an offline node need not answer.
    pub fn unwalked(&self) -> Vec<Vec<u32>> {
        self.tree.values().filter(|element| matches!(element.kind, Kind::Node | Kind::Matrix) && !self.asked.contains_key(&element.path) && !self.offline(&element.path)).map(|element| element.path.clone()).collect()
    }

    /// True when the element at `path`, or a node above it, is offline. Why: all below an offline node is offline.
    pub fn offline(&self, path: &[u32]) -> bool {
        (1..=path.len()).any(|depth| self.tree.get(&path[..depth]).is_some_and(|element| element.is_online == Some(false)))
    }
}
