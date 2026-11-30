//! Samsung framing over RFCOMM. Two layouts, both with a CRC-16/XMODEM of the message id and the payload.
//!
//! - Legacy (Buds 2019): `FE`, type byte, size byte, id, payload, CRC low byte first, `EE`.
//! - Plus (Buds+ and later): `FD`, a 2-byte little-endian header, id, payload, CRC low byte first, `DD`.
//!   Header bits 0 to 9 are the size, bit 12 (`0x1000`) the type and bit 13 (`0x2000`) a fragment.
//!
//! The size counts the id, the payload and the 2 CRC bytes. A whole packet is size + 4 bytes in both layouts.

pub const LEGACY_START: u8 = 0xFE;
pub const LEGACY_END: u8 = 0xEE;
pub const START: u8 = 0xFD;
pub const END: u8 = 0xDD;

const SIZE_MASK: u16 = 0x03FF;
const FRAGMENT: u16 = 0x2000;
const TYPE: u16 = 0x1000;
/// The size field covers the id and the 2 CRC bytes at least.
const MIN_SIZE: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Framing {
    /// `FE` ... `EE`, 1-byte type and size.
    Legacy,
    /// `FD` ... `DD`, 2-byte header.
    #[default]
    Plus,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Packet {
    pub id: u8,
    pub payload: Vec<u8>,
    /// The framing the packet came in.
    pub framing: Framing,
}

/// One result of [`Reader::push`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Frame {
    Packet(Packet),
    /// Bytes that are no packet, a packet with a wrong CRC, or a fragment. The reader skips them.
    Bad(Vec<u8>),
}

/// CRC-16/XMODEM: polynomial 0x1021, start 0, no reflection, no final xor.
pub fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0u16, |mut crc, &b| {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
        crc
    })
}

fn build(framing: Framing, header: u16, id: u8, payload: &[u8]) -> Vec<u8> {
    let size = 1 + payload.len() + 2;
    let mut body = Vec::with_capacity(1 + payload.len());
    body.push(id);
    body.extend_from_slice(payload);
    let crc = crc16(&body).to_le_bytes();
    let mut b = Vec::with_capacity(size + 4);
    match framing {
        Framing::Legacy => {
            b.push(LEGACY_START);
            b.push((header & TYPE != 0) as u8);
            b.push(size as u8);
        }
        Framing::Plus => {
            b.push(START);
            b.extend_from_slice(&(header | size as u16).to_le_bytes());
        }
    }
    b.extend_from_slice(&body);
    b.extend_from_slice(&crc);
    b.push(if framing == Framing::Legacy { LEGACY_END } else { END });
    b
}

/// The bytes of a request from the phone: the type and fragment bits are clear.
pub fn encode(framing: Framing, id: u8, payload: &[u8]) -> Vec<u8> { build(framing, 0, id, payload) }

/// The bytes of a push from the buds (type set), for the log and for tests.
pub fn encode_in(framing: Framing, id: u8, payload: &[u8]) -> Vec<u8> { build(framing, TYPE, id, payload) }

/// Joins socket reads into packets. A packet can arrive in parts, and one read can hold many packets. The reader
/// takes both framings: the start byte tells which one a packet has.
#[derive(Default)]
pub struct Reader {
    buf: Vec<u8>,
}

impl Reader {
    pub fn new() -> Self { Self::default() }

    pub fn push(&mut self, bytes: &[u8]) -> Vec<Frame> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            // Zero padding after a packet is not data.
            let zeros = self.buf.iter().take_while(|&&b| b == 0).count();
            self.buf.drain(..zeros);
            // Skip to the next start byte.
            match self.buf.iter().position(|&b| b == START || b == LEGACY_START) {
                None => { if !self.buf.is_empty() { out.push(Frame::Bad(std::mem::take(&mut self.buf))); } break; }
                Some(0) => {}
                Some(i) => { out.push(Frame::Bad(self.buf.drain(..i).collect())); continue; }
            }
            let framing = if self.buf[0] == LEGACY_START { Framing::Legacy } else { Framing::Plus };
            if self.buf.len() < 3 { break; }
            let (size, fragment) = match framing {
                Framing::Legacy => (self.buf[2] as usize, false),
                Framing::Plus => {
                    let h = u16::from_le_bytes([self.buf[1], self.buf[2]]);
                    ((h & SIZE_MASK) as usize, h & FRAGMENT != 0)
                }
            };
            if size < MIN_SIZE {
                // No packet starts here: drop the start byte and look again.
                out.push(Frame::Bad(self.buf.drain(..1).collect()));
                continue;
            }
            let total = size + 4;
            if self.buf.len() < total { break; }
            let end = if framing == Framing::Legacy { LEGACY_END } else { END };
            if self.buf[total - 1] != end {
                out.push(Frame::Bad(self.buf.drain(..1).collect()));
                continue;
            }
            let p: Vec<u8> = self.buf.drain(..total).collect();
            let body = &p[3..total - 3];
            let crc = u16::from_le_bytes([p[total - 3], p[total - 2]]);
            if fragment || crc16(body) != crc {
                out.push(Frame::Bad(p));
                continue;
            }
            out.push(Frame::Packet(Packet { id: body[0], payload: body[1..].to_vec(), framing }));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The captures of GalaxyBudsClient's tests (docs/SAMSUNG-PROTOCOL.md).
    pub const BUDS_REV3: &str = "fe0112610300465f0100000000020107002201a575ee";
    pub const PLUS_REV13: &str = "fd1b10610d00575401001165000000030022010401040100000003001e55dd";

