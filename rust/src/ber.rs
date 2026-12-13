// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! BER (ITU-T X.690), the part that Ember+ uses: tags of each class (high tag numbers too), definite and indefinite
//! lengths when it reads (definite when it writes), INTEGER, REAL (binary and decimal forms), BOOLEAN, UTF8String,
//! OCTET STRING, NULL, RELATIVE-OID, and constructed values.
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
/// The UNIVERSAL tag number of relative oid.
pub const RELATIVE_OID: u32 = 13;
/// The UNIVERSAL tag number of sequence.
pub const SEQUENCE: u32 = 16;
/// The UNIVERSAL tag number of set.
pub const SET: u32 = 17;

/// One TLV: its tag (class, number), and bytes or children. Why: Glow builds and reads each message as a TLV tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Tlv {
    pub class: u8,
    pub tag: u32,
    pub value: Val,
}

/// The value of a TLV: primitive bytes or constructed children. Why: BER has these two forms.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Prim(Vec<u8>),
    Cons(Vec<Tlv>),
}

impl Tlv {
    /// Gives a primitive TLV. Why: the base of each value constructor.
    pub fn prim(class: u8, tag: u32, bytes: Vec<u8>) -> Tlv {
        Tlv { class, tag, value: Val::Prim(bytes) }
    }
    /// Gives a constructed TLV. Why: the base of each container constructor.
    pub fn cons(class: u8, tag: u32, kids: Vec<Tlv>) -> Tlv {
        Tlv { class, tag, value: Val::Cons(kids) }
    }
    /// Gives [n] EXPLICIT around one value. Why: each Glow field is a CONTEXT tag around its value.
    pub fn ctx(n: u32, inner: Tlv) -> Tlv {
        Tlv::cons(CONTEXT, n, vec![inner])
    }
    /// Gives an APPLICATION container. Why: each Glow type is an APPLICATION tag.
    pub fn app(n: u32, kids: Vec<Tlv>) -> Tlv {
        Tlv::cons(APPLICATION, n, kids)
    }
    /// Gives a SEQUENCE. Why: Glow lists are sequences.
    pub fn seq(kids: Vec<Tlv>) -> Tlv {
        Tlv::cons(UNIVERSAL, SEQUENCE, kids)
    }
    /// Gives a SET. Why: the contents of a Glow element are a set.
    pub fn set(kids: Vec<Tlv>) -> Tlv {
        Tlv::cons(UNIVERSAL, SET, kids)
    }
    /// Gives an INTEGER. Why: numbers, types and commands.
    pub fn int(v: i64) -> Tlv {
        Tlv::prim(UNIVERSAL, INTEGER, int_bytes(v))
    }
    /// Gives a REAL. Why: real parameters.
    pub fn real(v: f64) -> Tlv {
        Tlv::prim(UNIVERSAL, REAL, real_bytes(v))
    }
    /// Gives a BOOLEAN. Why: boolean parameters and isOnline.
    pub fn boolean(v: bool) -> Tlv {
        Tlv::prim(UNIVERSAL, BOOLEAN, vec![if v { 0xff } else { 0 }])
    }
    /// Gives a UTF8String. Why: identifiers, descriptions and text values.
    pub fn utf8(s: &str) -> Tlv {
        Tlv::prim(UNIVERSAL, UTF8, s.as_bytes().to_vec())
    }
    /// Gives an OCTET STRING. Why: octet parameters.
    pub fn octets(b: &[u8]) -> Tlv {
        Tlv::prim(UNIVERSAL, OCTET_STRING, b.to_vec())
    }
    /// Gives a NULL. Why: a parameter with no value.
    pub fn null() -> Tlv {
        Tlv::prim(UNIVERSAL, NULL, Vec::new())
    }
    /// Gives a RELATIVE-OID of a path. Why: qualified elements and connections give paths so.
    pub fn roid(path: &[u32]) -> Tlv {
        Tlv::prim(UNIVERSAL, RELATIVE_OID, roid_bytes(path))
    }

