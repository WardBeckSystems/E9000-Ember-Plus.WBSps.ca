// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! S101, the framing of Ember+ over TCP (Transmission Control Protocol): the begin-of-frame byte 0xFE … CRC-16 (Cyclic
//! Redundancy Check, 16 bits) … the end-of-frame byte 0xFF. Each byte ≥ 0xF8 is escaped as 0xFD, byte ^ 0x20.
//! A frame has: slot, message type (0x0E EmBER), command (0x00 EmBER packet, 0x01 keep-alive request, 0x02 response),
//! version 1. An EmBER packet then has the flags (first 0x80, last 0x40, empty 0x20), the DTD (Document Type Definition)
//! (1 = Glow), the application bytes (the Glow DTD version) and its part of the BER (Basic Encoding Rules) payload. A long payload goes in several packets.
//!
//! Why a separate file: the framing is one job, below Glow. provider.rs and connection.rs use it.

// The S101 bytes, message type, commands, flags and DTD.
/// The begin-of-frame byte.
pub const BEGIN_OF_FRAME: u8 = 0xFE;
/// The end-of-frame byte.
pub const END_OF_FRAME: u8 = 0xFF;
/// The escape byte.
pub const ESCAPE_BYTE: u8 = 0xFD;
/// The message type EmBER.
pub const MESSAGE_EMBER: u8 = 0x0E;
/// The command: an EmBER packet.
pub const COMMAND_EMBER: u8 = 0x00;
/// The command: a keep-alive request.
pub const COMMAND_KEEPALIVE_REQUEST: u8 = 0x01;
/// The command: a keep-alive response.
pub const COMMAND_KEEPALIVE_RESPONSE: u8 = 0x02;
/// The flag of the first packet of a message.
pub const FLAG_FIRST: u8 = 0x80;
/// The flag of the last packet of a message.
pub const FLAG_LAST: u8 = 0x40;
/// The flag of an empty packet.
pub const FLAG_EMPTY: u8 = 0x20;
/// The DTD number of Glow.
pub const DTD_GLOW: u8 = 0x01;
/// Glow DTD 2.50 (minor, major), as the application bytes give it. Why: a consumer checks the DTD version.
pub const GLOW_VERSION: [u8; 2] = [0x32, 0x02];
/// The largest number of payload bytes of one message (its packets joined). Why: a peer that never sends a last packet must not fill the memory.
pub const MAXIMUM_MESSAGE: usize = 16 << 20;
/// The payload bytes in one packet. Why: a long payload goes in several packets.
pub const PACKET: usize = 1024;

/// Gives the CRC-16 (CCITT (International Telegraph and Telephone Consultative Committee), reflected, inverted) of a frame body. Why: S101 checks each frame with it.
pub fn frame_checksum(bytes: &[u8]) -> u16 {
    let mut checksum: u16 = 0xFFFF;
    for byte in bytes {
        checksum ^= *byte as u16;
        for _ in 0..8 {
            checksum = if checksum & 1 != 0 { (checksum >> 1) ^ 0x8408 } else { checksum >> 1 };
        }
    }
    !checksum
}

/// Gives one frame around `body` (slot … payload, not escaped). Why: each message and keep-alive goes in a frame.
pub fn frame(body: &[u8]) -> Vec<u8> {
    let checksum = frame_checksum(body).to_le_bytes();
    let mut out = Vec::with_capacity(body.len() + 8);
    out.push(BEGIN_OF_FRAME);
    for byte in body.iter().chain(checksum.iter()) {
        if *byte >= 0xF8 {
            out.push(ESCAPE_BYTE);
            out.push(byte ^ 0x20);
        } else {
            out.push(*byte);
        }
    }
    out.push(END_OF_FRAME);
    out
}

/// Gives a keep-alive request frame. Why: a consumer checks that the provider is there.
pub fn keepalive_request() -> Vec<u8> {
    frame(&[0, MESSAGE_EMBER, COMMAND_KEEPALIVE_REQUEST, 1])
}

