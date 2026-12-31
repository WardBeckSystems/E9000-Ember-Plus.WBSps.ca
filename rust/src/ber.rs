// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! BER (Basic Encoding Rules) (ITU-T (International Telecommunication Union, Telecommunication sector) X.690), the part that Ember+ uses: tags of each class (high tag numbers too), definite and indefinite
//! lengths when it reads (definite when it writes), INTEGER, REAL (binary and decimal forms), BOOLEAN, UTF8String,
//! OCTET STRING, NULL, RELATIVE-OID, and constructed values. A binary REAL is as Lawo's libember has it, not as X.690.
//!
//! Why a separate file: the basic encoding is one job, below Glow (glow.rs). glow.rs uses it.

// The tag classes. Why: Glow uses UNIVERSAL values, APPLICATION types and CONTEXT fields.
/// The tag class universal.
pub const UNIVERSAL: u8 = 0;
/// The tag class application.
pub const APPLICATION: u8 = 1;
/// The tag class context.
pub const CONTEXT: u8 = 2;

// The UNIVERSAL tag numbers that Ember+ uses.
/// The UNIVERSAL tag number of boolean.
pub const BOOLEAN: u32 = 1;
/// The UNIVERSAL tag number of integer.
pub const INTEGER: u32 = 2;
/// The UNIVERSAL tag number of octet string.
pub const OCTET_STRING: u32 = 4;
/// The UNIVERSAL tag number of null.
pub const NULL: u32 = 5;
/// The UNIVERSAL tag number of real.
pub const REAL: u32 = 9;
/// The UNIVERSAL tag number of UTF8String.
pub const UTF8: u32 = 12;
/// The UNIVERSAL tag number of RELATIVE-OID (relative object identifier).
pub const RELATIVE_OID: u32 = 13;
/// The UNIVERSAL tag number of sequence.
pub const SEQUENCE: u32 = 16;
/// The UNIVERSAL tag number of set.
pub const SET: u32 = 17;

/// The fraction bits of a double (IEEE (Institute of Electrical and Electronics Engineers) 754).
const FRACTION_MASK: u64 = (1 << 52) - 1;

/// One TLV (Type-Length-Value): its tag (class, number), and bytes or children. Why: Glow builds and reads each message as a TLV tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Tlv {
    pub class: u8,
    pub tag: u32,
    pub value: TlvValue,
}

/// The value of a TLV: primitive bytes or constructed children. Why: BER has these two forms.
#[derive(Clone, Debug, PartialEq)]
pub enum TlvValue {
    Primitive(Vec<u8>),
    Constructed(Vec<Tlv>),
}

impl Tlv {
    /// Gives a primitive TLV. Why: the base of each value constructor.
    pub fn primitive(class: u8, tag: u32, bytes: Vec<u8>) -> Tlv {
        Tlv { class, tag, value: TlvValue::Primitive(bytes) }
    }
    /// Gives a constructed TLV. Why: the base of each container constructor.
    pub fn constructed(class: u8, tag: u32, kids: Vec<Tlv>) -> Tlv {
        Tlv { class, tag, value: TlvValue::Constructed(kids) }
    }
    /// Gives [field_number] EXPLICIT around one value. Why: each Glow field is a CONTEXT tag around its value.
    pub fn context_field(field_number: u32, inner: Tlv) -> Tlv {
        Tlv::constructed(CONTEXT, field_number, vec![inner])
    }
    /// Gives an APPLICATION container. Why: each Glow type is an APPLICATION tag.
    pub fn application(application_number: u32, kids: Vec<Tlv>) -> Tlv {
        Tlv::constructed(APPLICATION, application_number, kids)
    }
    /// Gives a SEQUENCE. Why: Glow lists are sequences.
    pub fn sequence(kids: Vec<Tlv>) -> Tlv {
        Tlv::constructed(UNIVERSAL, SEQUENCE, kids)
    }
    /// Gives a SET. Why: the contents of a Glow element are a set.
    pub fn set(kids: Vec<Tlv>) -> Tlv {
        Tlv::constructed(UNIVERSAL, SET, kids)
    }
    /// Gives an INTEGER. Why: numbers, types and commands.
    pub fn integer(value: i64) -> Tlv {
        Tlv::primitive(UNIVERSAL, INTEGER, integer_bytes(value))
    }
    /// Gives a REAL. Why: real parameters.
    pub fn real(value: f64) -> Tlv {
        Tlv::primitive(UNIVERSAL, REAL, real_bytes(value))
    }
    /// Gives a BOOLEAN. Why: boolean parameters and isOnline.
    pub fn boolean(value: bool) -> Tlv {
        Tlv::primitive(UNIVERSAL, BOOLEAN, vec![if value { 0xff } else { 0 }])
    }
    /// Gives a UTF8String. Why: identifiers, descriptions and text values.
    pub fn utf8(text: &str) -> Tlv {
        Tlv::primitive(UNIVERSAL, UTF8, text.as_bytes().to_vec())
    }
    /// Gives an OCTET STRING. Why: octet parameters.
    pub fn octets(octets: &[u8]) -> Tlv {
        Tlv::primitive(UNIVERSAL, OCTET_STRING, octets.to_vec())
    }
    /// Gives a NULL. Why: a parameter with no value.
    pub fn null() -> Tlv {
        Tlv::primitive(UNIVERSAL, NULL, Vec::new())
    }
    /// Gives a RELATIVE-OID of a path. Why: qualified elements and connections give paths so.
    pub fn relative_oid(path: &[u32]) -> Tlv {
        Tlv::primitive(UNIVERSAL, RELATIVE_OID, relative_oid_bytes(path))
    }

