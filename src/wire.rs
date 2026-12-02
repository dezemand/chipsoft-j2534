//! The adapter's wire format: frames, command codes, the message header.
//! See `PROTOCOL.md` for the full description.

use crate::error::{Error, Result, j2534, status};

/// Command codes (the vendor driver's names in comments).
pub mod cmd {
    /// GET_INFO: ASCII product and firmware, e.g. `CHIPSOFT J2534 Pro v. 1.5.1`.
    pub const GET_INFO: u16 = 0x01;
    /// GET_SN: 12 bytes.
    pub const GET_SN: u16 = 0x03;
    /// CONNECT: protocol, flags, baud.
    pub const CONNECT: u16 = 0x04;
    pub const DISCONNECT: u16 = 0x05;
    pub const FAST_INIT: u16 = 0x06;
    pub const FIVE_BAUD_INIT: u16 = 0x07;
    /// OPEN_DEVICE: adapter clock (ms) and model number.
    pub const OPEN_DEVICE: u16 = 0x08;
    pub const SET_PARAM: u16 = 0x0B;
    pub const GET_PARAM: u16 = 0x0C;
    /// Battery voltage at OBD pin 16, mV.
    pub const GET_VOLTAGE: u16 = 0x0D;
    pub const SET_PROG_VOLTAGE: u16 = 0x0E;
    pub const WRITE_MSG: u16 = 0x0F;
    pub const READ_MSGS: u16 = 0x10;
    pub const CLEAR_TX: u16 = 0x11;
    pub const CLEAR_RX: u16 = 0x12;
    pub const ADD_FILTER: u16 = 0x17;
    pub const CLEAR_FILTERS: u16 = 0x18;
    pub const DEL_FILTER: u16 = 0x19;
    pub const ADD_PERIODIC: u16 = 0x1A;
    pub const DEL_PERIODIC: u16 = 0x1B;
    pub const CLEAR_PERIODIC: u16 = 0x1C;
    /// CLOSE_DEVICE.
    pub const CLOSE_DEVICE: u16 = 0x20;
    pub const GET_PROG_VOLTAGE: u16 = 0x21;
    /// WRITE_ASYNC: the vendor driver sends this for writes with timeout 0.
    pub const WRITE_ASYNC: u16 = 0x22;
    /// IOCTL_ID: SW_CAN_HS / SW_CAN_NS.
    pub const IOCTL: u16 = 0x23;
}

/// 16-bit sum of the bytes: the checksum in every header.
pub fn checksum(data: &[u8]) -> u16 {
    data.iter().fold(0u16, |s, &b| s.wrapping_add(b as u16))
}

/// A request frame: `u16 command, u16 length, u16 status (0), u16
/// checksum`, then the payload, all little-endian.
pub fn frame(command: u16, payload: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(8 + payload.len());
    f.extend_from_slice(&command.to_le_bytes());
    f.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    f.extend_from_slice(&0u16.to_le_bytes());
    f.extend_from_slice(&checksum(payload).to_le_bytes());
    f.extend_from_slice(payload);
    f
}

/// Check a reply's length the way the vendor driver does.
pub fn reply_len_ok(command: u16, payload: &[u8]) -> bool {
    let n = payload.len();
    match command {
        cmd::GET_SN | 0x02 => n == 12,
        cmd::CONNECT
        | cmd::DISCONNECT
        | 0x0A
        | cmd::SET_PARAM
        | cmd::SET_PROG_VOLTAGE
        | cmd::CLEAR_TX
        | cmd::CLEAR_RX
        | cmd::CLEAR_FILTERS
        | cmd::DEL_FILTER
        | cmd::DEL_PERIODIC
        | cmd::CLEAR_PERIODIC
        | cmd::IOCTL => n == 0,
        cmd::FAST_INIT => n == 0 || (n >= 16 && n == 16 + u16_at(payload, 8) as usize),
        cmd::FIVE_BAUD_INIT => n == 2 || n == 3,
        cmd::OPEN_DEVICE | cmd::CLOSE_DEVICE => n == 8,
        cmd::GET_PARAM | cmd::GET_VOLTAGE | cmd::ADD_FILTER | cmd::GET_PROG_VOLTAGE => n == 4,
        cmd::ADD_PERIODIC => n == 2,
        _ => true,
    }
}

pub(crate) fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

pub(crate) fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

/// Little-endian u32 fields back to back.
pub(crate) fn u32s(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Longest message data J2534 allows.
pub const MAX_DATA: usize = 4128;

/// A J2534 message: what is written, what is read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
    pub protocol: u32,
    /// RxStatus bits of a received message (see [`crate::rx_status`]).
    pub rx_status: u32,
    /// TxFlags of a message to send (see [`crate::tx_flags`]).
    pub tx_flags: u32,
    /// Adapter time, ms.
    pub timestamp_ms: u32,
    /// For CAN and ISO 15765 the 4-byte ID comes first. K-line messages
    /// carry header and data without the checksum.
    pub data: Vec<u8>,
}

impl Message {
    pub fn new(protocol: u32, data: impl Into<Vec<u8>>) -> Self {
        Self {
            protocol,
            data: data.into(),
            ..Default::default()
        }
    }

