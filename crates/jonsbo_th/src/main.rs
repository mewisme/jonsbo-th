//! Jonsbo TH service and CLI.

mod device;
mod engine;
mod log;
mod run;
mod sensor;

use hidapi::HidApi;
use jonsbo_th_core::protocol::validate_descriptor;

const USAGE: &str = "jonsbo_th - Jonsbo TH CPU temperature service

usage: jonsbo_th <verb>
  run [--mock-temp C] [--dry-run]
            run in the foreground (Ctrl+C stops); --dry-run prints frames
  probe     list matching HID devices (read-only, never writes)
";

fn probe() -> i32 {
    let api = match HidApi::new() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: cannot initialise HID: {e}");
            return 1;
        }
    };
    let list = device::candidates(&api);
    if list.is_empty() {
        println!("no HID interfaces with VID 0x5131 found");
    }
    for c in &list {
        println!("interface {}", c.path.to_string_lossy());
        println!("  vid:pid      {:04x}:{:04x}", c.vid, c.pid);
        println!(
            "  usage        page 0x{:04X} usage 0x{:02X}",
            c.usage_page, c.usage
        );
        println!("  product      {:?}", c.product);
        println!("  serial       {:?}", c.serial);
        match c.profile {
            Some(p) => println!("  profile      {} (supported)", p.name),
            None => {
                println!("  profile      none (unsupported; will never be written)");
                continue;
            }
        }
        match api.open_path(&c.path) {
            Err(e) => println!("  descriptor   cannot open: {e}"),
            Ok(dev) => match device::read_descriptor(&dev) {
                Err(e) => println!("  descriptor   {e}"),
                Ok(d) => match validate_descriptor(&d) {
                    Ok(()) => println!("  descriptor   OK ({} bytes): {}", d.len(), hex(&d)),
                    Err(e) => println!("  descriptor   REJECTED: {e} ({})", hex(&d)),
                },
            },
        }
    }
    probe_sensor();
    0
}

#[cfg(windows)]
fn probe_sensor() {
    use sensor::TemperatureProvider;
    match sensor::PawnIoIntelPackage::open() {
        Err(e) => println!("sensor: {e}"),
        Ok(mut s) => {
            println!("sensor: {} TjMax {} C", s.name(), s.tjmax());
            for _ in 0..3 {
                match s.read_celsius() {
                    Ok(t) => println!("  package temperature {t} C"),
                    Err(e) => println!("  read failed: {e}"),
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
    }
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn main() {
    let code = match std::env::args().nth(1).as_deref() {
        Some("probe") => probe(),
        Some("run") => run::run(&std::env::args().skip(2).collect::<Vec<_>>()),
        _ => {
            print!("{USAGE}");
            0
        }
    };
    std::process::exit(code);
}
