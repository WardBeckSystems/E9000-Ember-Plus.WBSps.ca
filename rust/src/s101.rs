// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! S101, the framing of Ember+ over TCP: BOF 0xFE … CRC-16 … EOF 0xFF. Each byte ≥ 0xF8 is escaped as 0xFD, x ^ 0x20.
//! A frame has: slot, message type (0x0E EmBER), command (0x00 EmBER packet, 0x01 keep-alive request, 0x02 response),
//! version 1. An EmBER packet then has the flags (first 0x80, last 0x40, empty 0x20), the DTD (1 = Glow), the app
//! bytes (the Glow DTD version) and its part of the BER payload. A long payload goes in several packets.
//!
//! Why a separate file: the framing is one job, below Glow. provider.rs and conn.rs use it.

// The S101 bytes, message type, commands, flags and DTD.
/// The begin-of-frame byte.
pub const BOF: u8 = 0xFE;
/// The end-of-frame byte.
pub const EOF: u8 = 0xFF;
/// The escape byte.
pub const CE: u8 = 0xFD;
/// The message type EmBER.
pub const MSG_EMBER: u8 = 0x0E;
/// The command: an EmBER packet.
pub const CMD_EMBER: u8 = 0x00;
/// The command: a keep-alive request.
pub const CMD_KEEPALIVE_REQ: u8 = 0x01;
/// The command: a keep-alive response.
pub const CMD_KEEPALIVE_RESP: u8 = 0x02;
/// The flag of the first packet of a message.
pub const FLAG_FIRST: u8 = 0x80;
/// The flag of the last packet of a message.
pub const FLAG_LAST: u8 = 0x40;
/// The flag of an empty packet.
pub const FLAG_EMPTY: u8 = 0x20;
/// The DTD number of Glow.
pub const DTD_GLOW: u8 = 0x01;
/// Glow DTD 2.50 (minor, major), as the app bytes give it. Why: a consumer checks the DTD version.
pub const GLOW_VERSION: [u8; 2] = [0x32, 0x02];
/// The payload bytes in one packet. Why: a long payload goes in several packets.
pub const PACKET: usize = 1024;

/// Gives the CRC-16 (CCITT, reflected, inverted) of a frame body. Why: S101 checks each frame with it.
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

/// Gives one frame around `body` (slot … payload, not escaped). Why: each message and keep-alive goes in a frame.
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

/// Gives a keep-alive request frame. Why: a consumer checks that the provider is there.
pub fn keepalive_request() -> Vec<u8> {
    frame(&[0, MSG_EMBER, CMD_KEEPALIVE_REQ, 1])
}

/// Gives a keep-alive response frame. Why: each side answers the other's request.
pub fn keepalive_response() -> Vec<u8> {
    frame(&[0, MSG_EMBER, CMD_KEEPALIVE_RESP, 1])
}

/// Gives a Glow payload as frames: one packet, or first … last. Why: each Glow message goes out so.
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

/// A message read from the wire. Why: the consumer and the provider act on each kind.
#[derive(Debug, PartialEq)]
pub enum Msg {
    /// A whole Glow payload (its packets joined).
    Ember(Vec<u8>),
    KeepaliveRequest,
    KeepaliveResponse,
}

/// Turns a byte stream into messages, and counts the errors in it.
///
/// Why: TCP gives bytes in any parts. The tester reports the counts.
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
    /// Reads more bytes and gives each message that they complete. Why: a read can end in a frame.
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

    /// Checks one frame (length, CRC, type) and gives its message, or joins a packet. Why: `push` calls it at EOF.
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

    /// Checks the escape, a 3-packet message read in parts, a keep-alive and a CRC error.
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
            // Split anywhere, as a stream does.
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
