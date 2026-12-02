//! The adapter: requests, channels and the J2534 operations.

use std::collections::VecDeque;
use std::io;
use std::time::{Duration, Instant};

use crate::error::{Error, Result, j2534, status};
use crate::types::{Model, baud_range, config, default_pins, protocol};
use crate::wire::{
    MAX_DATA, Message, checksum, cmd, decode_msg, decode_read, encode_msg, filter_block, frame,
    reply_len_ok, u16_at, u32_at, u32s,
};

/// Byte transport to the adapter: its serial port, or a fake in tests.
pub trait Port {
    fn write_all(&mut self, data: &[u8]) -> io::Result<()>;
    /// Read what is available into `buf`, waiting at most `timeout`;
    /// `Ok(0)` when nothing arrived.
    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize>;
    /// Drop unread input.
    fn discard_input(&mut self) -> io::Result<()>;
}

/// Time the vendor driver allows every command on top of its own timeout.
const BASE_TIMEOUT: Duration = Duration::from_millis(3000);

/// Firmware versions this protocol description applies to (the vendor
/// driver refuses others).
const FIRMWARE: &str = "1.5";

/// Statuses that mean "no messages" in a read.
const READ_EMPTY: [u16; 9] = [0x0F, 0x1F, 0x25, 0x37, 0x40, 0x5F, 0x85, 0x9C, 0xCF];

/// A connected protocol. Its ID is the J2534 protocol ID, which is also
/// what the adapter uses as channel number.
pub type ChannelId = u32;

#[derive(Debug)]
struct Channel {
    protocol: u32,
    loopback: bool,
    mixed_format: u32,
    pins: Vec<u8>,
    rx: VecDeque<Message>,
}

/// A CHIPSOFT J2534 adapter.
///
/// Opening sends the vendor driver's open sequence (OPEN_DEVICE, then
/// GET_INFO with its firmware check); dropping it sends CLOSE_DEVICE.
/// Operations check what the vendor driver checks before anything is sent
/// (protocols per model, baud ranges, J1962 pins), so errors match it.
pub struct Device<P: Port> {
    port: P,
    model: Model,
    info: String,
    clock0: u32,
    opened: Instant,
    channels: Vec<Channel>,
    aux_pin: u32,
    read_slice: Duration,
    closed: bool,
}

impl<P: Port> Device<P> {
    /// Open the adapter on `port`. Fails on firmware other than 1.5.x,
    /// as the vendor driver does.
    pub fn new(port: P) -> Result<Self> {
        Self::open(port, true)
    }

    /// Open without the firmware check, for firmware this library has not
    /// been checked against.
    pub fn new_any_firmware(port: P) -> Result<Self> {
        Self::open(port, false)
    }

    fn open(mut port: P, check_firmware: bool) -> Result<Self> {
        port.discard_input().map_err(io_err)?;
        let mut d = Self {
            port,
            model: Model::Unknown(0),
            info: String::new(),
            clock0: 0,
            opened: Instant::now(),
            channels: Vec::new(),
            aux_pin: 0,
            read_slice: Duration::from_millis(100),
            closed: false,
        };
        let r = d.request(cmd::OPEN_DEVICE, &[], BASE_TIMEOUT)?;
        d.opened = Instant::now();
        d.clock0 = u32_at(&r, 0);
        d.model = Model::from_raw(u32_at(&r, 4) as i32);
        d.aux_pin = d.model.default_aux_pin();
        let info = d.request(cmd::GET_INFO, &[], BASE_TIMEOUT)?;
        let end = info.iter().position(|&b| b == 0).unwrap_or(info.len());
        d.info = String::from_utf8_lossy(&info[..end]).into_owned();
        if check_firmware && !d.info.contains(FIRMWARE) {
            let e = Error::from_status(status::INCOMPATIBLE_FIRMWARE, &d.info);
            let _ = d.request(cmd::CLOSE_DEVICE, &[], BASE_TIMEOUT);
            d.closed = true;
            return Err(e);
        }
        Ok(d)
    }

