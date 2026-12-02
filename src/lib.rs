//! Drive CHIPSOFT J2534 Lite, Mid and Pro vehicle diagnostic adapters
//! without the vendor's Windows DLL, on macOS, Linux and Windows.
//!
//! The adapters are USB CDC-ACM devices (VID 0x0483, PID 0x5740): every
//! OS already has the serial driver. This crate speaks the adapter's own
//! command protocol over that port and offers the J2534 PassThru
//! operations on top: connect, configuration, filters, periodic messages,
//! read and write, fast and five-baud init, voltages. The protocol is
//! described in `PROTOCOL.md`; it was worked out from the vendor's J2534
//! driver (v1.52, the same for all three models) and checked on a Pro with
//! firmware 1.5.1.
//!
//! ```no_run
//! use std::time::Duration;
//! use chipsoft_j2534::{Device, Message, config, protocol};
//!
//! # fn main() -> Result<(), chipsoft_j2534::Error> {
//! let mut dev = Device::open_path("auto")?;
//! let battery = dev.battery_mv()?;
//! println!("{} ({:?}), battery {battery} mV", dev.info(), dev.model());
//!
//! // KWP2000 on the K-line
//! let ch = dev.connect(protocol::ISO14230, 0, 10_400)?;
//! dev.set_config(ch, &[(config::P1_MAX, 40)])?;
//! dev.pass_all(ch)?;
//! let resp = dev.fast_init(ch, &[0x81, 0x11, 0xf1, 0x81])?; // StartCommunication
//! dev.write(ch, &Message::new(ch, [0x82, 0x11, 0xf1, 0x21, 0x01]), Duration::from_secs(1))?;
//! for m in dev.read(ch, 1, Duration::from_millis(500))? {
//!     println!("{:02x?}", m.data);
//! }
//! # Ok(()) }
//! ```
//!
//! Status: device info, voltages, connect, configuration, filters, read and
//! clear are confirmed on hardware; fast init, five-baud init, write,
//! received messages, periodic messages and CAN follow the vendor driver
//! but have not been tested on a vehicle yet.

#![forbid(unsafe_code)]

mod device;
mod error;
#[cfg(feature = "serial")]
mod serial;
mod types;
pub mod wire;

pub use device::{ChannelId, Device, Port};
pub use error::{Error, Result, j2534, j2534_code, status};
#[cfg(feature = "serial")]
pub use serial::{SerialLink, USB_PID, USB_VID, find_ports};
pub use types::{
    Model, baud_range, config, connect_flags, filter, protocol, rx_status, tx_flags, voltage,
};
pub use wire::Message;

#[cfg(test)]
mod tests;
