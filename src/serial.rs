//! The adapter's USB serial port, via the `serialport` crate.

use std::io;
use std::time::Duration;

use serialport::{ClearBuffer, SerialPort, SerialPortType};

use crate::device::{Device, Port};
use crate::error::{Error, Result, j2534};

/// USB IDs of the adapters in J2534 mode (all models).
pub const USB_VID: u16 = 0x0483;
pub const USB_PID: u16 = 0x5740;

/// A serial port as a [`Port`].
pub struct SerialLink(pub Box<dyn SerialPort>);

impl Port for SerialLink {
    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        io::Write::write_all(&mut self.0, data)?;
        io::Write::flush(&mut self.0)
    }

    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
        self.0.set_timeout(timeout.max(Duration::from_millis(1)))?;
        match io::Read::read(&mut self.0, buf) {
            Ok(n) => Ok(n),
            Err(e) if e.kind() == io::ErrorKind::TimedOut => Ok(0),
            Err(e) => Err(e),
        }
    }

    fn discard_input(&mut self) -> io::Result<()> {
        self.0.clear(ClearBuffer::All).map_err(io::Error::from)
    }
}

impl SerialLink {
    /// Open `path` (`/dev/cu.usbmodem…`, `/dev/ttyACM0`, `COM5`) the way the
    /// vendor driver does: 115200 8N1 (ignored by the USB device), no flow
    /// control, DTR and RTS on.
    pub fn open(path: &str) -> Result<Self> {
        let fail = |e: serialport::Error| {
            Error::new(j2534::ERR_DEVICE_NOT_CONNECTED, format!("{path}: {e}"))
        };
        let mut port = serialport::new(path, 115_200)
            .timeout(Duration::from_millis(100))
            .open()
            .map_err(fail)?;
        port.write_data_terminal_ready(true).map_err(fail)?;
        port.write_request_to_send(true).map_err(fail)?;
        Ok(SerialLink(port))
    }
}

impl Device<SerialLink> {
    /// Open the adapter at `path`, or the first one attached with
    /// `"auto"` (see [`find_ports`]).
    pub fn open_path(path: &str) -> Result<Self> {
        let path = if path == "auto" {
            find_ports().into_iter().next().ok_or_else(|| {
                Error::new(
                    j2534::ERR_DEVICE_NOT_CONNECTED,
                    "no CHIPSOFT J2534 adapter found (USB 0483:5740)",
                )
            })?
        } else {
            path.to_string()
        };
        Device::new(SerialLink::open(&path)?)
    }
}

/// Serial ports of attached adapters (USB 0483:5740). On macOS only the
/// `/dev/cu.*` call-out devices are listed.
pub fn find_ports() -> Vec<String> {
    serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| match &p.port_type {
            SerialPortType::UsbPort(u) => u.vid == USB_VID && u.pid == USB_PID,
            _ => false,
        })
        .map(|p| p.port_name)
        .filter(|n| !n.starts_with("/dev/tty."))
        .collect()
}