    /// Gives the children (empty for a primitive). Why: the reader goes down the tree.
    pub fn kids(&self) -> &[Tlv] {
        match &self.value {
            TlvValue::Constructed(children) => children,
            TlvValue::Primitive(_) => &[],
        }
    }
    /// Gives the bytes (empty for a constructed TLV). Why: the reader reads values.
    pub fn bytes(&self) -> &[u8] {
        match &self.value {
            TlvValue::Primitive(octets) => octets,
            TlvValue::Constructed(_) => &[],
        }
    }
    /// Gives the value in the child [field_number] (context class) of a constructed TLV. Why: Glow reads each field by number.
    pub fn field(&self, field_number: u32) -> Option<&Tlv> {
        self.kids().iter().find(|child| child.class == CONTEXT && child.tag == field_number).and_then(|wrapper| wrapper.kids().first())
    }
    /// Gives the value of an INTEGER (None for other types). Why: the reader checks the type of each field.
    pub fn as_integer(&self) -> Option<i64> {
        (self.class == UNIVERSAL && self.tag == INTEGER).then(|| integer_of(self.bytes()))?
    }
    /// Gives the text of a UTF8String (None for other types). Why: the reader checks the type of each field.
    pub fn as_text(&self) -> Option<String> {
        (self.class == UNIVERSAL && self.tag == UTF8).then(|| String::from_utf8_lossy(self.bytes()).into_owned())
    }
    /// Gives the value of a BOOLEAN (None for other types). Why: the reader checks the type of each field.
    pub fn as_boolean(&self) -> Option<bool> {
        (self.class == UNIVERSAL && self.tag == BOOLEAN).then(|| self.bytes().first().is_some_and(|byte| *byte != 0))
    }
    /// Gives the path of a RELATIVE-OID (None for other types or a cut value). Why: paths and connections.
    pub fn as_relative_oid(&self) -> Option<Vec<u32>> {
        (self.class == UNIVERSAL && self.tag == RELATIVE_OID).then(|| relative_oid_of(self.bytes()))?
    }

    /// Gives the bytes on the wire (definite lengths). Why: S101 frames these bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out);
        out
    }
    /// Writes the TLV and its children. Why: `encode` needs the body length before it writes the tag.
    fn write(&self, out: &mut Vec<u8>) {
        let body = match &self.value {
            TlvValue::Primitive(octets) => octets.clone(),
            TlvValue::Constructed(children) => {
                let mut child_bytes = Vec::new();
                for child in children {
                    child.write(&mut child_bytes);
                }
                child_bytes
            }
        };
        write_tag(out, self.class, matches!(self.value, TlvValue::Constructed(_)), self.tag);
        write_length(out, body.len());
        out.extend_from_slice(&body);
    }
}

/// Writes the identifier octets (a high tag number in base 128). Why: Ember+ uses tag numbers above 30.
fn write_tag(out: &mut Vec<u8>, class: u8, constructed: bool, tag: u32) {
    let first = (class << 6) | if constructed { 0x20 } else { 0 };
    if tag < 31 {
        out.push(first | tag as u8);
    } else {
        out.push(first | 0x1f);
        out.extend(base128(tag));
    }
}