    /// Gives the children (empty for a primitive). Why: the reader goes down the tree.
    pub fn kids(&self) -> &[Tlv] {
        match &self.value {
            Val::Cons(k) => k,
            Val::Prim(_) => &[],
        }
    }
    /// Gives the bytes (empty for a constructed TLV). Why: the reader reads values.
    pub fn bytes(&self) -> &[u8] {
        match &self.value {
            Val::Prim(b) => b,
            Val::Cons(_) => &[],
        }
    }
    /// Gives the value in the child [n] (context class) of a constructed TLV. Why: Glow reads each field by number.
    pub fn field(&self, n: u32) -> Option<&Tlv> {
        self.kids().iter().find(|k| k.class == CONTEXT && k.tag == n).and_then(|k| k.kids().first())
    }
    /// Gives the value of an INTEGER (None for other types). Why: the reader checks the type of each field.
    pub fn as_int(&self) -> Option<i64> {
        (self.class == UNIVERSAL && self.tag == INTEGER).then(|| int_of(self.bytes()))?
    }
    /// Gives the text of a UTF8String (None for other types). Why: the reader checks the type of each field.
    pub fn as_str(&self) -> Option<String> {
        (self.class == UNIVERSAL && self.tag == UTF8).then(|| String::from_utf8_lossy(self.bytes()).into_owned())
    }
    /// Gives the value of a BOOLEAN (None for other types). Why: the reader checks the type of each field.
    pub fn as_bool(&self) -> Option<bool> {
        (self.class == UNIVERSAL && self.tag == BOOLEAN).then(|| self.bytes().first().is_some_and(|b| *b != 0))
    }
    /// Gives the path of a RELATIVE-OID (None for other types or a cut value). Why: paths and connections.
    pub fn as_roid(&self) -> Option<Vec<u32>> {
        (self.class == UNIVERSAL && self.tag == RELATIVE_OID).then(|| roid_of(self.bytes()))?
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
            Val::Prim(b) => b.clone(),
            Val::Cons(k) => {
                let mut b = Vec::new();
                for c in k {
                    c.write(&mut b);
                }
                b
            }
        };
        write_tag(out, self.class, matches!(self.value, Val::Cons(_)), self.tag);
        write_len(out, body.len());
        out.extend_from_slice(&body);
    }
}

/// Writes the identifier octets (a high tag number in base 128). Why: Ember+ uses tag numbers above 30.
fn write_tag(out: &mut Vec<u8>, class: u8, cons: bool, tag: u32) {
    let first = (class << 6) | if cons { 0x20 } else { 0 };
    if tag < 31 {
        out.push(first | tag as u8);
    } else {
        out.push(first | 0x1f);
        out.extend(base128(tag));
    }
}

/// Writes a definite length (short form below 128). Why: each TLV needs its length.
fn write_len(out: &mut Vec<u8>, n: usize) {
    if n < 0x80 {
        out.push(n as u8);
    } else {
        let b: Vec<u8> = n.to_be_bytes().into_iter().skip_while(|b| *b == 0).collect();
        out.push(0x80 | b.len() as u8);
        out.extend(b);
    }
}

/// Gives `v` in base 128, the high bit set on each octet but the last. Why: high tags and RELATIVE-OIDs.
fn base128(mut v: u32) -> Vec<u8> {
    let mut b = vec![(v & 0x7f) as u8];
    v >>= 7;
    while v > 0 {
        b.push(0x80 | (v & 0x7f) as u8);
        v >>= 7;
    }
    b.reverse();
    b
}

/// Gives the INTEGER content: two's complement, in the fewest bytes. Why: BER requires the shortest form.
pub fn int_bytes(v: i64) -> Vec<u8> {
    let b = v.to_be_bytes();
    let mut i = 0;
    while i < 7 && ((b[i] == 0 && b[i + 1] & 0x80 == 0) || (b[i] == 0xff && b[i + 1] & 0x80 != 0)) {
        i += 1;
    }
    b[i..].to_vec()
}

/// Reads INTEGER content (1 … 8 bytes). Why: each number in a message.
pub fn int_of(b: &[u8]) -> Option<i64> {
    if b.is_empty() || b.len() > 8 {
        return None;
    }
    let mut v: i64 = if b[0] & 0x80 != 0 { -1 } else { 0 };
    for x in b {
        v = (v << 8) | *x as i64;
    }
    Some(v)
}

/// Gives the REAL content (X.690 8.5): base 2, an odd mantissa, the exponent and the mantissa in the fewest bytes.
///
/// Why: real parameters go out with no loss of precision.
pub fn real_bytes(v: f64) -> Vec<u8> {
    if v == 0.0 {
        return if v.is_sign_negative() { vec![0x43] } else { Vec::new() };
    }
    if v.is_nan() {
        return vec![0x42];
    }
    if v.is_infinite() {
        return vec![if v > 0.0 { 0x40 } else { 0x41 }];
    }
    let bits = v.to_bits();
    let neg = bits >> 63 == 1;
    let e = ((bits >> 52) & 0x7ff) as i64;
    let f = bits & ((1 << 52) - 1);
    // v = m · 2^x, where m is an integer.
    let (mut m, mut x) = if e == 0 { (f, -1074) } else { (f | (1 << 52), e - 1075) };
    while m & 1 == 0 {
        m >>= 1;
        x += 1;
    }
    let eb = int_bytes(x);
    let mb: Vec<u8> = m.to_be_bytes().into_iter().skip_while(|b| *b == 0).collect();
    let mut out = vec![0x80 | if neg { 0x40 } else { 0 } | (eb.len() as u8 - 1).min(2)];
    out.extend(eb);
    out.extend(mb);
    out
}

