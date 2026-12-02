//! Errors: J2534 status codes, plus the adapter's own status when the
//! error came from the adapter.

use std::fmt;

/// J2534 status codes.
pub mod j2534 {
    pub const STATUS_NOERROR: u32 = 0x00;
    pub const ERR_NOT_SUPPORTED: u32 = 0x01;
    pub const ERR_INVALID_CHANNEL_ID: u32 = 0x02;
    pub const ERR_INVALID_PROTOCOL_ID: u32 = 0x03;
    pub const ERR_NULL_PARAMETER: u32 = 0x04;
    pub const ERR_INVALID_IOCTL_VALUE: u32 = 0x05;
    pub const ERR_INVALID_FLAGS: u32 = 0x06;
    pub const ERR_FAILED: u32 = 0x07;
    pub const ERR_DEVICE_NOT_CONNECTED: u32 = 0x08;
    pub const ERR_TIMEOUT: u32 = 0x09;
    pub const ERR_INVALID_MSG: u32 = 0x0A;
    pub const ERR_INVALID_TIME_INTERVAL: u32 = 0x0B;
    pub const ERR_EXCEEDED_LIMIT: u32 = 0x0C;
    pub const ERR_INVALID_MSG_ID: u32 = 0x0D;
    pub const ERR_DEVICE_IN_USE: u32 = 0x0E;
    pub const ERR_INVALID_IOCTL_ID: u32 = 0x0F;
    pub const ERR_BUFFER_EMPTY: u32 = 0x10;
    pub const ERR_BUFFER_FULL: u32 = 0x11;
    pub const ERR_BUFFER_OVERFLOW: u32 = 0x12;
    pub const ERR_PIN_INVALID: u32 = 0x13;
    pub const ERR_CHANNEL_IN_USE: u32 = 0x14;
    pub const ERR_MSG_PROTOCOL_ID: u32 = 0x15;
    pub const ERR_INVALID_FILTER_ID: u32 = 0x16;
    pub const ERR_NO_FLOW_CONTROL: u32 = 0x17;
    pub const ERR_NOT_UNIQUE: u32 = 0x18;
    pub const ERR_INVALID_BAUDRATE: u32 = 0x19;
    pub const ERR_INVALID_DEVICE_ID: u32 = 0x1A;
}

