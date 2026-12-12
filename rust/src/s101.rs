// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! S101, the framing Ember+ runs over TCP: BOF 0xFE … CRC-16 … EOF 0xFF, bytes ≥ 0xF8 escaped as 0xFD, x ^ 0x20.
//! A frame: slot, message type (0x0E EmBER), command (0x00 EmBER packet, 0x01 keep-alive request, 0x02 response),
//! version 1; an EmBER packet then carries flags (first 0x80, last 0x40, empty 0x20), the DTD (1 = Glow), the app
//! bytes (the Glow DTD version) and its slice of the BER payload. A long payload goes in several packets.

pub const BOF: u8 = 0xFE;
pub const EOF: u8 = 0xFF;
pub const CE: u8 = 0xFD;
pub const MSG_EMBER: u8 = 0x0E;
pub const CMD_EMBER: u8 = 0x00;
pub const CMD_KEEPALIVE_REQ: u8 = 0x01;
pub const CMD_KEEPALIVE_RESP: u8 = 0x02;
pub const FLAG_FIRST: u8 = 0x80;
pub const FLAG_LAST: u8 = 0x40;
pub const FLAG_EMPTY: u8 = 0x20;
pub const DTD_GLOW: u8 = 0x01;
/// Glow DTD 2.50 (minor, major), as the app bytes say it.
pub const GLOW_VERSION: [u8; 2] = [0x32, 0x02];
/// Payload bytes per packet.
pub const PACKET: usize = 1024;

pub fn crc16(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for b in bytes {
        crc ^= *b as u16;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0x8408 } else { crc >> 1 };
        }
    }
    !crc
}

/// One frame around `body` (slot … payload, unescaped).
pub fn frame(body: &[u8]) -> Vec<u8> {
    let crc = crc16(body).to_le_bytes();
    let mut out = Vec::with_capacity(body.len() + 8);
    out.push(BOF);
    for b in body.iter().chain(crc.iter()) {
        if *b >= 0xF8 {
            out.push(CE);
            out.push(b ^ 0x20);
        } else {
            out.push(*b);
        }
    }
    out.push(EOF);
    out
}

pub fn keepalive_request() -> Vec<u8> {
    frame(&[0, MSG_EMBER, CMD_KEEPALIVE_REQ, 1])
}

pub fn keepalive_response() -> Vec<u8> {
    frame(&[0, MSG_EMBER, CMD_KEEPALIVE_RESP, 1])
}

/// A Glow payload as frames: one packet, or first … last.
pub fn ember_frames(payload: &[u8]) -> Vec<Vec<u8>> {
    let chunks: Vec<&[u8]> = if payload.is_empty() { vec![&[][..]] } else { payload.chunks(PACKET).collect() };
    let n = chunks.len();
    chunks
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let mut flags = 0;
            if i == 0 {
                flags |= FLAG_FIRST;
            }
            if i + 1 == n {
                flags |= FLAG_LAST;
            }
            if c.is_empty() {
                flags |= FLAG_EMPTY;
            }
            let mut body = vec![0, MSG_EMBER, CMD_EMBER, 1, flags, DTD_GLOW, GLOW_VERSION.len() as u8];
            body.extend_from_slice(&GLOW_VERSION);
            body.extend_from_slice(c);
            frame(&body)
        })
        .collect()
}

/// What came off the wire.
#[derive(Debug, PartialEq)]
pub enum Msg {
    /// a whole Glow payload (its packets joined)
    Ember(Vec<u8>),
    KeepaliveRequest,
    KeepaliveResponse,
}

/// Turns a byte stream into messages; counts what was wrong with it (for the tester).
#[derive(Default)]
pub struct Decoder {
    frame: Vec<u8>,
    inside: bool,
    escape: bool,
    pending: Vec<u8>,
    pub frames: u64,
    pub crc_errors: u64,
    pub bad_frames: u64,
    pub multi_packet: u64,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Msg> {
        let mut out = Vec::new();
        for &b in bytes {
            match b {
                BOF => {
                    self.frame.clear();
                    self.inside = true;
                    self.escape = false;
                }
                EOF if self.inside => {
                    self.inside = false;
                    let f = std::mem::take(&mut self.frame);
                    if let Some(m) = self.one(&f) {
                        out.push(m);
                    }
                }
                CE if self.inside => self.escape = true,
                _ if self.inside => {
                    self.frame.push(if self.escape { b ^ 0x20 } else { b });
                    self.escape = false;
                    if self.frame.len() > 1 << 20 {
                        self.inside = false;
                        self.frame.clear();
                        self.bad_frames += 1;
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn one(&mut self, f: &[u8]) -> Option<Msg> {
        self.frames += 1;
        if f.len() < 6 {
            self.bad_frames += 1;
            return None;
        }
        let (body, crc) = f.split_at(f.len() - 2);
        if crc16(body) != u16::from_le_bytes([crc[0], crc[1]]) {
            self.crc_errors += 1;
            return None;
        }
        if body[1] != MSG_EMBER {
            self.bad_frames += 1;
            return None;
        }
        match body[2] {
            CMD_KEEPALIVE_REQ => Some(Msg::KeepaliveRequest),
            CMD_KEEPALIVE_RESP => Some(Msg::KeepaliveResponse),
            CMD_EMBER => {
                let flags = *body.get(4)?;
                let app = *body.get(6)? as usize;
                let data = body.get(7 + app..)?;
                if flags & FLAG_FIRST != 0 {
                    self.pending.clear();
                }
                self.pending.extend_from_slice(data);
                if flags & FLAG_LAST != 0 {
                    if flags & FLAG_FIRST == 0 {
                        self.multi_packet += 1;
                    }
                    Some(Msg::Ember(std::mem::take(&mut self.pending)))
                } else {
                    None
                }
            }
            _ => {
                self.bad_frames += 1;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_escape_and_check() {
        let payload: Vec<u8> = (0..3000u32).map(|i| (i % 256) as u8).collect();
        let frames = ember_frames(&payload);
        assert_eq!(frames.len(), 3);
        for f in &frames {
            assert!(f[1..f.len() - 1].iter().all(|b| *b < 0xF8 || *b == CE));
        }
        let mut d = Decoder::default();
        let mut got = Vec::new();
        for f in &frames {
            // split anywhere: a stream
            for part in f.chunks(7) {
                got.extend(d.push(part));
            }
        }
        assert_eq!(got, vec![Msg::Ember(payload)]);
        assert_eq!((d.crc_errors, d.multi_packet), (0, 1));
        assert_eq!(d.push(&keepalive_request()), vec![Msg::KeepaliveRequest]);
        let mut bad = keepalive_response();
        bad[3] ^= 1;
        assert!(d.push(&bad).is_empty());
        assert_eq!(d.crc_errors, 1);
    }
}