/// Writes a definite length (short form below 128). Why: each TLV needs its length.
fn write_length(out: &mut Vec<u8>, length: usize) {
    if length < 0x80 {
        out.push(length as u8);
    } else {
        let length_bytes: Vec<u8> = length.to_be_bytes().into_iter().skip_while(|byte| *byte == 0).collect();
        out.push(0x80 | length_bytes.len() as u8);
        out.extend(length_bytes);
    }
}

/// Gives `number` in base 128, the high bit set on each octet but the last. Why: high tags and RELATIVE-OIDs.
fn base128(mut number: u32) -> Vec<u8> {
    let mut digits = vec![(number & 0x7f) as u8];
    number >>= 7;
    while number > 0 {
        digits.push(0x80 | (number & 0x7f) as u8);
        number >>= 7;
    }
    digits.reverse();
    digits
}

/// Gives the INTEGER content: two's complement, in the fewest bytes. Why: BER requires the shortest form.
pub fn integer_bytes(value: i64) -> Vec<u8> {
    let bytes = value.to_be_bytes();
    let mut start = 0;
    while start < 7 && ((bytes[start] == 0 && bytes[start + 1] & 0x80 == 0) || (bytes[start] == 0xff && bytes[start + 1] & 0x80 != 0)) {
        start += 1;
    }
    bytes[start..].to_vec()
}

/// Reads INTEGER content (1 … 8 bytes). Why: each number in a message.
pub fn integer_of(bytes: &[u8]) -> Option<i64> {
    if bytes.is_empty() || bytes.len() > 8 {
        return None;
    }
    let mut value: i64 = if bytes[0] & 0x80 != 0 { -1 } else { 0 };
    for byte in bytes {
        value = (value << 8) | *byte as i64;
    }
    Some(value)
}

/// Gives the REAL content as Lawo's libember writes it: base 2, the exponent of the leading bit and the mantissa in the
/// fewest bytes.
///
/// Why: Ember+ equipment reads reals as the reference library does, and that is not X.690 8.5: the mantissa is the bits
/// of 1.fraction (the trailing zeros removed), with its point after the first bit, not an integer. So value =
/// 1.fraction · 2^exponent. -2.5 is `c0 01 05` (X.690 would read it as -10).
pub fn real_bytes(value: f64) -> Vec<u8> {
    if value == 0.0 {
        return if value.is_sign_negative() { vec![0x43] } else { Vec::new() };
    }
    if value.is_nan() {
        return vec![0x42];
    }
    if value.is_infinite() {
        return vec![if value > 0.0 { 0x40 } else { 0x41 }];
    }
    let bits = value.to_bits();
    let negative = bits >> 63 == 1;
    // As libember does, for a subnormal too (exponent -1023): the leading 1 is added, and the reader removes it.
    let exponent = ((bits >> 52) & 0x7ff) as i64 - 1023;
    let mut mantissa = (bits & FRACTION_MASK) | (1 << 52);
    mantissa >>= mantissa.trailing_zeros();
    let exponent_bytes = integer_bytes(exponent);
    // libember writes the mantissa as a positive INTEGER: a zero byte first when the high bit is set.
    let mantissa_bytes = integer_bytes(mantissa as i64);
    let mut out = vec![0x80 | if negative { 0x40 } else { 0 } | (exponent_bytes.len() as u8 - 1)];
    out.extend(exponent_bytes);
    out.extend(mantissa_bytes);
    out
}