/// Gives a keep-alive response frame. Why: each side answers the other's request.
pub fn keepalive_response() -> Vec<u8> {
    frame(&[0, MESSAGE_EMBER, COMMAND_KEEPALIVE_RESPONSE, 1])
}

/// Gives a Glow payload as frames: one packet, or first … last. Why: each Glow message goes out so.
pub fn ember_frames(payload: &[u8]) -> Vec<Vec<u8>> {
    let chunks: Vec<&[u8]> = if payload.is_empty() { vec![&[][..]] } else { payload.chunks(PACKET).collect() };
    let packet_count = chunks.len();
    chunks
        .into_iter()
        .enumerate()
        .map(|(packet_index, chunk)| {
            let mut flags = 0;
            if packet_index == 0 {
                flags |= FLAG_FIRST;
            }
            if packet_index + 1 == packet_count {
                flags |= FLAG_LAST;
            }
            if chunk.is_empty() {
                flags |= FLAG_EMPTY;
            }
            let mut body = vec![0, MESSAGE_EMBER, COMMAND_EMBER, 1, flags, DTD_GLOW, GLOW_VERSION.len() as u8];
            body.extend_from_slice(&GLOW_VERSION);
            body.extend_from_slice(chunk);
            frame(&body)
        })
        .collect()
}

/// A message read from the wire. Why: the consumer and the provider act on each kind.
#[derive(Debug, PartialEq)]
pub enum Message {
    /// A whole Glow payload (its packets joined).
    Ember(Vec<u8>),
    KeepaliveRequest,
    KeepaliveResponse,
    /// A message passed `MAXIMUM_MESSAGE` and was dropped. The reader must close the connection.
    Oversized,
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
    /// True from a first packet to its last packet.
    in_message: bool,
    pub frames: u64,
    pub oversized_messages: u64,
    pub checksum_errors: u64,
    pub bad_frames: u64,
    pub multi_packet: u64,
}

