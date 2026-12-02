//! J2534 constants and the adapter models.

/// J2534 protocol IDs the adapters accept (J2534-1, J2534-2 and two vendor
/// protocols). Which ones a given adapter supports: [`Model::supports`].
pub mod protocol {
    pub const ISO9141: u32 = 0x03;
    pub const ISO14230: u32 = 0x04;
    pub const CAN: u32 = 0x05;
    pub const ISO15765: u32 = 0x06;
    pub const ISO9141_PS: u32 = 0x8002;
    pub const ISO14230_PS: u32 = 0x8003;
    pub const CAN_PS: u32 = 0x8004;
    pub const ISO15765_PS: u32 = 0x8005;
    pub const SW_ISO15765_PS: u32 = 0x8007;
    pub const SW_CAN_PS: u32 = 0x8008;
    pub const GM_UART_PS: u32 = 0x8009;
    pub const FT_CAN_PS: u32 = 0x800F;
    pub const FT_ISO15765_PS: u32 = 0x8010;
    /// Vendor protocol: ISO 9141 over the adapter's RS485 line.
    pub const RS485_ISO9141: u32 = 0x10000;
    /// Vendor protocol: ISO 14230 over the adapter's RS485 line.
    pub const RS485_ISO14230: u32 = 0x10001;
}

/// J2534 connect flags.
pub mod connect_flags {
    pub const CAN_29BIT_ID: u32 = 0x100;
    pub const ISO9141_NO_CHECKSUM: u32 = 0x200;
    pub const CAN_ID_BOTH: u32 = 0x800;
    pub const ISO9141_K_LINE_ONLY: u32 = 0x1000;
}

/// J2534 TxFlags.
pub mod tx_flags {
    pub const ISO15765_FRAME_PAD: u32 = 0x40;
    pub const ISO15765_ADDR_TYPE: u32 = 0x80;
    pub const CAN_29BIT_ID: u32 = 0x100;
    pub const WAIT_P3_MIN_ONLY: u32 = 0x200;
    pub const SW_CAN_HV_TX: u32 = 0x400;
}

/// J2534 RxStatus bits.
pub mod rx_status {
    /// A copy of a message this channel sent (LOOPBACK).
    pub const TX_MSG_TYPE: u32 = 0x01;
    pub const START_OF_MESSAGE: u32 = 0x02;
    pub const ISO15765_PADDING_ERROR: u32 = 0x10;
    pub const TX_INDICATION: u32 = 0x08;
    pub const ISO15765_ADDR_TYPE: u32 = 0x80;
    pub const CAN_29BIT_ID: u32 = 0x100;
}

/// J2534 filter types.
pub mod filter {
    pub const PASS: u32 = 0x01;
    pub const BLOCK: u32 = 0x02;
    pub const FLOW_CONTROL: u32 = 0x03;
}

/// J2534 configuration parameter IDs (GET_CONFIG / SET_CONFIG). Values go
/// to the adapter unchanged; units are J2534's.
pub mod config {
    pub const DATA_RATE: u32 = 0x01;
    pub const LOOPBACK: u32 = 0x03;
    pub const NODE_ADDRESS: u32 = 0x04;
    pub const NETWORK_LINE: u32 = 0x05;
    /// Min gap between ECU response bytes, 0.5 ms units.
    pub const P1_MIN: u32 = 0x06;
    /// Max gap between ECU response bytes, 0.5 ms units.
    pub const P1_MAX: u32 = 0x07;
    pub const P2_MIN: u32 = 0x08;
    pub const P2_MAX: u32 = 0x09;
    /// Min time between ECU response and next request, 0.5 ms units.
    pub const P3_MIN: u32 = 0x0A;
    pub const P3_MAX: u32 = 0x0B;
    /// Min gap between tester request bytes, 0.5 ms units.
    pub const P4_MIN: u32 = 0x0C;
    pub const P4_MAX: u32 = 0x0D;
    pub const W1: u32 = 0x0E;
    pub const W2: u32 = 0x0F;
    pub const W3: u32 = 0x10;
    pub const W4: u32 = 0x11;
    pub const W5: u32 = 0x12;
    /// Bus idle before a fast init, ms.
    pub const TIDLE: u32 = 0x13;
    /// Fast init low time, ms.
    pub const TINIL: u32 = 0x14;
    /// Fast init total wake-up time (low + high), ms.
    pub const TWUP: u32 = 0x15;
    pub const PARITY: u32 = 0x16;
    pub const BIT_SAMPLE_POINT: u32 = 0x17;
    pub const SYNC_JUMP_WIDTH: u32 = 0x18;
    pub const W0: u32 = 0x19;
    pub const T1_MAX: u32 = 0x1A;
    pub const T2_MAX: u32 = 0x1B;
    pub const T4_MAX: u32 = 0x1C;
    pub const T5_MAX: u32 = 0x1D;
    pub const ISO15765_BS: u32 = 0x1E;
    pub const ISO15765_STMIN: u32 = 0x1F;
    pub const DATA_BITS: u32 = 0x20;
    pub const FIVE_BAUD_MOD: u32 = 0x21;
    pub const BS_TX: u32 = 0x22;
    pub const STMIN_TX: u32 = 0x23;
    pub const T3_MAX: u32 = 0x24;
    pub const ISO15765_WFT_MAX: u32 = 0x25;
    /// J2534-2: 0 off, 1 on, 2 CAN and ISO 15765 on one channel.
    pub const CAN_MIXED_FORMAT: u32 = 0x8000;
    /// J2534-2: pins for a `_PS` protocol, `0x0000PPSS` (two pin numbers).
    pub const J1962_PINS: u32 = 0x8001;
}