/// Reads REAL content: binary (as libember reads it, see `real_bytes`), the special values, or decimal.
///
/// Why: providers use each form. libember takes the exponent length from two bits and does not look at the base and
/// scale bits, so this reader does the same.
pub fn real_of(bytes: &[u8]) -> Option<f64> {
    let Some(&first) = bytes.first() else { return Some(0.0) };
    if first & 0x80 != 0 {
        let exponent_length = (first & 3) as usize + 1;
        let exponent = integer_of(bytes.get(1..1 + exponent_length)?)?;
        let mut mantissa: u64 = 0;
        for byte in bytes.get(1 + exponent_length..)? {
            if mantissa >> 56 != 0 {
                return None;
            }
            mantissa = (mantissa << 8) | *byte as u64;
        }
        // The highest bit of the mantissa goes to bit 52, where IEEE 754 keeps it unwritten.
        let fraction = match mantissa.checked_ilog2() {
            None => 0,
            Some(highest) if highest <= 52 => (mantissa << (52 - highest)) & FRACTION_MASK,
            Some(highest) => (mantissa >> (highest - 52)) & FRACTION_MASK,
        };
        let magnitude = match exponent {
            // -1023 gives a subnormal and 1024 infinity or not a number, as the bits of a double do.
            -1023..=1024 => f64::from_bits((((exponent + 1023) as u64) << 52) | fraction),
            _ if exponent > 0 => f64::INFINITY,
            _ => f64::from_bits((1023 << 52) | fraction) * 2f64.powi(exponent.max(-2000) as i32),
        };
        Some(if first & 0x40 != 0 { -magnitude } else { magnitude })
    } else if first & 0x40 != 0 {
        match first {
            0x40 => Some(f64::INFINITY),
            0x41 => Some(f64::NEG_INFINITY),
            0x42 => Some(f64::NAN),
            0x43 => Some(-0.0),
            _ => None,
        }
    } else {
        // Decimal (ISO (International Organization for Standardization) 6093 NR1 / NR2 / NR3).
        String::from_utf8_lossy(&bytes[1..]).trim().replace(',', ".").parse().ok()
    }
}

/// Gives the RELATIVE-OID content of a path. Why: `Tlv::relative_oid` uses it.
pub fn relative_oid_bytes(path: &[u32]) -> Vec<u8> {
    path.iter().flat_map(|arc| base128(*arc)).collect()
}

/// Reads RELATIVE-OID content (None when an arc is too large or cut). Why: `Tlv::as_relative_oid` uses it.
pub fn relative_oid_of(bytes: &[u8]) -> Option<Vec<u32>> {
    let mut out = Vec::new();
    let mut arc: u64 = 0;
    for byte in bytes {
        arc = (arc << 7) | (*byte & 0x7f) as u64;
        if arc > u32::MAX as u64 {
            return None;
        }
        if byte & 0x80 == 0 {
            out.push(arc as u32);
            arc = 0;
        }
    }
    (bytes.last().is_none_or(|byte| byte & 0x80 == 0)).then_some(out)
}

/// The reason why a read failed. Why: the tester and the viewer show the reason.
#[derive(Debug, PartialEq)]
pub enum BerError {
    Truncated,
    BadTag,
    BadLength,
    TooDeep,
    TooMany,
}

/// The most elements of one message. Why: an element of two bytes takes about fifty bytes of memory, and a message can
/// have 16 mebibytes. The largest tree of a real provider comes in many messages.
const MOST_ELEMENTS: usize = 1_000_000;

/// The reason as text ("BER: truncated" …). Why: the errors go into the events and the API (Application Programming Interface).
impl std::fmt::Display for BerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            BerError::Truncated => "BER: truncated",
            BerError::BadTag => "BER: bad tag",
            BerError::BadLength => "BER: bad length",
            BerError::TooDeep => "BER: nested too deep",
            BerError::TooMany => "BER: too many elements",
        })
    }
}

/// Reads one TLV from the start of `bytes`. Gives the TLV and the bytes after it.
///
/// Why: glow.rs reads each message with it.
pub fn read(bytes: &[u8]) -> Result<(Tlv, &[u8]), BerError> {
    read_at(bytes, 0, &mut { MOST_ELEMENTS })
}