    fn unhex(t: &str) -> Vec<u8> { crate::driver::unhex(t) }

    #[test]
    fn crc_matches_the_captures() {
        // The CRC covers the id and the payload; the wire has it low byte first.
        let plus = unhex(PLUS_REV13);
        assert_eq!(crc16(&plus[3..plus.len() - 3]), 0x551E);
        let buds = unhex(BUDS_REV3);
        assert_eq!(crc16(&buds[3..buds.len() - 3]), 0x75A5);
        assert_eq!(crc16(b"123456789"), 0x31C3);
        assert_eq!(crc16(&[0xA0]), 0xB5EA);
    }

    #[test]
    fn encodes_a_request() {
        assert_eq!(encode(Framing::Plus, 0xA0, &[]), unhex("fd0300a0eab5dd"));
        // Legacy: type 0, size 3.
        let f = encode(Framing::Legacy, 0xA0, &[]);
        assert_eq!(f, unhex("fe0003a0eab5ee"));
    }

    #[test]
    fn encodes_a_push_like_the_buds() {
        let plus = unhex(PLUS_REV13);
        assert_eq!(encode_in(Framing::Plus, 0x61, &plus[4..plus.len() - 3]), plus);
        // The legacy capture has type 1.
        let buds = unhex(BUDS_REV3);
        let mut f = encode(Framing::Legacy, 0x61, &buds[4..buds.len() - 3]);
        f[1] = 1;
        assert_eq!(f, buds);
    }

    #[test]
    fn reads_both_framings() {
        let mut r = Reader::new();
        let got = r.push(&unhex(BUDS_REV3));
        let [Frame::Packet(p)] = &got[..] else { panic!("{got:?}") };
        assert_eq!((p.id, p.framing, p.payload.len()), (0x61, Framing::Legacy, 15));
        let got = r.push(&unhex(PLUS_REV13));
        let [Frame::Packet(p)] = &got[..] else { panic!("{got:?}") };
        assert_eq!((p.id, p.framing, p.payload.len()), (0x61, Framing::Plus, 24));
    }

    #[test]
    fn joins_parts_and_splits_many_with_padding() {
        let a = encode_in(Framing::Plus, 0x77, &[1]);
        let b = encode_in(Framing::Plus, 0x81, &[0]);
        let mut r = Reader::new();
        assert!(r.push(&a[..3]).is_empty());
        let mut rest = a[3..].to_vec();
        rest.extend_from_slice(&[0, 0, 0]);
        rest.extend_from_slice(&b);
        rest.extend_from_slice(&[0, 0]);
        let got = r.push(&rest);
        assert_eq!(got.len(), 2);
        assert!(matches!(&got[0], Frame::Packet(p) if p.id == 0x77 && p.payload == [1]));
        assert!(matches!(&got[1], Frame::Packet(p) if p.id == 0x81 && p.payload == [0]));
    }

    #[test]
    fn resyncs_and_drops_a_bad_crc() {
        let mut bad = encode_in(Framing::Plus, 0x77, &[1]);
        bad[4] ^= 0xFF;
        let good = encode_in(Framing::Plus, 0x81, &[1]);
        let mut all = vec![0x11, 0x22];
        all.extend_from_slice(&bad);
        all.extend_from_slice(&good);
        let got = Reader::new().push(&all);
        assert_eq!(got[0], Frame::Bad(vec![0x11, 0x22]));
        assert!(matches!(got[1], Frame::Bad(_)));
        assert!(matches!(&got[2], Frame::Packet(p) if p.id == 0x81));
        assert_eq!(got.len(), 3);
    }

    #[test]
    fn resyncs_inside_a_false_start() {
        // A stray FD with a size that ends in no DD: the reader moves on to the real packet behind it.
        let good = encode_in(Framing::Plus, 0x81, &[1]);
        let mut all = vec![START, 0x03, 0x10, 0x01, 0x02, 0x03, 0x04];
        all.extend_from_slice(&good);
        let got = Reader::new().push(&all);
        assert!(got.iter().any(|f| matches!(f, Frame::Packet(p) if p.id == 0x81)));
    }

    #[test]
    fn skips_a_fragment() {
        let mut f = encode_in(Framing::Plus, 0x61, &[1, 2]);
        f[2] |= 0x20;
        let got = Reader::new().push(&f);
        assert!(matches!(&got[..], [Frame::Bad(_)]));
    }
}
