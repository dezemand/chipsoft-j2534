# chipsoft-j2534

[![CI](https://github.com/dezemand/chipsoft-j2534/actions/workflows/ci.yml/badge.svg)](https://github.com/dezemand/chipsoft-j2534/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/chipsoft-j2534.svg)](https://crates.io/crates/chipsoft-j2534)
[![docs.rs](https://docs.rs/chipsoft-j2534/badge.svg)](https://docs.rs/chipsoft-j2534)

Use a CHIPSOFT J2534 Lite, Mid or Pro vehicle diagnostic adapter from
Rust on **macOS, Linux and Windows**, without the vendor's Windows-only
DLL.

The adapters show up as a USB serial port (VID 0x0483, PID 0x5740) on
every OS. This crate speaks the adapter's own command protocol over that
port and gives you the J2534 PassThru operations: connect, configuration,
filters, periodic messages, read and write, fast and five-baud init,
battery and programming voltage. K-line (ISO 9141, ISO 14230 / KWP2000),
CAN and ISO 15765, single-wire CAN and the pin-switched protocols are all
there, with the same per-model limits the vendor driver applies.

```rust,no_run
use std::time::Duration;
use chipsoft_j2534::{Device, Message, config, protocol};

fn main() -> Result<(), chipsoft_j2534::Error> {
    let mut dev = Device::open_path("auto")?; // or "/dev/cu.usbmodem2601", "COM5"
    let battery = dev.battery_mv()?;
    println!("{} ({:?}), battery {battery} mV", dev.info(), dev.model());

    // KWP2000 on the K-line
    let ch = dev.connect(protocol::ISO14230, 0, 10_400)?;
    dev.set_config(ch, &[(config::P1_MAX, 40)])?;
    dev.pass_all(ch)?;
    let resp = dev.fast_init(ch, &[0x81, 0x11, 0xf1, 0x81])?; // StartCommunication
    println!("ECU: {:02x?}", resp.data);
    dev.write(ch, &Message::new(ch, [0x82, 0x11, 0xf1, 0x21, 0x01]), Duration::from_secs(1))?;
    for m in dev.read(ch, 1, Duration::from_millis(500))? {
        println!("{:02x?}", m.data);
    }
    Ok(())
}
```

Check an attached adapter (sends nothing to a vehicle):

```sh
cargo run --example info -- auto --connect
```

## Status

| | |
|---|---|
| Device info, model, serial number, voltages | tested on a J2534 Pro, firmware 1.5.1 |
| Connect / disconnect (K-line, CAN, pin-switched CAN), configuration, filters, read, clear | tested on hardware without a vehicle |
| Fast init, five-baud init, write, received messages, periodic messages, ISO 15765, programming voltage | implemented from the vendor driver; **not yet tested on a vehicle** |
| Lite and Mid | same protocol (the vendor driver is identical); not tested |

Reports from people with a vehicle at hand are very welcome: open an
issue with what worked and what did not.

## How it works

The protocol was worked out from the vendor's J2534 driver
(`j2534_interface.dll` v1.52) for interoperability, and is written down in
[PROTOCOL.md](PROTOCOL.md): framing, every command, the per-model protocol
table, J1962 pin rules and the status codes. The crate contains no vendor
code.

Firmware 1.5.x is required, as with the vendor driver
(`Device::new_any_firmware` skips the check). The adapter must run its
**J2534 firmware**, not the K-Line or CANHacker firmware the vendor tools
can load.

## Features

- `serial` (default): open adapters through the
  [`serialport`](https://crates.io/crates/serialport) crate
  (`Device::open_path`, `find_ports`). Without it, implement `Port` for
  your own transport.

On Linux, add yourself to the `dialout` group (or equivalent) to open
`/dev/ttyACM*`.

## Safety

This crate can put programming voltage on OBD pins and send arbitrary
messages to vehicle ECUs. Wrong pins, voltages or messages can damage
hardware or leave an ECU unusable. Use it at your own risk.

CHIPSOFT is a trademark of its owner. This project is not affiliated with
or endorsed by CHIPSOFT.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option. Contributions are accepted
under the same terms.