    /// Close the adapter (also done on drop).
    pub fn close(mut self) -> Result<()> {
        self.closed = true;
        self.request(cmd::CLOSE_DEVICE, &[], BASE_TIMEOUT).map(drop)
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// Product and firmware, e.g. `CHIPSOFT J2534 Pro v. 1.5.1`.
    pub fn info(&self) -> &str {
        &self.info
    }

    /// The firmware version from [`Self::info`], e.g. `1.5.1`.
    pub fn firmware_version(&self) -> Option<&str> {
        self.info.rsplit_once("v. ").map(|(_, v)| v.trim())
    }

    /// The adapter's 12-byte serial number (the vendor tools show the
    /// first 8 bytes as hex).
    pub fn serial_number(&mut self) -> Result<Vec<u8>> {
        self.request(cmd::GET_SN, &[], BASE_TIMEOUT)
    }

    /// Adapter time, ms (the clock of message timestamps).
    pub fn clock_ms(&self) -> u32 {
        self.clock0
            .wrapping_add(self.opened.elapsed().as_millis() as u32)
    }

    /// The port, e.g. to inspect a fake in tests.
    pub fn port(&self) -> &P {
        &self.port
    }

    /// Longest wait handed to the adapter in one read request (default
    /// 100 ms); longer reads poll.
    pub fn set_read_slice(&mut self, d: Duration) {
        self.read_slice = d.max(Duration::from_millis(1));
    }

    /// Send one command and return the reply payload. The building block of
    /// everything else; checks the reply like the vendor driver does.
    pub fn request(&mut self, command: u16, payload: &[u8], timeout: Duration) -> Result<Vec<u8>> {
        let what = format!("command {command:#04x}");
        self.port
            .write_all(&frame(command, payload))
            .map_err(io_err)?;
        let deadline = Instant::now() + timeout;
        let mut h = [0u8; 8];
        self.read_exact(&mut h, deadline, &what)?;
        let mut p = vec![0u8; u16_at(&h, 2) as usize];
        self.read_exact(&mut p, deadline, &what)?;
        let (code, st, sum) = (u16_at(&h, 0), u16_at(&h, 4), u16_at(&h, 6));
        if code != command {
            let _ = self.port.discard_input();
            return Err(Error::new(
                j2534::ERR_FAILED,
                format!("{what}: reply to command {code:#04x}"),
            ));
        }
        if st != 0 {
            return Err(Error::from_status(st, &what));
        }
        if checksum(&p) != sum {
            return Err(Error::new(
                j2534::ERR_FAILED,
                format!("{what}: bad checksum"),
            ));
        }
        if !reply_len_ok(command, &p) {
            return Err(Error::from_status(status::BAD_LENGTH, &what));
        }
        Ok(p)
    }

    fn read_exact(&mut self, buf: &mut [u8], deadline: Instant, what: &str) -> Result<()> {
        let mut got = 0;
        while got < buf.len() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Error::from_status(status::NO_REPLY, what));
            }
            got += self.port.read(&mut buf[got..], left).map_err(io_err)?;
        }
        Ok(())
    }

    fn simple(&mut self, command: u16, payload: &[u8]) -> Result<()> {
        self.request(command, payload, BASE_TIMEOUT).map(drop)
    }

    fn chan(&self, ch: ChannelId) -> Result<&Channel> {
        self.channels
            .iter()
            .find(|c| c.protocol == ch)
            .ok_or_else(|| Error::from_status(status::INVALID_CHANNEL, "channel"))
    }

    fn chan_mut(&mut self, ch: ChannelId) -> Result<&mut Channel> {
        self.channels
            .iter_mut()
            .find(|c| c.protocol == ch)
            .ok_or_else(|| Error::from_status(status::INVALID_CHANNEL, "channel"))
    }

    /// The channel must have J1962 pins (`_PS` protocols get them from
    /// J1962_PINS) before it carries traffic.
    fn ready(&self, ch: ChannelId) -> Result<()> {
        if self.chan(ch)?.pins.is_empty() {
            return Err(Error::from_status(status::NEED_J1962_PINS, "channel"));
        }
        Ok(())
    }

    // ---- channels ----

    /// Connect a protocol (J2534 `PassThruConnect`). The returned channel
    /// ID is the protocol ID; each protocol can be open once.
    pub fn connect(&mut self, protocol: u32, flags: u32, baud: u32) -> Result<ChannelId> {
        let ctx = "connect";
        if self.channels.iter().any(|c| c.protocol == protocol) {
            return Err(Error::from_status(status::PROTOCOL_ALREADY_OPEN, ctx));
        }
        if !self.model.supports(protocol) {
            return Err(Error::from_status(status::PROTOCOL_NOT_SUPPORTED, ctx));
        }
        if let Some((lo, hi)) = baud_range(protocol)
            && !(lo..=hi).contains(&baud)
        {
            return Err(Error::from_status(status::INVALID_BAUD_FOR_PROTOCOL, ctx));
        }
        self.simple(cmd::CONNECT, &u32s(&[protocol, flags, baud]))?;
        self.channels.push(Channel {
            protocol,
            loopback: false,
            mixed_format: 0,
            pins: default_pins(protocol, flags),
            rx: VecDeque::new(),
        });
        Ok(protocol)
    }

    /// Disconnect (J2534 `PassThruDisconnect`); its buffered messages go.
    pub fn disconnect(&mut self, ch: ChannelId) -> Result<()> {
        self.chan(ch)?;
        self.simple(cmd::DISCONNECT, &u32s(&[ch]))?;
        self.channels.retain(|c| c.protocol != ch);
        Ok(())
    }

    /// SET_CONFIG: each (parameter, value) goes to the adapter unchanged,
    /// stopping at the first error. LOOPBACK, CAN_MIXED_FORMAT and
    /// J1962_PINS are also tracked here, as the vendor driver does.
    pub fn set_config(&mut self, ch: ChannelId, params: &[(u32, u32)]) -> Result<()> {
        for &(param, value) in params {
            self.chan(ch)?;
            let pins = match param {
                config::CAN_MIXED_FORMAT => {
                    self.check_mixed(ch, value)?;
                    None
                }
                config::J1962_PINS => Some(self.check_pins(ch, value)?),
                _ => None,
            };
            self.simple(cmd::SET_PARAM, &u32s(&[ch, param, value]))?;
            let c = self.chan_mut(ch)?;
            match param {
                config::LOOPBACK => c.loopback = value != 0,
                config::CAN_MIXED_FORMAT => c.mixed_format = value,
                _ => {}
            }
            if let Some(p) = pins {
                c.pins = p;
            }
        }
        Ok(())
    }

    fn check_mixed(&self, ch: ChannelId, value: u32) -> Result<()> {
        let ctx = "CAN_MIXED_FORMAT";
        if value > 2 {
            return Err(Error::from_status(status::INVALID_CAN_MIXED_VALUE, ctx));
        }
        if value == 1
            && let Some(can) = mixed_partner(ch)
            && self.chan(can).is_ok()
        {
            return Err(Error::from_status(status::MIXED_PROTOCOL_ALREADY_OPEN, ctx));
        }
        Ok(())
    }

    fn check_pins(&self, ch: ChannelId, value: u32) -> Result<Vec<u8>> {
        let ctx = "J1962_PINS";
        let (a, b) = (((value >> 8) & 0xff) as u8, (value & 0xff) as u8);
        if a == b {
            return Err(Error::from_status(status::INVALID_PIN_CONFIG, ctx));
        }
        let pins: Vec<u8> = [a, b].into_iter().filter(|&p| p != 0).collect();
        let taken = self
            .channels
            .iter()
            .filter(|c| c.protocol != ch)
            .any(|c| c.pins.iter().any(|p| pins.contains(p)));
        if taken {
            return Err(Error::from_status(status::PINS_IN_USE, ctx));
        }
        Ok(pins)
    }

    /// GET_CONFIG for one parameter.
    pub fn get_config(&mut self, ch: ChannelId, param: u32) -> Result<u32> {
        self.chan(ch)?;
        let r = self.request(cmd::GET_PARAM, &u32s(&[ch, param, 0]), BASE_TIMEOUT)?;
        Ok(u32_at(&r, 0))
    }

    // ---- messages ----

    /// Send one message and wait up to `timeout` for it to go out. With
    /// LOOPBACK on, a copy (RxStatus TX_MSG_TYPE) is queued for reading.
    pub fn write(&mut self, ch: ChannelId, msg: &Message, timeout: Duration) -> Result<()> {
        self.ready(ch)?;
        if msg.protocol != 0 && msg.protocol != ch {
            return Err(Error::new(
                j2534::ERR_MSG_PROTOCOL_ID,
                "message protocol differs from channel",
            ));
        }
        if msg.data.is_empty() || msg.data.len() > MAX_DATA {
            return Err(Error::new(j2534::ERR_INVALID_MSG, "message length"));
        }
        let ms = timeout.as_millis().min(u32::MAX as u128) as u32;
        let mut p = u32s(&[ms]);
        p.extend(encode_msg(ch, self.clock_ms(), msg.tx_flags, 0, &msg.data));
        self.request(cmd::WRITE_MSG, &p, BASE_TIMEOUT + timeout)?;
        let now = self.clock_ms();
        let c = self.chan_mut(ch)?;
        if c.loopback {
            c.rx.push_back(Message {
                protocol: ch,
                rx_status: (msg.tx_flags & 0x100) | crate::rx_status::TX_MSG_TYPE,
                tx_flags: 0,
                timestamp_ms: now,
                data: msg.data.clone(),
            });
        }
        Ok(())
    }

    /// Up to `max` received messages, waiting until there are `max` or
    /// `timeout` passes (J2534 `PassThruReadMsgs`); fewer, possibly none,
    /// after the timeout. Messages for other open channels are kept for
    /// them.
    pub fn read(&mut self, ch: ChannelId, max: usize, timeout: Duration) -> Result<Vec<Message>> {
        self.chan(ch)?;
        let deadline = Instant::now() + timeout;
        let mut out = Vec::new();
        loop {
            let c = self.chan_mut(ch)?;
            while out.len() < max {
                match c.rx.pop_front() {
                    Some(m) => out.push(m),
                    None => break,
                }
            }
            if out.len() >= max {
                return Ok(out);
            }
            let wait = deadline
                .saturating_duration_since(Instant::now())
                .min(self.read_slice);
            let ms = wait.as_millis() as u32;
            match self.request(cmd::READ_MSGS, &u32s(&[ch, ms]), BASE_TIMEOUT + wait) {
                Ok(r) => self.route(ch, &r)?,
                Err(e) if e.status.is_some_and(|s| READ_EMPTY.contains(&s)) => {}
                Err(e) => return Err(e),
            }
            if Instant::now() >= deadline && self.chan(ch)?.rx.is_empty() {
                return Ok(out);
            }
        }
    }

    /// Queue the messages of a read reply on their channels.
    fn route(&mut self, reader: ChannelId, reply: &[u8]) -> Result<()> {
        let mixed = self.chan(reader)?.mixed_format;
        for (m, err) in decode_read(reply)? {
            if err == status::INVALID_KWP_MSG {
                continue;
            }
            if err != 0 {
                return Err(Error::from_status(err, "received message"));
            }
            let target = if matches!(mixed, 1 | 2) && mixed_partner(reader) == Some(m.protocol) {
                reader
            } else {
                m.protocol
            };
            if let Ok(c) = self.chan_mut(target) {
                c.rx.push_back(m);
            }
        }
        Ok(())
    }

    /// Drop received messages, here and in the adapter.
    pub fn clear_rx(&mut self, ch: ChannelId) -> Result<()> {
        self.ready(ch)?;
        self.chan_mut(ch)?.rx.clear();
        self.simple(cmd::CLEAR_RX, &u32s(&[ch]))
    }

    pub fn clear_tx(&mut self, ch: ChannelId) -> Result<()> {
        self.ready(ch)?;
        self.simple(cmd::CLEAR_TX, &u32s(&[ch]))
    }

    // ---- K-line initialisation ----

    /// FAST_INIT: wake-up pattern, then `request` (StartCommunication,
    /// without checksum); returns the ECU's response. No answer is an error
    /// with [`Error::is_no_response`].
    pub fn fast_init(&mut self, ch: ChannelId, request: &[u8]) -> Result<Message> {
        use protocol::*;
        if ![
            ISO9141,
            ISO14230,
            ISO9141_PS,
            ISO14230_PS,
            RS485_ISO9141,
            RS485_ISO14230,
        ]
        .contains(&ch)
        {
            return Err(Error::from_status(status::UNKNOWN_PROTOCOL, "fast init"));
        }
        self.ready(ch)?;
        let p = encode_msg(ch, self.clock_ms(), 0, 1, request);
        let r = self.request(cmd::FAST_INIT, &p, BASE_TIMEOUT)?;
        if r.is_empty() {
            return Err(Error::from_status(
                status::FAST_INIT_NO_RESPONSE,
                "fast init",
            ));
        }
        Ok(decode_msg(&r)?.0)
    }

    /// FIVE_BAUD_INIT to `address`; returns the two key bytes. No answer is
    /// an error with [`Error::is_no_response`].
    pub fn five_baud_init(&mut self, ch: ChannelId, address: u8) -> Result<[u8; 2]> {
        use protocol::*;
        if ![ISO9141, ISO14230, ISO9141_PS, ISO14230_PS].contains(&ch) {
            return Err(Error::from_status(
                status::UNKNOWN_PROTOCOL,
                "five-baud init",
            ));
        }
        self.ready(ch)?;
        let mut p = u32s(&[ch]);
        p.push(address);
        let r = self.request(cmd::FIVE_BAUD_INIT, &p, BASE_TIMEOUT)?;
        Ok([r[0], r[1]])
    }

    // ---- filters and periodic messages ----

    /// Start a filter (J2534 `PassThruStartMsgFilter`): `kind` is a
    /// [`crate::filter`] type, mask and pattern at most 12 bytes; flow
    /// control (ISO 15765) needs `flow_control`. Returns the filter ID.
    pub fn start_filter(
        &mut self,
        ch: ChannelId,
        kind: u32,
        mask: &Message,
        pattern: &Message,
        flow_control: Option<&Message>,
    ) -> Result<u32> {
        self.ready(ch)?;
        if kind == crate::filter::FLOW_CONTROL && flow_control.is_none() {
            return Err(Error::new(
                j2534::ERR_NULL_PARAMETER,
                "flow-control filter needs a flow-control message",
            ));
        }
        let fc: &[u8] = flow_control.map_or(&[], |m| &m.data);
        if [&mask.data[..], &pattern.data, fc]
            .iter()
            .any(|d| d.len() > 12)
        {
            return Err(Error::new(
                j2534::ERR_INVALID_MSG,
                "filter messages are at most 12 bytes",
            ));
        }
        let mut p = u32s(&[ch, kind]);
        for d in [&mask.data[..], &pattern.data, fc] {
            p.extend(filter_block(d, ch, mask.tx_flags));
        }
        let r = self.request(cmd::ADD_FILTER, &p, BASE_TIMEOUT)?;
        Ok(u32_at(&r, 0))
    }

    /// Pass every message: J2534 devices drop received traffic until a
    /// filter lets it through.
    pub fn pass_all(&mut self, ch: ChannelId) -> Result<u32> {
        let zero = Message::new(ch, vec![0]);
        self.start_filter(ch, crate::filter::PASS, &zero, &zero, None)
    }

    pub fn stop_filter(&mut self, ch: ChannelId, filter_id: u32) -> Result<()> {
        self.ready(ch)?;
        self.simple(cmd::DEL_FILTER, &u32s(&[ch, filter_id]))
    }

    pub fn clear_filters(&mut self, ch: ChannelId) -> Result<()> {
        self.ready(ch)?;
        self.simple(cmd::CLEAR_FILTERS, &u32s(&[ch]))
    }

    /// Send `msg` (1..=12 bytes) every `interval_ms` (5..=65535); the
    /// adapter keeps at most 5. Returns its ID.
    pub fn start_periodic(
        &mut self,
        ch: ChannelId,
        msg: &Message,
        interval_ms: u32,
    ) -> Result<u32> {
        self.ready(ch)?;
        if msg.data.is_empty() || msg.data.len() > 12 {
            return Err(Error::from_status(
                status::INVALID_PERIODIC_LEN,
                "periodic message",
            ));
        }
        let mut p = u32s(&[ch]);
        p.push(msg.data.len() as u8);
        let mut data = [0u8; 12];
        data[..msg.data.len()].copy_from_slice(&msg.data);
        p.extend_from_slice(&data);
        p.extend(u32s(&[interval_ms, msg.tx_flags]));
        let r = self.request(cmd::ADD_PERIODIC, &p, BASE_TIMEOUT)?;
        Ok(u16_at(&r, 0) as u32)
    }

    /// Stop one periodic message. **Untested on hardware**: the vendor
    /// driver sends the ID and 4 undefined bytes; this sends the channel
    /// there.
    pub fn stop_periodic(&mut self, ch: ChannelId, id: u32) -> Result<()> {
        self.chan(ch)?;
        let mut p = (id as u16).to_le_bytes().to_vec();
        p.extend(u32s(&[ch]));
        self.simple(cmd::DEL_PERIODIC, &p)
    }

    pub fn clear_periodic(&mut self, ch: ChannelId) -> Result<()> {
        self.ready(ch)?;
        self.simple(cmd::CLEAR_PERIODIC, &u32s(&[ch]))
    }

    // ---- voltages and other IOCTLs ----

    /// Battery voltage at OBD pin 16, mV (0 on USB power alone).
    pub fn battery_mv(&mut self) -> Result<u32> {
        let r = self.request(cmd::GET_VOLTAGE, &[], BASE_TIMEOUT)?;
        Ok(u32_at(&r, 0))
    }

    /// The programming voltage output, mV.
    pub fn programming_voltage_mv(&mut self) -> Result<u32> {
        let r = self.request(cmd::GET_PROG_VOLTAGE, &[], BASE_TIMEOUT)?;
        Ok(u32_at(&r, 0))
    }

    /// Put `millivolts` (or [`crate::voltage`] SHORT_TO_GROUND /
    /// VOLTAGE_OFF) on OBD pin `pin`. Pin 0 ("AUX") becomes the model's
    /// AUX pin, see [`Self::set_aux_pin`]. The adapter decides which pins
    /// and voltages its model allows. **Can damage ECUs: know your pins.**
    pub fn set_programming_voltage(&mut self, pin: u32, millivolts: u32) -> Result<()> {
        let pin = if pin == crate::voltage::AUX_PIN {
            self.aux_pin
        } else {
            pin
        };
        self.simple(cmd::SET_PROG_VOLTAGE, &u32s(&[pin, millivolts]))
    }

    /// The pin used for J2534 pin 0 ("AUX") in programming voltage. Default
    /// as the vendor driver ships: 12 on Mid and Pro, 0 on Lite.
    pub fn set_aux_pin(&mut self, pin: u32) {
        self.aux_pin = pin;
    }

    /// Single-wire CAN: high-speed (`true`, IOCTL SW_CAN_HS) or normal
    /// mode (SW_CAN_NS).
    pub fn set_sw_can_high_speed(&mut self, ch: ChannelId, high_speed: bool) -> Result<()> {
        self.ready(ch)?;
        let ioctl = if high_speed { 0x8000 } else { 0x8001 };
        self.simple(cmd::IOCTL, &u32s(&[ch, ioctl]))
    }
}

/// With CAN_MIXED_FORMAT, the raw CAN protocol whose frames an ISO 15765
/// channel also receives.
fn mixed_partner(ch: ChannelId) -> Option<ChannelId> {
    use protocol::*;
    match ch {
        ISO15765 => Some(CAN),
        ISO15765_PS => Some(CAN_PS),
        SW_ISO15765_PS => Some(SW_CAN_PS),
        _ => None,
    }
}

fn io_err(e: io::Error) -> Error {
    Error::new(
        j2534::ERR_DEVICE_NOT_CONNECTED,
        format!("adapter port: {e}"),
    )
}

impl<P: Port> Drop for Device<P> {
    fn drop(&mut self) {
        if !self.closed {
            let _ = self.request(cmd::CLOSE_DEVICE, &[], BASE_TIMEOUT);
        }
    }
}
