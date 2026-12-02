//! Device tests against a scripted adapter.

use std::collections::VecDeque;
use std::io;
use std::time::Duration;

use crate::wire::{cmd, encode_msg, frame, u32s};
use crate::*;

/// Replays one scripted reply per request and records the requests.
#[derive(Default)]
struct Fake {
    written: Vec<Vec<u8>>,
    replies: VecDeque<Vec<u8>>,
    pending: VecDeque<u8>,
}

impl Port for Fake {
    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        self.written.push(data.to_vec());
        if let Some(r) = self.replies.pop_front() {
            self.pending.extend(r);
        }
        Ok(())
    }
    fn read(&mut self, buf: &mut [u8], _t: Duration) -> io::Result<usize> {
        let n = buf.len().min(self.pending.len());
        for b in buf.iter_mut().take(n) {
            *b = self.pending.pop_front().unwrap();
        }
        Ok(n)
    }
    fn discard_input(&mut self) -> io::Result<()> {
        self.pending.clear();
        Ok(())
    }
}

fn reply(command: u16, status: u16, payload: &[u8]) -> Vec<u8> {
    let mut f = frame(command, payload);
    f[4..6].copy_from_slice(&status.to_le_bytes());
    f
}

const PRO: &[u8] = b"CHIPSOFT J2534 Pro v. 1.5.1";

/// An opened device of `model` (2 Lite, 3 Mid, 4 Pro); `then` are the
/// replies to the requests the test makes, plus CLOSE_DEVICE on drop.
fn device(model: u32, then: Vec<Vec<u8>>) -> Device<Fake> {
    let mut f = Fake::default();
    f.replies
        .push_back(reply(cmd::OPEN_DEVICE, 0, &u32s(&[1, model])));
    f.replies.push_back(reply(cmd::GET_INFO, 0, PRO));
    f.replies.extend(then);
    f.replies.push_back(reply(cmd::CLOSE_DEVICE, 0, &[0; 8]));
    let d = Device::new(f).unwrap();
    assert_eq!(d.port().written.len(), 2);
    d
}

fn ok(command: u16) -> Vec<u8> {
    reply(command, 0, &[])
}

/// The request payload of the `i`-th request after opening.
fn sent(d: &Device<Fake>, i: usize) -> (u16, Vec<u8>) {
    let w = &d.port().written[2 + i];
    (u16::from_le_bytes([w[0], w[1]]), w[8..].to_vec())
}

#[test]
fn open_sequence_model_and_info() {
    let d = device(4, vec![]);
    assert_eq!(d.port().written[0], frame(cmd::OPEN_DEVICE, &[]));
    assert_eq!(d.port().written[1], frame(cmd::GET_INFO, &[]));
    assert_eq!(d.model(), Model::Pro);
    assert_eq!(d.info(), "CHIPSOFT J2534 Pro v. 1.5.1");
    assert_eq!(d.firmware_version(), Some("1.5.1"));
    let w = d.port().written.len();
    drop(d); // sends CLOSE_DEVICE; nothing to inspect afterwards
    assert_eq!(w, 2);
}

#[test]
fn other_firmware_is_refused_then_closed() {
    let mut f = Fake::default();
    f.replies
        .push_back(reply(cmd::OPEN_DEVICE, 0, &u32s(&[0, 4])));
    f.replies
        .push_back(reply(cmd::GET_INFO, 0, b"CHIPSOFT J2534 Pro v. 1.4.0"));
    f.replies.push_back(reply(cmd::CLOSE_DEVICE, 0, &[0; 8]));
    let e = Device::new(f).err().unwrap();
    assert_eq!(e.status, Some(status::INCOMPATIBLE_FIRMWARE));
    assert_eq!(e.code, j2534::ERR_FAILED);
}

