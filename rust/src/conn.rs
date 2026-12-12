// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! One consumer connection to an Ember+ provider (the viewer's and the tester's): S101 in and out, the provider's
//! keep-alives answered, what came in decoded, the tree it told of kept by path.

use crate::glow::{self, Element, Item, Kind, Value};
use crate::s101::{self, Decoder, Msg};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

pub struct Conn {
    s: TcpStream,
    pub dec: Decoder,
    pub tree: BTreeMap<Vec<u32>, Element>,
    /// directories asked (path → when), and answered
    pub asked: BTreeMap<Vec<u32>, Instant>,
    pub answered: BTreeMap<Vec<u32>, Duration>,
    pub results: BTreeMap<i32, (bool, Vec<Value>)>,
    pub keepalive_sent: Option<Instant>,
    pub keepalive_rtt: Option<Duration>,
    pub messages: u64,
    pub decode_errors: Vec<String>,
    pub bytes_in: u64,
    next_invocation: i32,
}

/// "host:port" (the port 9000 when left out).
pub fn addr_of(a: &str) -> String {
    let a = a.trim().trim_start_matches("tcp://").trim_end_matches('/');
    if a.rsplit_once(':').is_some_and(|(_, p)| p.parse::<u16>().is_ok()) {
        a.to_string()
    } else {
        format!("{a}:9000")
    }
}

impl Conn {
    pub fn open(addr: &str, timeout: Duration) -> Result<Conn, String> {
        let a = addr_of(addr);
        let sa = a.to_socket_addrs().map_err(|e| format!("{a}: {e}"))?.next().ok_or(format!("{a}: no address"))?;
        let s = TcpStream::connect_timeout(&sa, timeout).map_err(|e| format!("{a}: {e}"))?;
        s.set_nodelay(true).ok();
        Ok(Conn {
            s, dec: Decoder::default(), tree: BTreeMap::new(), asked: BTreeMap::new(), answered: BTreeMap::new(), results: BTreeMap::new(),
            keepalive_sent: None, keepalive_rtt: None, messages: 0, decode_errors: Vec::new(), bytes_in: 0, next_invocation: 1,
        })
    }

    fn send(&mut self, payload: &[u8]) -> Result<(), String> {
        for f in s101::ember_frames(payload) {
            self.s.write_all(&f).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn keepalive(&mut self) -> Result<(), String> {
        self.keepalive_sent = Some(Instant::now());
        self.s.write_all(&s101::keepalive_request()).map_err(|e| e.to_string())
    }

    /// GetDirectory on `path` (the root when empty).
    pub fn get_directory(&mut self, path: &[u32]) -> Result<(), String> {
        let kind = self.tree.get(path).map(|e| e.kind).unwrap_or(Kind::Node);
        self.asked.insert(path.to_vec(), Instant::now());
        self.send(&glow::command(path, kind, glow::GET_DIRECTORY, None))
    }

    pub fn subscribe(&mut self, path: &[u32], on: bool) -> Result<(), String> {
        let kind = self.tree.get(path).map(|e| e.kind).unwrap_or(Kind::Parameter);
        self.send(&glow::command(path, kind, if on { glow::SUBSCRIBE } else { glow::UNSUBSCRIBE }, None))
    }

    pub fn set(&mut self, path: &[u32], v: Value) -> Result<(), String> {
        let mut e = Element::bare(Kind::Parameter, path.to_vec());
        e.value = Some(v);
        self.send(&glow::elements(&[e]))
    }

    pub fn connect(&mut self, path: &[u32], target: u32, sources: &[u32], op: i64) -> Result<(), String> {
        self.send(&glow::connect(path, target, sources, op))
    }

    /// Invoke the function at `path`: the invocation's id.
    pub fn invoke(&mut self, path: &[u32], args: &[Value]) -> Result<i32, String> {
        let id = self.next_invocation;
        self.next_invocation += 1;
        self.send(&glow::command(path, Kind::Function, glow::INVOKE, Some((id, args))))?;
        Ok(id)
    }

    /// Read for up to `wait`: the elements that came in (the tree updated with them).
    pub fn pump(&mut self, wait: Duration) -> Result<Vec<Element>, String> {
        self.s.set_read_timeout(Some(wait.max(Duration::from_millis(1)))).ok();
        let mut buf = [0u8; 16384];
        let n = match self.s.read(&mut buf) {
            Ok(0) => return Err("the provider closed the connection".into()),
            Ok(n) => n,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Ok(Vec::new()),
            Err(e) => return Err(e.to_string()),
        };
        self.bytes_in += n as u64;
        let mut got = Vec::new();
        for m in self.dec.push(&buf[..n]) {
            match m {
                Msg::KeepaliveRequest => {
                    self.s.write_all(&s101::keepalive_response()).map_err(|e| e.to_string())?;
                }
                Msg::KeepaliveResponse => {
                    if let Some(t) = self.keepalive_sent.take() {
                        self.keepalive_rtt = Some(t.elapsed());
                    }
                }
                Msg::Ember(p) => {
                    self.messages += 1;
                    match glow::decode(&p) {
                        Ok(items) => {
                            for it in items {
                                match it {
                                    Item::Element(e) => {
                                        got.push(e.clone());
                                        self.merge(e);
                                    }
                                    Item::InvocationResult { id, success, result } => {
                                        self.results.insert(id, (success, result));
                                    }
                                    Item::Command { .. } => {}
                                }
                            }
                        }
                        Err(e) => {
                            if self.decode_errors.len() < 20 {
                                self.decode_errors.push(e);
                            }
                        }
                    }
                }
            }
        }
        // a directory is answered when anything under (or at) it came
        for e in &got {
            for k in 0..=e.path.len() {
                let p = &e.path[..k];
                if let Some(t) = self.asked.get(p) {
                    self.answered.entry(p.to_vec()).or_insert_with(|| t.elapsed());
                }
            }
        }
        Ok(got)
    }

    /// An element told again: what it now says over what was known (a provider may send only what changed).
    fn merge(&mut self, e: Element) {
        let Some(old) = self.tree.get_mut(&e.path) else {
            self.tree.insert(e.path.clone(), e);
            return;
        };
        macro_rules! over {
            ($($f:ident),*) => { $( if e.$f.is_some() { old.$f = e.$f.clone(); } )* };
        }
        over!(identifier, description, is_online, value, minimum, maximum, access, format, enumeration, step, ptype, matrix_type, addressing_mode, target_count, source_count, max_total, max_per_target, targets, sources, args, result);
        if !e.enum_map.is_empty() {
            old.enum_map = e.enum_map.clone();
        }
        if !e.labels.is_empty() {
            old.labels = e.labels.clone();
        }
        // connections: a full list replaces, a change (tally per target) updates that target
        for c in &e.connections {
            old.connections.retain(|x| x.target != c.target);
            old.connections.push(c.clone());
        }
        old.connections.sort_by_key(|c| c.target);
        old.kind = e.kind;
    }

    /// The nodes (and matrices) known whose directory was never asked.
    pub fn unwalked(&self) -> Vec<Vec<u32>> {
        self.tree.values().filter(|e| matches!(e.kind, Kind::Node | Kind::Matrix) && !self.asked.contains_key(&e.path)).map(|e| e.path.clone()).collect()
    }
}