/// Programming-voltage values with a special meaning.
pub mod voltage {
    pub const SHORT_TO_GROUND: u32 = 0xFFFF_FFFE;
    pub const VOLTAGE_OFF: u32 = 0xFFFF_FFFF;
    /// Pin 0 in J2534 means the auxiliary output.
    pub const AUX_PIN: u32 = 0;
}

/// Which CHIPSOFT J2534 adapter is attached (from the adapter itself).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Model {
    Lite,
    Mid,
    Pro,
    /// A model number this library does not know.
    Unknown(i32),
}

const LITE: &[u32] = &[
    protocol::ISO9141,
    protocol::ISO14230,
    protocol::CAN,
    protocol::ISO15765,
    protocol::GM_UART_PS,
    protocol::RS485_ISO9141,
    protocol::RS485_ISO14230,
];

const MID_EXTRA: &[u32] = &[
    protocol::CAN_PS,
    protocol::ISO15765_PS,
    protocol::SW_ISO15765_PS,
    protocol::SW_CAN_PS,
    protocol::FT_CAN_PS,
    protocol::FT_ISO15765_PS,
];

const PRO_EXTRA: &[u32] = &[protocol::ISO9141_PS, protocol::ISO14230_PS];

impl Model {
    /// From the model number the adapter reports when opened.
    pub fn from_raw(n: i32) -> Self {
        match n {
            2 | -1 => Model::Lite,
            3 => Model::Mid,
            4 => Model::Pro,
            n => Model::Unknown(n),
        }
    }

    /// Whether the adapter accepts `protocol` (the vendor driver's rule).
    pub fn supports(self, protocol: u32) -> bool {
        let tiers: &[&[u32]] = match self {
            Model::Lite => &[LITE],
            Model::Mid => &[LITE, MID_EXTRA],
            Model::Pro => &[LITE, MID_EXTRA, PRO_EXTRA],
            Model::Unknown(_) => &[],
        };
        tiers.iter().any(|t| t.contains(&protocol))
    }

    /// The pin the vendor driver uses for programming voltage on "AUX"
    /// (pin 0) with its shipped settings: 12 on Mid and Pro.
    pub fn default_aux_pin(self) -> u32 {
        match self {
            Model::Mid | Model::Pro => 12,
            _ => voltage::AUX_PIN,
        }
    }
}

/// Inclusive baud range the vendor driver allows for `protocol`, if any.
pub fn baud_range(protocol: u32) -> Option<(u32, u32)> {
    use protocol::*;
    match protocol {
        ISO9141 | ISO14230 | ISO9141_PS | ISO14230_PS | GM_UART_PS | RS485_ISO9141
        | RS485_ISO14230 => Some((1, 115_200)),
        CAN | ISO15765 | CAN_PS | ISO15765_PS | FT_CAN_PS | FT_ISO15765_PS => {
            Some((2_400, 1_000_000))
        }
        SW_ISO15765_PS | SW_CAN_PS => Some((2_400, 83_333)),
        _ => None,
    }
}

/// J1962 pins a channel uses without J1962_PINS (none for `_PS` ones).
pub(crate) fn default_pins(protocol: u32, flags: u32) -> Vec<u8> {
    use protocol::*;
    match protocol {
        ISO9141 | ISO14230 if flags & connect_flags::ISO9141_K_LINE_ONLY != 0 => vec![7],
        ISO9141 | ISO14230 => vec![7, 15],
        CAN | ISO15765 | RS485_ISO9141 | RS485_ISO14230 => vec![6, 14],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_nest() {
        assert!(Model::Lite.supports(protocol::ISO14230));
        assert!(!Model::Lite.supports(protocol::SW_CAN_PS));
        assert!(Model::Mid.supports(protocol::SW_CAN_PS));
        assert!(!Model::Mid.supports(protocol::ISO14230_PS));
        assert!(Model::Pro.supports(protocol::ISO14230_PS));
        assert!(!Model::Pro.supports(0x01), "no J1850");
        assert_eq!(Model::from_raw(4), Model::Pro);
        assert_eq!(Model::from_raw(-1), Model::Lite);
    }
}