#[test]
fn adapter_status_maps_to_j2534() {
    let mut d = device(
        4,
        vec![
            reply(cmd::GET_VOLTAGE, 0, &13_800u32.to_le_bytes()),
            reply(cmd::GET_VOLTAGE, 0x54, &[]),
        ],
    );
    assert_eq!(d.battery_mv().unwrap(), 13_800);
    let e = d.battery_mv().unwrap_err();
    assert_eq!(
        (e.code, e.status),
        (j2534::ERR_DEVICE_NOT_CONNECTED, Some(0x54))
    );
    assert_eq!(j2534_code(0x0F), j2534::ERR_BUFFER_EMPTY);
    assert_eq!(j2534_code(0xBD), j2534::ERR_FAILED);
}

#[test]
fn bad_replies_are_rejected() {
    let mut bad_sum = reply(cmd::GET_VOLTAGE, 0, &[1, 0, 0, 0]);
    bad_sum[6] ^= 1;
    let mut d = device(
        4,
        vec![
            bad_sum,
            reply(cmd::GET_INFO, 0, PRO),           // wrong command
            reply(cmd::GET_VOLTAGE, 0, &[1, 0, 0]), // wrong length
        ],
    );
    assert!(d.battery_mv().unwrap_err().message.contains("checksum"));
    assert!(d.battery_mv().is_err());
    assert_eq!(d.battery_mv().unwrap_err().status, Some(status::BAD_LENGTH));
}

#[test]
fn connect_checks_model_baud_and_duplicates() {
    let mut d = device(2, vec![ok(cmd::CONNECT)]); // Lite
    let e = d.connect(protocol::SW_CAN_PS, 0, 33_333).unwrap_err();
    assert_eq!(e.status, Some(status::PROTOCOL_NOT_SUPPORTED));
    let e = d.connect(protocol::CAN, 0, 2_000_000).unwrap_err();
    assert_eq!(e.code, j2534::ERR_INVALID_BAUDRATE);
    assert_eq!(d.port().written.len(), 2, "nothing sent");
    assert_eq!(d.connect(protocol::ISO14230, 0, 10_400).unwrap(), 4);
    assert_eq!(sent(&d, 0), (cmd::CONNECT, u32s(&[4, 0, 10_400])));
    let e = d.connect(protocol::ISO14230, 0, 10_400).unwrap_err();
    assert_eq!(e.status, Some(status::PROTOCOL_ALREADY_OPEN));
}

#[test]
fn ps_channels_need_pins() {
    let mut d = device(
        4,
        vec![ok(cmd::CONNECT), ok(cmd::SET_PARAM), ok(cmd::CLEAR_RX)],
    );
    let ch = d.connect(protocol::ISO14230_PS, 0, 10_400).unwrap();
    let e = d.clear_rx(ch).unwrap_err();
    assert_eq!(
        (e.code, e.status),
        (j2534::ERR_PIN_INVALID, Some(status::NEED_J1962_PINS))
    );
    // same pin twice is refused before sending
    assert_eq!(
        d.set_config(ch, &[(config::J1962_PINS, 0x0707)])
            .unwrap_err()
            .status,
        Some(status::INVALID_PIN_CONFIG)
    );
    d.set_config(ch, &[(config::J1962_PINS, 0x0700)]).unwrap();
    assert_eq!(
        sent(&d, 1),
        (cmd::SET_PARAM, u32s(&[0x8003, 0x8001, 0x0700]))
    );
    d.clear_rx(ch).unwrap();
}

#[test]
fn pins_in_use_by_another_channel() {
    let mut d = device(4, vec![ok(cmd::CONNECT), ok(cmd::CONNECT)]);
    d.connect(protocol::ISO14230, 0, 10_400).unwrap(); // pins 7 and 15
    let ch = d.connect(protocol::ISO9141_PS, 0, 10_400).unwrap();
    let e = d
        .set_config(ch, &[(config::J1962_PINS, 0x0700)])
        .unwrap_err();
    assert_eq!(e.status, Some(status::PINS_IN_USE));
}