impl Decoder {
    /// Reads more bytes and gives each message that they complete. Why: a read can end in a frame.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Message> {
        let mut out = Vec::new();
        for &byte in bytes {
            match byte {
                BEGIN_OF_FRAME => {
                    self.frame.clear();
                    self.inside = true;
                    self.escape = false;
                }
                END_OF_FRAME if self.inside => {
                    self.inside = false;
                    let finished_frame = std::mem::take(&mut self.frame);
                    if let Some(message) = self.one(&finished_frame) {
                        out.push(message);
                    }
                }
                ESCAPE_BYTE if self.inside => self.escape = true,
                _ if self.inside => {
                    self.frame.push(if self.escape { byte ^ 0x20 } else { byte });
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
    fn one(&mut self, frame: &[u8]) -> Option<Message> {
        self.frames += 1;
        if frame.len() < 6 {
            self.bad_frames += 1;
            return None;
        }
        let (body, checksum) = frame.split_at(frame.len() - 2);
        if frame_checksum(body) != u16::from_le_bytes([checksum[0], checksum[1]]) {
            self.checksum_errors += 1;
            return None;
        }
        if body[1] != MESSAGE_EMBER {
            self.bad_frames += 1;
            return None;
        }
        match body[2] {
            COMMAND_KEEPALIVE_REQUEST => Some(Message::KeepaliveRequest),
            COMMAND_KEEPALIVE_RESPONSE => Some(Message::KeepaliveResponse),
            COMMAND_EMBER => {
                let flags = *body.get(4)?;
                let application_length = *body.get(6)? as usize;
                let data = body.get(7 + application_length..)?;
                if flags & FLAG_FIRST != 0 {
                    self.pending.clear();
                    self.in_message = true;
                } else if !self.in_message {
                    // The rest of a message whose start did not come (or was dropped).
                    self.bad_frames += 1;
                    return None;
                }
                // An empty packet has no payload.
                if flags & FLAG_EMPTY == 0 {
                    if self.pending.len() + data.len() > MAXIMUM_MESSAGE {
                        self.pending = Vec::new();
                        self.in_message = false;
                        self.oversized_messages += 1;
                        return Some(Message::Oversized);
                    }
                    self.pending.extend_from_slice(data);
                }
                if flags & FLAG_LAST == 0 {
                    return None;
                }
                self.in_message = false;
                if self.pending.is_empty() {
                    return None;
                }
                if flags & FLAG_FIRST == 0 {
                    self.multi_packet += 1;
                }
                Some(Message::Ember(std::mem::take(&mut self.pending)))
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
        let payload: Vec<u8> = (0..3000u32).map(|position| (position % 256) as u8).collect();
        let frames = ember_frames(&payload);
        assert_eq!(frames.len(), 3);
        for frame in &frames {
            assert!(frame[1..frame.len() - 1].iter().all(|byte| *byte < 0xF8 || *byte == ESCAPE_BYTE));
        }
        let mut decoder = Decoder::default();
        let mut got = Vec::new();
        for frame in &frames {
            // Split anywhere, as a stream does.
            for part in frame.chunks(7) {
                got.extend(decoder.push(part));
            }
        }
        assert_eq!(got, vec![Message::Ember(payload)]);
        assert_eq!((decoder.checksum_errors, decoder.multi_packet), (0, 1));
        assert_eq!(decoder.push(&keepalive_request()), vec![Message::KeepaliveRequest]);
        let mut bad = keepalive_response();
        bad[3] ^= 1;
        assert!(decoder.push(&bad).is_empty());
        assert_eq!(decoder.checksum_errors, 1);
    }

    /// Gives one EmBER packet with `flags` and `data`. Why: the tests need packets that `ember_frames` does not make.
    fn packet(flags: u8, data: &[u8]) -> Vec<u8> {
        let mut body = vec![0, MESSAGE_EMBER, COMMAND_EMBER, 1, flags, DTD_GLOW, GLOW_VERSION.len() as u8];
        body.extend_from_slice(&GLOW_VERSION);
        body.extend_from_slice(data);
        frame(&body)
    }

    /// Checks that a message with no last packet is dropped at the limit, and counted (issue #1).
    #[test]
    fn an_unending_message_is_dropped_at_the_limit() {
        let mut decoder = Decoder::default();
        let middle = packet(0, &vec![0x55; 1 << 19]);
        assert!(decoder.push(&packet(FLAG_FIRST, &[0x55])).is_empty());
        let mut got = Vec::new();
        for _ in 0..((2 * MAXIMUM_MESSAGE) >> 19) {
            got.extend(decoder.push(&middle));
            assert!(decoder.pending.len() <= MAXIMUM_MESSAGE);
        }
        assert_eq!(got, vec![Message::Oversized]);
        assert_eq!(decoder.oversized_messages, 1);
        assert!(decoder.pending.is_empty() && decoder.pending.capacity() == 0);
    }

    /// Checks that packets with no first packet before them give no message (issue #1).
    #[test]
    fn a_packet_without_a_first_packet_is_dropped() {
        let mut decoder = Decoder::default();
        assert!(decoder.push(&packet(0, &[1, 2])).is_empty());
        assert!(decoder.push(&packet(FLAG_LAST, &[3])).is_empty());
        assert_eq!(decoder.bad_frames, 2);
        // After a whole message, a stray last packet is dropped too.
        assert_eq!(decoder.push(&packet(FLAG_FIRST | FLAG_LAST, &[4])), vec![Message::Ember(vec![4])]);
        assert!(decoder.push(&packet(FLAG_LAST, &[5])).is_empty());
    }

    /// Checks the empty flag: no data, and no message from an empty single packet (issue #1).
    #[test]
    fn an_empty_packet_gives_no_message() {
        let mut decoder = Decoder::default();
        assert!(decoder.push(&packet(FLAG_FIRST | FLAG_LAST | FLAG_EMPTY, &[])).is_empty());
        assert_eq!((decoder.bad_frames, decoder.multi_packet), (0, 0));
        // An empty last packet ends a message without adding to it.
        assert!(decoder.push(&packet(FLAG_FIRST, &[7])).is_empty());
        assert_eq!(decoder.push(&packet(FLAG_LAST | FLAG_EMPTY, &[9])), vec![Message::Ember(vec![7])]);
    }
}