    pub fn with_tx_flags(mut self, tx_flags: u32) -> Self {
        self.tx_flags = tx_flags;
        self
    }
}

/// The 16-byte header in front of every message: protocol, timestamp,
/// length, flags (TxFlags out, RxStatus in), and a u16 that is "response
/// wanted" in a fast init request and an error code in a received message.
pub(crate) fn encode_msg(
    protocol: u32,
    timestamp_ms: u32,
    flags: u32,
    extra: u16,
    data: &[u8],
) -> Vec<u8> {
    let mut m = Vec::with_capacity(16 + data.len());
    m.extend_from_slice(&protocol.to_le_bytes());
    m.extend_from_slice(&timestamp_ms.to_le_bytes());
    m.extend_from_slice(&(data.len() as u16).to_le_bytes());
    m.extend_from_slice(&flags.to_le_bytes());
    m.extend_from_slice(&extra.to_le_bytes());
    m.extend_from_slice(data);
    m
}

/// A received message and its error code; returns its size too.
pub(crate) fn decode_msg(b: &[u8]) -> Result<(Message, u16, usize)> {
    let bad = |w: &str| Error::new(j2534::ERR_FAILED, format!("malformed message: {w}"));
    if b.len() < 16 {
        return Err(bad("header cut short"));
    }
    let len = u16_at(b, 8) as usize;
    if b.len() < 16 + len {
        return Err(bad("data cut short"));
    }
    let m = Message {
        protocol: u32_at(b, 0),
        timestamp_ms: u32_at(b, 4),
        rx_status: u32_at(b, 10),
        tx_flags: 0,
        data: b[16..16 + len].to_vec(),
    };
    Ok((m, u16_at(b, 14), 16 + len))
}

/// Messages in a READ_MSGS reply: `u16 count, u16 unused`, then the
/// messages back to back. Each comes with its error code.
pub(crate) fn decode_read(b: &[u8]) -> Result<Vec<(Message, u16)>> {
    if b.is_empty() {
        return Ok(Vec::new());
    }
    if b.len() < 4 {
        return Err(Error::from_status(status::BAD_LENGTH, "read"));
    }
    let count = u16_at(b, 0) as usize;
    let mut out = Vec::with_capacity(count);
    let mut at = 4;
    for _ in 0..count {
        let (m, err, n) = decode_msg(&b[at..])?;
        out.push((m, err));
        at += n;
    }
    Ok(out)
}

/// One 21-byte block of an ADD_FILTER request: data (max 12), length,
/// protocol, TxFlags.
pub(crate) fn filter_block(data: &[u8], protocol: u32, tx_flags: u32) -> Vec<u8> {
    let mut b = [0u8; 12].to_vec();
    b[..data.len()].copy_from_slice(data);
    b.push(data.len() as u8);
    b.extend_from_slice(&protocol.to_le_bytes());
    b.extend_from_slice(&tx_flags.to_le_bytes());
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_match_the_real_adapter() {
        // captured from a CHIPSOFT J2534 Pro, firmware 1.5.1
        assert_eq!(frame(0x0d, &[]), [0x0d, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(checksum(b"CHIPSOFT J2534 Pro v. 1.5.1"), 0x06c0);
        let sn = [0xe3, 0xd7, 0xb0, 0x67, 0xa6, 0x66, 0x8a, 0x7d, 4, 0, 0, 0];
        assert_eq!(checksum(&sn), 0x04e8);
        // connect ISO 14230 at 10,400 baud
        assert_eq!(
            frame(cmd::CONNECT, &u32s(&[4, 0, 10_400])),
            [
                4, 0, 12, 0, 0, 0, 0xcc, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0xa0, 0x28, 0, 0
            ]
        );
    }

    #[test]
    fn message_round_trip() {
        let raw = encode_msg(4, 1234, 0x100, 0, &[0x83, 0xf1, 0x11, 0xc1]);
        assert_eq!(raw.len(), 20);
        let (m, err, n) = decode_msg(&raw).unwrap();
        assert_eq!(
            (m.protocol, m.timestamp_ms, m.rx_status, err, n),
            (4, 1234, 0x100, 0, 20)
        );
        assert_eq!(m.data, [0x83, 0xf1, 0x11, 0xc1]);
        assert!(decode_msg(&raw[..18]).is_err());
    }

    #[test]
    fn reply_lengths() {
        assert!(reply_len_ok(cmd::GET_VOLTAGE, &[0; 4]));
        assert!(!reply_len_ok(cmd::GET_VOLTAGE, &[0; 3]));
        assert!(reply_len_ok(cmd::FAST_INIT, &[]));
        let fi = encode_msg(4, 0, 0, 0, &[1, 2, 3]);
        assert!(reply_len_ok(cmd::FAST_INIT, &fi));
        assert!(!reply_len_ok(cmd::FAST_INIT, &fi[..18]));
        assert!(reply_len_ok(cmd::READ_MSGS, &[1, 2, 3]), "not checked");
    }

    #[test]
    fn filter_blocks_are_21_bytes() {
        let b = filter_block(&[0xff, 0x00], 4, 0);
        assert_eq!(b.len(), 21);
        assert_eq!(b[12], 2);
        assert_eq!(&b[13..17], [4, 0, 0, 0]);
    }
}