#[test]
fn filters_and_periodic_messages() {
    let mut d = device(
        4,
        vec![
            ok(cmd::CONNECT),
            reply(cmd::ADD_FILTER, 0, &7u32.to_le_bytes()),
            ok(cmd::DEL_FILTER),
            reply(cmd::ADD_PERIODIC, 0, &3u16.to_le_bytes()),
            ok(cmd::DEL_PERIODIC),
        ],
    );
    let ch = d.connect(protocol::ISO14230, 0, 10_400).unwrap();
    assert_eq!(d.pass_all(ch).unwrap(), 7);
    let (c, p) = sent(&d, 1);
    assert_eq!((c, p.len()), (cmd::ADD_FILTER, 0x47));
    assert_eq!(&p[..8], u32s(&[4, 1]));
    assert_eq!(p[8 + 12], 1, "mask length");
    assert_eq!(p[8 + 21 + 12], 1, "pattern length");
    assert_eq!(p[8 + 42 + 12], 0, "no flow control");
    d.stop_filter(ch, 7).unwrap();
    assert_eq!(sent(&d, 2), (cmd::DEL_FILTER, u32s(&[4, 7])));

    let tp = Message::new(ch, [0x81, 0x11, 0xf1, 0x3e]);
    assert_eq!(d.start_periodic(ch, &tp, 2000).unwrap(), 3);
    let (c, p) = sent(&d, 3);
    assert_eq!((c, p.len(), p[4]), (cmd::ADD_PERIODIC, 25, 4));
    assert_eq!(&p[5..9], [0x81, 0x11, 0xf1, 0x3e]);
    assert_eq!(&p[17..21], 2000u32.to_le_bytes());
    d.stop_periodic(ch, 3).unwrap();
    assert_eq!(sent(&d, 4).1, [3, 0, 4, 0, 0, 0]);
    assert!(
        d.start_periodic(ch, &Message::new(ch, vec![0; 13]), 100)
            .is_err()
    );
}

#[test]
fn fast_init_write_read_and_loopback() {
    let resp = [0x83, 0xf1, 0x11, 0xc1, 0xef, 0x8f];
    let mut rd = vec![3, 0, 0, 0];
    rd.extend(encode_msg(4, 500, rx_status::START_OF_MESSAGE, 0, &[]));
    rd.extend(encode_msg(4, 510, 0, 0, &[0x82, 0xf1, 0x11, 0x58, 0x00]));
    rd.extend(encode_msg(4, 520, 0, status::INVALID_KWP_MSG, &[0xff])); // dropped
    let mut d = device(
        4,
        vec![
            ok(cmd::CONNECT),
            ok(cmd::SET_PARAM),
            reply(cmd::FAST_INIT, 0, &encode_msg(4, 100, 0, 0, &resp)),
            reply(cmd::WRITE_MSG, 0, &[0; 8]),
            reply(cmd::READ_MSGS, 0, &rd),
            reply(cmd::READ_MSGS, status::READ_EMPTY, &[]),
            reply(cmd::FAST_INIT, status::FAST_INIT_NO_RESPONSE, &[]),
        ],
    );
    let ch = d.connect(protocol::ISO14230, 0, 10_400).unwrap();
    d.set_config(ch, &[(config::LOOPBACK, 1)]).unwrap();

    let m = d.fast_init(ch, &[0x81, 0x11, 0xf1, 0x81]).unwrap();
    assert_eq!((m.data.as_slice(), m.timestamp_ms), (&resp[..], 100));
    let (c, p) = sent(&d, 2);
    assert_eq!(c, cmd::FAST_INIT);
    assert_eq!(&p[..4], [4, 0, 0, 0]);
    assert_eq!(&p[8..10], [4, 0], "length");
    assert_eq!(&p[10..14], [0; 4], "no TxFlags");
    assert_eq!(&p[14..16], [1, 0], "response wanted");
    assert_eq!(&p[16..], [0x81, 0x11, 0xf1, 0x81]);

    let req = Message::new(ch, [0x82, 0x11, 0xf1, 0x18, 0x00]);
    d.write(ch, &req, Duration::from_millis(1000)).unwrap();
    let (c, p) = sent(&d, 3);
    assert_eq!((c, p.len()), (cmd::WRITE_MSG, 20 + 5));
    assert_eq!(&p[..4], 1000u32.to_le_bytes());
    assert_eq!(&p[4..8], [4, 0, 0, 0]);
    assert_eq!(&p[12..14], [5, 0]);

    // the loopback copy first, then what the adapter delivers
    let got = d.read(ch, 3, Duration::from_millis(50)).unwrap();
    assert_eq!(got.len(), 3, "{got:?}");
    assert_eq!(got[0].rx_status, rx_status::TX_MSG_TYPE);
    assert_eq!(got[0].data, req.data);
    assert_eq!(got[1].rx_status, rx_status::START_OF_MESSAGE);
    assert_eq!(got[2].data, [0x82, 0xf1, 0x11, 0x58, 0x00]);
    assert_eq!(got[2].timestamp_ms, 510);

    // nothing more: status 0x0F after the wait, the deadline passes
    assert!(d.read(ch, 1, Duration::ZERO).unwrap().is_empty());
    assert!(
        d.fast_init(ch, &[0x81, 0x11, 0xf1, 0x81])
            .unwrap_err()
            .is_no_response()
    );
}