/// Reads one TLV at nesting `depth` (at most 64), and takes it from the elements that are `left`. Why: a deep or bad
/// message must not overflow the stack or fill the memory.
fn read_at<'a>(bytes: &'a [u8], depth: usize, left: &mut usize) -> Result<(Tlv, &'a [u8]), BerError> {
    if depth > 64 {
        return Err(BerError::TooDeep);
    }
    *left = left.checked_sub(1).ok_or(BerError::TooMany)?;
    let first = *bytes.first().ok_or(BerError::Truncated)?;
    let class = first >> 6;
    let constructed = first & 0x20 != 0;
    let mut position = 1;
    let mut tag = (first & 0x1f) as u32;
    if tag == 0x1f {
        tag = 0;
        loop {
            let byte = *bytes.get(position).ok_or(BerError::Truncated)?;
            position += 1;
            if tag > (u32::MAX >> 7) {
                return Err(BerError::BadTag);
            }
            tag = (tag << 7) | (byte & 0x7f) as u32;
            if byte & 0x80 == 0 {
                break;
            }
        }
    }
    let first_length_byte = *bytes.get(position).ok_or(BerError::Truncated)?;
    position += 1;
    let length: Option<usize> = if first_length_byte < 0x80 {
        Some(first_length_byte as usize)
    } else if first_length_byte == 0x80 {
        None
    } else {
        let length_byte_count = (first_length_byte & 0x7f) as usize;
        if length_byte_count > 4 {
            return Err(BerError::BadLength);
        }
        let mut value = 0usize;
        for _ in 0..length_byte_count {
            value = (value << 8) | *bytes.get(position).ok_or(BerError::Truncated)? as usize;
            position += 1;
        }
        Some(value)
    };
    match length {
        Some(body_length) => {
            let body = bytes.get(position..position + body_length).ok_or(BerError::Truncated)?;
            let rest = &bytes[position + body_length..];
            if !constructed {
                return Ok((Tlv::primitive(class, tag, body.to_vec()), rest));
            }
            let mut kids = Vec::new();
            let mut remaining = body;
            while !remaining.is_empty() {
                let (child, more) = read_at(remaining, depth + 1, left)?;
                kids.push(child);
                remaining = more;
            }
            Ok((Tlv::constructed(class, tag, kids), rest))
        }
        None => {
            if !constructed {
                return Err(BerError::BadLength);
            }
            let mut kids = Vec::new();
            let mut remaining = &bytes[position..];
            loop {
                if remaining.len() >= 2 && remaining[0] == 0 && remaining[1] == 0 {
                    return Ok((Tlv::constructed(class, tag, kids), &remaining[2..]));
                }
                if remaining.is_empty() {
                    return Err(BerError::Truncated);
                }
                let (child, more) = read_at(remaining, depth + 1, left)?;
                kids.push(child);
                remaining = more;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A message has a limit of elements, also when each one is empty.
    #[test]
    fn a_message_has_a_limit_of_elements() {
        let message = |count: usize| {
            let mut bytes = vec![0x30, 0x80];
            bytes.extend([0x05, 0x00].repeat(count));
            bytes.extend([0, 0]);
            bytes
        };
        assert!(read(&message(MOST_ELEMENTS - 1)).is_ok());
        assert_eq!(read(&message(MOST_ELEMENTS)).unwrap_err(), BerError::TooMany);
    }

    /// Checks the INTEGER round trip and the shortest form.
    #[test]
    fn integers_round_trip_in_few_bytes() {
        for value in [0i64, 1, -1, 127, 128, -128, -129, 255, 256, 32767, -32768, i64::MAX, i64::MIN, 30, 32] {
            assert_eq!(integer_of(&integer_bytes(value)), Some(value), "{value}");
        }
        assert_eq!(integer_bytes(127), [0x7f]);
        assert_eq!(integer_bytes(128), [0x00, 0x80]);
        assert_eq!(integer_bytes(-128), [0x80]);
    }

    /// Checks the REAL round trip, the special values and the decimal form.
    #[test]
    fn reals_round_trip() {
        for value in [0.0, 1.0, -1.0, 0.5, 3.25, -20.0, 1e300, -1e-300, 123.456, f64::MIN_POSITIVE, 5e-324] {
            assert_eq!(real_of(&real_bytes(value)), Some(value), "{value}");
        }
        assert!(real_of(&real_bytes(f64::NAN)).unwrap().is_nan());
        assert_eq!(real_of(&real_bytes(f64::INFINITY)), Some(f64::INFINITY));
        // 1.0 = 1 · 2^0
        assert_eq!(real_bytes(1.0), [0x80, 0x00, 0x01]);
        // A decimal NR3 form is read too.
        assert_eq!(real_of(b"\x03-2.5E0"), Some(-2.5));
    }

    /// Checks reals against the content octets that Lawo's libember (C++, Lawo/ember-plus 6bc294e) wrote for them, both
    /// ways: each pair is the bits of a double and libember's octets.
    #[test]
    fn reals_match_libember() {
        let pairs: [(u64, &[u8]); 21] = [
            (0x0000000000000000, &[]), // 0
            (0x8000000000000000, &[0x43]), // -0
            (0x3ff0000000000000, &[0x80, 0x00, 0x01]), // 1
            (0xbff0000000000000, &[0xc0, 0x00, 0x01]), // -1
            (0x3fe0000000000000, &[0x80, 0xff, 0x01]), // 0.5
            (0xbfe0000000000000, &[0xc0, 0xff, 0x01]), // -0.5
            (0x4004000000000000, &[0x80, 0x01, 0x05]), // 2.5
            (0xc004000000000000, &[0xc0, 0x01, 0x05]), // -2.5
            (0x400a000000000000, &[0x80, 0x01, 0x0d]), // 3.25
            (0x3fb999999999999a, &[0x80, 0xfc, 0x0c, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcd]), // 0.1
            (0xc034000000000000, &[0xc0, 0x04, 0x05]), // -20
            (0xc018000000000000, &[0xc0, 0x02, 0x03]), // -6
            (0x405edd2f1a9fbe77, &[0x80, 0x06, 0x1e, 0xdd, 0x2f, 0x1a, 0x9f, 0xbe, 0x77]), // 123.456
            (0x406fe00000000000, &[0x80, 0x07, 0x00, 0xff]), // 255
            (0x7e37e43c8800759c, &[0x81, 0x03, 0xe4, 0x05, 0xf9, 0x0f, 0x22, 0x00, 0x1d, 0x67]), // 1e300
            (0x81a56e1fc2f8f359, &[0xc1, 0xfc, 0x1b, 0x15, 0x6e, 0x1f, 0xc2, 0xf8, 0xf3, 0x59]), // -1e-300
            (0x0010000000000000, &[0x81, 0xfc, 0x02, 0x01]), // the smallest normal
            (0x0000000000000001, &[0x81, 0xfc, 0x01, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01]), // the smallest subnormal
            (0x7fefffffffffffff, &[0x81, 0x03, 0xff, 0x1f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]), // the largest
            (0x7ff0000000000000, &[0x40]), // infinity
            (0xfff0000000000000, &[0x41]), // -infinity
        ];
        for (bits, octets) in pairs {
            let value = f64::from_bits(bits);
            assert_eq!(real_of(octets).map(f64::to_bits), Some(bits), "read {value}");
            assert_eq!(real_bytes(value), octets, "write {value}");
        }
        // libember writes not a number in the binary form; this writer uses the special value.
        assert!(real_of(&[0x81, 0x04, 0x00, 0x03]).unwrap().is_nan());
        assert_eq!(real_bytes(f64::NAN), [0x42]);
        // libember_slim (C) writes minus infinity in the binary form.
        assert_eq!(real_of(&[0xc1, 0x04, 0x00, 0x01]), Some(f64::NEG_INFINITY));
        // Cut, and a mantissa too long.
        assert_eq!(real_of(&[0x81, 0x00]), None);
        assert_eq!(real_of(&[0x80, 0x00, 1, 2, 3, 4, 5, 6, 7, 8, 9]), None);
    }

    /// Checks the RELATIVE-OID round trip and a cut value.
    #[test]
    fn relative_oids() {
        assert_eq!(relative_oid_bytes(&[1, 2, 300]), [1, 2, 0x82, 0x2c]);
        assert_eq!(relative_oid_of(&[1, 2, 0x82, 0x2c]), Some(vec![1, 2, 300]));
        assert_eq!(relative_oid_of(&[0x82]), None);
    }

    /// Checks the TLV round trip, the indefinite form, a cut message and a high tag number.
    #[test]
    fn tlvs_round_trip_and_indefinite_lengths_read() {
        let message = Tlv::application(3, vec![Tlv::context_field(0, Tlv::integer(5)), Tlv::context_field(1, Tlv::set(vec![Tlv::context_field(0, Tlv::utf8(&"x".repeat(300)))]))]);
        let bytes = message.encode();
        let (back, rest) = read(&bytes).unwrap();
        assert!(rest.is_empty());
        assert_eq!(back, message);
        assert_eq!(back.field(0).and_then(Tlv::as_integer), Some(5));
        // the same in indefinite form: 63 80 a0 80 02 01 05 00 00 00 00
        let indefinite = [0x63, 0x80, 0xa0, 0x80, 0x02, 0x01, 0x05, 0, 0, 0, 0];
        let (read_back, rest) = read(&indefinite).unwrap();
        assert!(rest.is_empty());
        assert_eq!((read_back.class, read_back.tag), (APPLICATION, 3));
        assert_eq!(read_back.field(0).and_then(Tlv::as_integer), Some(5));
        assert_eq!(read(&[0x63, 0x05, 0x02]), Err(BerError::Truncated));
        // A high tag number.
        let high_tag_bytes = Tlv::primitive(APPLICATION, 40, vec![1]).encode();
        assert_eq!(&high_tag_bytes[..2], &[0x5f, 40]);
        assert_eq!(read(&high_tag_bytes).unwrap().0.tag, 40);
    }
}