/// Reads REAL content: binary (base 2, 8, 16), the special values, or decimal. Why: providers use each form.
pub fn real_of(b: &[u8]) -> Option<f64> {
    let Some(&first) = b.first() else { return Some(0.0) };
    if first & 0x80 != 0 {
        let neg = first & 0x40 != 0;
        let base: f64 = match (first >> 4) & 3 {
            0 => 2.0,
            1 => 8.0,
            2 => 16.0,
            _ => return None,
        };
        let scale = ((first >> 2) & 3) as i32;
        let (elen, at) = match first & 3 {
            3 => (*b.get(1)? as usize, 2),
            n => (n as usize + 1, 1),
        };
        let exp = int_of(b.get(at..at + elen)?)?;
        let mut m: f64 = 0.0;
        for x in b.get(at + elen..)? {
            m = m * 256.0 + *x as f64;
        }
        let v = m * 2f64.powi(scale) * base.powf(exp as f64);
        Some(if neg { -v } else { v })
    } else if first & 0x40 != 0 {
        match first {
            0x40 => Some(f64::INFINITY),
            0x41 => Some(f64::NEG_INFINITY),
            0x42 => Some(f64::NAN),
            0x43 => Some(-0.0),
            _ => None,
        }
    } else {
        // Decimal (ISO 6093 NR1 / NR2 / NR3).
        String::from_utf8_lossy(&b[1..]).trim().replace(',', ".").parse().ok()
    }
}

/// Gives the RELATIVE-OID content of a path. Why: `Tlv::roid` uses it.
pub fn roid_bytes(path: &[u32]) -> Vec<u8> {
    path.iter().flat_map(|n| base128(*n)).collect()
}

/// Reads RELATIVE-OID content (None when an arc is too large or cut). Why: `Tlv::as_roid` uses it.
pub fn roid_of(b: &[u8]) -> Option<Vec<u32>> {
    let mut out = Vec::new();
    let mut v: u64 = 0;
    for x in b {
        v = (v << 7) | (*x & 0x7f) as u64;
        if v > u32::MAX as u64 {
            return None;
        }
        if x & 0x80 == 0 {
            out.push(v as u32);
            v = 0;
        }
    }
    (b.last().is_none_or(|x| x & 0x80 == 0)).then_some(out)
}

/// The reason why a read failed. Why: the tester and the viewer show the reason.
#[derive(Debug, PartialEq)]
pub enum BerError {
    Truncated,
    BadTag,
    BadLength,
    TooDeep,
}

/// The reason as text ("BER: truncated" …). Why: the errors go into the events and the API.
impl std::fmt::Display for BerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            BerError::Truncated => "BER: truncated",
            BerError::BadTag => "BER: bad tag",
            BerError::BadLength => "BER: bad length",
            BerError::TooDeep => "BER: nested too deep",
        })
    }
}

/// Reads one TLV from the start of `b`. Gives the TLV and the bytes after it.
///
/// Why: glow.rs reads each message with it.
pub fn read(b: &[u8]) -> Result<(Tlv, &[u8]), BerError> {
    read_at(b, 0)
}