#[test]
fn reads_route_messages_to_their_channel() {
    let mut rd = vec![2, 0, 0, 0];
    rd.extend(encode_msg(5, 1, 0, 0, &[0, 0, 7, 0xe8, 1]));
    rd.extend(encode_msg(4, 2, 0, 0, &[0x83]));
    let mut d = device(
        4,
        vec![
            ok(cmd::CONNECT),
            ok(cmd::CONNECT),
            reply(cmd::READ_MSGS, 0, &rd),
        ],
    );
    let kl = d.connect(protocol::ISO14230, 0, 10_400).unwrap();
    let can = d.connect(protocol::CAN, 0, 500_000).unwrap();
    let got = d.read(kl, 1, Duration::from_millis(10)).unwrap();
    assert_eq!(got[0].data, [0x83]);
    // the CAN frame waits on its own channel, no request needed
    let got = d.read(can, 1, Duration::ZERO).unwrap();
    assert_eq!(got[0].data, [0, 0, 7, 0xe8, 1]);
}

#[test]
fn five_baud_voltage_and_sw_can() {
    let mut d = device(
        3, // Mid: AUX is pin 12
        vec![
            ok(cmd::CONNECT),
            reply(cmd::FIVE_BAUD_INIT, 0, &[0x08, 0x08, 0xcc]),
            ok(cmd::SET_PROG_VOLTAGE),
            ok(cmd::CONNECT),
            ok(cmd::SET_PARAM),
            ok(cmd::IOCTL),
        ],
    );
    let ch = d.connect(protocol::ISO9141, 0, 10_400).unwrap();
    assert_eq!(d.five_baud_init(ch, 0x33).unwrap(), [0x08, 0x08]);
    assert_eq!(sent(&d, 1).1, [3, 0, 0, 0, 0x33]);
    d.set_programming_voltage(voltage::AUX_PIN, 5000).unwrap();
    assert_eq!(sent(&d, 2).1, u32s(&[12, 5000]));
    let sw = d.connect(protocol::SW_CAN_PS, 0, 33_333).unwrap();
    d.set_config(sw, &[(config::J1962_PINS, 0x0100)]).unwrap();
    d.set_sw_can_high_speed(sw, true).unwrap();
    assert_eq!(sent(&d, 5).1, u32s(&[0x8008, 0x8000]));
}
