//! Talk to an attached adapter without sending anything to a vehicle.
//!
//!     cargo run --example info [PORT|auto] [--connect]
//!
//! Prints the model, firmware, serial number and voltages. `--connect` also
//! opens an ISO 14230 (K-line) channel, sets and reads back P1max, adds a
//! pass-all filter, reads for 200 ms, clears the receive buffer and
//! disconnects: no init, nothing is transmitted.

use std::time::Duration;

use chipsoft_j2534::{Device, config, find_ports, protocol};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let port = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map_or("auto", String::as_str);
    println!("ports found: {:?}", find_ports());
    let mut dev = Device::open_path(port)?;
    println!("device:   {} ({:?})", dev.info(), dev.model());
    let sn = dev.serial_number()?;
    let hex: String = sn.iter().map(|b| format!("{b:02X}")).collect();
    println!("serial:   {hex}");
    println!("battery:  {} mV", dev.battery_mv()?);
    println!("prog. V:  {} mV", dev.programming_voltage_mv()?);
    if args.iter().any(|a| a == "--connect") {
        let ch = dev.connect(protocol::ISO14230, 0, 10_400)?;
        dev.set_config(ch, &[(config::P1_MAX, 40)])?;
        println!("connected ISO 14230 at 10400 baud");
        println!("P1max:    {} (set 40)", dev.get_config(ch, config::P1_MAX)?);
        println!("filter:   pass-all, id {}", dev.pass_all(ch)?);
        println!(
            "read:     {:?}",
            dev.read(ch, 1, Duration::from_millis(200))?
        );
        dev.clear_rx(ch)?;
        dev.disconnect(ch)?;
        println!("disconnected");
    }
    dev.close()?;
    Ok(())
}