/// Adapter status codes (the `status` field of a reply) worth naming. The
/// vendor driver shares this numbering with its own internal errors.
pub mod status {
    /// No reply in time.
    pub const NO_REPLY: u16 = 0x05;
    /// Reply length not what the command returns.
    pub const BAD_LENGTH: u16 = 0x08;
    /// Read: nothing arrived within the wait.
    pub const READ_EMPTY: u16 = 0x0F;
    pub const INVALID_IOCTL_PARAM: u16 = 0x10;
    /// No K-line voltage: the adapter is not powered from the car.
    pub const KLINE_NO_POWER: u16 = 0x11;
    pub const INVALID_BAUD: u16 = 0x1B;
    pub const ZERO_MESSAGES: u16 = 0x1F;
    pub const TOO_MANY_FILTERS: u16 = 0x22;
    pub const FILTER_EXISTS: u16 = 0x23;
    pub const FILTER_NOT_FOUND: u16 = 0x25;
    pub const PROTOCOL_NOT_SUPPORTED: u16 = 0x26;
    /// A received K-line frame was invalid; the vendor driver drops it.
    pub const INVALID_KWP_MSG: u16 = 0x27;
    /// Stop periodic: there are no periodic messages.
    pub const NO_PERIODIC: u16 = 0x30;
    pub const PERIODIC_NOT_FOUND: u16 = 0x31;
    pub const TOO_MANY_PERIODIC: u16 = 0x32;
    pub const INVALID_VOLTAGE: u16 = 0x38;
    pub const INVALID_PIN: u16 = 0x39;
    pub const INVALID_CAN_BAUD: u16 = 0x41;
    /// A `_PS` channel was used before J1962_PINS was set.
    pub const NEED_J1962_PINS: u16 = 0x45;
    pub const PROTOCOL_ALREADY_OPEN: u16 = 0x49;
    pub const PROTOCOL_NOT_OPEN: u16 = 0x4A;
    pub const INVALID_CAN_FLAGS: u16 = 0x4F;
    pub const INVALID_KLINE_FLAGS: u16 = 0x50;
    pub const UNKNOWN_PROTOCOL: u16 = 0x51;
    pub const DEVICE_NOT_OPEN: u16 = 0x54;
    /// Stop filter: no filter with that ID.
    pub const FILTER_ID_NOT_FOUND: u16 = 0x5D;
    /// Fast init: the ECU did not answer.
    pub const FAST_INIT_NO_RESPONSE: u16 = 0x56;
    /// Five-baud init: the ECU did not answer.
    pub const FIVE_BAUD_NO_RESPONSE: u16 = 0x57;
    pub const PINS_IN_USE: u16 = 0x86;
    pub const INCOMPATIBLE_FIRMWARE: u16 = 0x88;
    pub const INVALID_BAUD_FOR_PROTOCOL: u16 = 0x8F;
    pub const INVALID_CHANNEL: u16 = 0x90;
    pub const INVALID_INTERVAL: u16 = 0x96;
    pub const INVALID_PERIODIC_LEN: u16 = 0x99;
    pub const INVALID_PIN_CONFIG_CAN: u16 = 0xB5;
    pub const INVALID_PROTOCOL_FOR_PINS: u16 = 0xBC;
    pub const DATA_BUS_NOT_CONNECTED: u16 = 0xBD;
    pub const INVALID_PIN_CONFIG: u16 = 0xC7;
    pub const INVALID_CAN_MIXED_VALUE: u16 = 0xCC;
    pub const MIXED_PROTOCOL_ALREADY_OPEN: u16 = 0xCD;
    /// Single-wire CAN needs vehicle voltage (seen on USB power alone).
    pub const SW_CAN_NO_VOLTAGE: u16 = 0xD4;
}

/// The J2534 code the vendor driver reports for an adapter status.
pub fn j2534_code(adapter_status: u16) -> u32 {
    use j2534::*;
    match adapter_status {
        0 => STATUS_NOERROR,
        0x0F | 0x1F | 0x25 | 0x37 | 0x40 | 0x5F | 0x85 | 0x9C | 0xCF => ERR_BUFFER_EMPTY,
        0x10 | 0x21 => ERR_NOT_SUPPORTED,
        0x1D | 0x55 | 0xBE | 0xC8 | 0xCE | 0xD0 => ERR_TIMEOUT,
        0x22 | 0x32 => ERR_EXCEEDED_LIMIT,
        0x23 => ERR_NOT_UNIQUE,
        0x41 | 0x8F => ERR_INVALID_BAUDRATE,
        0x45 => ERR_PIN_INVALID,
        0x4F | 0x50 => ERR_INVALID_FLAGS,
        0x51 => ERR_INVALID_PROTOCOL_ID,
        0x54 | 0x8B | 0x8C => ERR_DEVICE_NOT_CONNECTED,
        0x8A => ERR_NULL_PARAMETER,
        0x8D => ERR_INVALID_DEVICE_ID,
        0x90 => ERR_INVALID_CHANNEL_ID,
        0x91 | 0x97..=0x99 | 0xA5..=0xAA | 0xB2 => ERR_INVALID_MSG,
        0x96 => ERR_INVALID_TIME_INTERVAL,
        0xA1 => ERR_BUFFER_OVERFLOW,
        _ => ERR_FAILED,
    }
}