/// Reads one TLV at nesting `depth` (max. 64). Why: a deep or bad message must not overflow the stack.
fn read_at(b: &[u8], depth: usize) -> Result<(Tlv, &[u8]), BerError> {
    if depth > 64 {
        return Err(BerError::TooDeep);
    }
    let first = *b.first().ok_or(BerError::Truncated)?;
    let class = first >> 6;
    let cons = first & 0x20 != 0;
    let mut i = 1;
    let mut tag = (first & 0x1f) as u32;
    if tag == 0x1f {
        tag = 0;
        loop {
            let x = *b.get(i).ok_or(BerError::Truncated)?;
            i += 1;
            if tag > (u32::MAX >> 7) {
                return Err(BerError::BadTag);
            }
            tag = (tag << 7) | (x & 0x7f) as u32;
            if x & 0x80 == 0 {
                break;
            }
        }
    }
    let l0 = *b.get(i).ok_or(BerError::Truncated)?;
    i += 1;
    let len: Option<usize> = if l0 < 0x80 {
        Some(l0 as usize)
    } else if l0 == 0x80 {
        None
    } else {
        let n = (l0 & 0x7f) as usize;
        if n > 4 {
            return Err(BerError::BadLength);
        }
        let mut v = 0usize;
        for _ in 0..n {
            v = (v << 8) | *b.get(i).ok_or(BerError::Truncated)? as usize;
            i += 1;
        }
        Some(v)
    };
    match len {
        Some(n) => {
            let body = b.get(i..i + n).ok_or(BerError::Truncated)?;
            let rest = &b[i + n..];
            if !cons {
                return Ok((Tlv::prim(class, tag, body.to_vec()), rest));
            }
            let mut kids = Vec::new();
            let mut r = body;
            while !r.is_empty() {
                let (k, more) = read_at(r, depth + 1)?;
                kids.push(k);
                r = more;
            }
            Ok((Tlv::cons(class, tag, kids), rest))
        }
        None => {
            if !cons {
                return Err(BerError::BadLength);
            }
            let mut kids = Vec::new();
            let mut r = &b[i..];
            loop {
                if r.len() >= 2 && r[0] == 0 && r[1] == 0 {
                    return Ok((Tlv::cons(class, tag, kids), &r[2..]));
                }
                if r.is_empty() {
                    return Err(BerError::Truncated);
                }
                let (k, more) = read_at(r, depth + 1)?;
                kids.push(k);
                r = more;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the INTEGER round trip and the shortest form.
    #[test]
    fn integers_round_trip_in_few_bytes() {
        for v in [0i64, 1, -1, 127, 128, -128, -129, 255, 256, 32767, -32768, i64::MAX, i64::MIN, 30, 32] {
            assert_eq!(int_of(&int_bytes(v)), Some(v), "{v}");
        }
        assert_eq!(int_bytes(127), [0x7f]);
        assert_eq!(int_bytes(128), [0x00, 0x80]);
        assert_eq!(int_bytes(-128), [0x80]);
    }

    /// Checks the REAL round trip, the special values and the decimal form.
    #[test]
    fn reals_round_trip() {
        for v in [0.0, 1.0, -1.0, 0.5, 3.25, -20.0, 1e300, -1e-300, 123.456, f64::MIN_POSITIVE, 5e-324] {
            assert_eq!(real_of(&real_bytes(v)), Some(v), "{v}");
        }
        assert!(real_of(&real_bytes(f64::NAN)).unwrap().is_nan());
        assert_eq!(real_of(&real_bytes(f64::INFINITY)), Some(f64::INFINITY));
        // 1.0 = 1 · 2^0
        assert_eq!(real_bytes(1.0), [0x80, 0x00, 0x01]);
        // A decimal NR3 form is read too.
        assert_eq!(real_of(b"\x03-2.5E0"), Some(-2.5));
    }

    /// Checks the RELATIVE-OID round trip and a cut value.
    #[test]
    fn relative_oids() {
        assert_eq!(roid_bytes(&[1, 2, 300]), [1, 2, 0x82, 0x2c]);
        assert_eq!(roid_of(&[1, 2, 0x82, 0x2c]), Some(vec![1, 2, 300]));
        assert_eq!(roid_of(&[0x82]), None);
    }

    /// Checks the TLV round trip, the indefinite form, a cut message and a high tag number.
    #[test]
    fn tlvs_round_trip_and_indefinite_lengths_read() {
        let t = Tlv::app(3, vec![Tlv::ctx(0, Tlv::int(5)), Tlv::ctx(1, Tlv::set(vec![Tlv::ctx(0, Tlv::utf8(&"x".repeat(300)))]))]);
        let b = t.encode();
        let (back, rest) = read(&b).unwrap();
        assert!(rest.is_empty());
        assert_eq!(back, t);
        assert_eq!(back.field(0).and_then(Tlv::as_int), Some(5));
        // the same in indefinite form: 63 80 a0 80 02 01 05 00 00 00 00
        let ind = [0x63, 0x80, 0xa0, 0x80, 0x02, 0x01, 0x05, 0, 0, 0, 0];
        let (t, rest) = read(&ind).unwrap();
        assert!(rest.is_empty());
        assert_eq!((t.class, t.tag), (APPLICATION, 3));
        assert_eq!(t.field(0).and_then(Tlv::as_int), Some(5));
        assert_eq!(read(&[0x63, 0x05, 0x02]), Err(BerError::Truncated));
        // A high tag number.
        let h = Tlv::prim(APPLICATION, 40, vec![1]).encode();
        assert_eq!(&h[..2], &[0x5f, 40]);
        assert_eq!(read(&h).unwrap().0.tag, 40);
    }
}