fn describe(s: u16) -> Option<&'static str> {
    use status::*;
    Some(match s {
        NO_REPLY => "no reply from the adapter",
        BAD_LENGTH => "reply has the wrong length",
        READ_EMPTY | ZERO_MESSAGES => "no messages received",
        INVALID_IOCTL_PARAM => "parameter not supported",
        KLINE_NO_POWER => "K-line not found; is the adapter powered from the car?",
        INVALID_BAUD | INVALID_CAN_BAUD | INVALID_BAUD_FOR_PROTOCOL => "invalid baud rate",
        TOO_MANY_FILTERS => "too many filters (max 64)",
        FILTER_EXISTS => "filter already exists",
        FILTER_NOT_FOUND => "filter not found",
        PROTOCOL_NOT_SUPPORTED | UNKNOWN_PROTOCOL => "protocol not supported by this adapter",
        INVALID_KWP_MSG => "invalid K-line message",
        NO_PERIODIC => "no periodic messages",
        PERIODIC_NOT_FOUND => "periodic message not found",
        FILTER_ID_NOT_FOUND => "filter not found",
        SW_CAN_NO_VOLTAGE => "single-wire CAN: no vehicle voltage",
        TOO_MANY_PERIODIC => "too many periodic messages (max 5)",
        INVALID_VOLTAGE => "invalid programming voltage",
        INVALID_PIN => "invalid pin",
        NEED_J1962_PINS => "set J1962_PINS first",
        PROTOCOL_ALREADY_OPEN => "protocol already connected",
        PROTOCOL_NOT_OPEN => "protocol not connected",
        INVALID_CAN_FLAGS => "invalid connect flags for CAN",
        INVALID_KLINE_FLAGS => "invalid connect flags for K-line",
        DEVICE_NOT_OPEN => "device not open",
        FAST_INIT_NO_RESPONSE => "fast init: no response from the ECU",
        FIVE_BAUD_NO_RESPONSE => "five-baud init: no response from the ECU",
        PINS_IN_USE => "J1962 pins in use by another channel",
        INCOMPATIBLE_FIRMWARE => "unsupported adapter firmware (1.5.x needed)",
        INVALID_CHANNEL => "invalid channel",
        INVALID_INTERVAL => "interval must be 5..=65535 ms",
        INVALID_PERIODIC_LEN => "periodic message must be 1..=12 bytes",
        INVALID_PIN_CONFIG_CAN => "invalid pins for CAN",
        INVALID_PROTOCOL_FOR_PINS => "protocol does not take J1962_PINS",
        DATA_BUS_NOT_CONNECTED => "data bus not connected",
        INVALID_PIN_CONFIG => "invalid pin configuration",
        INVALID_CAN_MIXED_VALUE => "CAN_MIXED_FORMAT must be 0, 1 or 2",
        MIXED_PROTOCOL_ALREADY_OPEN => "the matching CAN channel is already open",
        _ => return None,
    })
}

/// A failed operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// J2534 status code (see [`j2534`]).
    pub code: u32,
    /// The adapter's status (see [`status`]), when it came from the adapter
    /// or is one the vendor driver would have produced.
    pub status: Option<u16>,
    pub message: String,
}

impl Error {
    pub fn new(code: u32, message: impl Into<String>) -> Self {
        Self {
            code,
            status: None,
            message: message.into(),
        }
    }

    /// From an adapter status, with the vendor driver's J2534 mapping.
    pub fn from_status(s: u16, context: &str) -> Self {
        let what = describe(s).map_or_else(|| format!("adapter status {s:#04x}"), str::to_string);
        Self {
            code: j2534_code(s),
            status: Some(s),
            message: format!("{context}: {what}"),
        }
    }

    /// The ECU did not answer a fast or five-baud init.
    pub fn is_no_response(&self) -> bool {
        matches!(
            self.status,
            Some(status::FAST_INIT_NO_RESPONSE | status::FIVE_BAUD_NO_RESPONSE)
        )
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (J2534 {:#04x})", self.message, self.code)
    }
}

impl std::error::Error for Error {}

pub type Result<T, E = Error> = std::result::Result<T, E>;
