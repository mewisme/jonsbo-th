//! Jonsbo TH service and CLI.

mod bench;
mod ctl;
mod device;
mod engine;
mod ipc_server;
mod log;
mod run;
mod sensor;
mod service;
mod writetest;

use hidapi::HidApi;
use jonsbo_th_core::protocol::validate_descriptor;

const USAGE: &str = "jonsbo-th-service - Jonsbo TH CPU temperature service

usage: jonsbo-th-service <verb>
  run [--mock-temp C] [--dry-run]
            run in the foreground (Ctrl+C stops); --dry-run prints frames
  install | uninstall | start | stop | restart   manage the Windows service (elevated)
  status    show service state
  autostart on|off   set automatic start (elevated)
  bench [--write]   measure sensor read (and HID write) latency; --write needs YES
  probe     list matching HID devices (read-only, never writes)
  probe --write-test
            send test values to a validated device after typing YES
";

fn write_test() -> i32 {
    let api = match HidApi::new() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: cannot initialise HID: {e}");
            return 1;
        }
    };
    let found = device::discover(&api);
    let [info] = found.as_slice() else {
        eprintln!(
            "error: expected exactly one supported device, found {}; run 'probe' first",
            found.len()
        );
        return 1;
    };
    println!(
        "Device: {} ({:04x}:{:04x}) {}",
        info.profile.name, info.vid, info.pid, info.path
    );
    println!("This writes 42, 0, 99, 100 (saturates to 99) for 3 s each at 500 ms cadence.");
    println!("Close the official Jonsbo app first. Type YES to continue:");
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() || !writetest::confirmed(&line) {
        eprintln!("aborted: confirmation not given");
        return 1;
    }
    let mut disp = match device::open(&api, info) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let r = writetest::run(
        &mut disp,
        info.profile,
        std::time::Duration::from_secs(3),
        std::time::Duration::from_millis(500),
        &mut std::thread::sleep,
    );
    match r {
        Ok(n) => println!(
            "sent {n} frames. Writes have now stopped; observe the display for 10 s and 60 s and note whether it blanks, freezes or resets."
        ),
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    }
    0
}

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
        Some("probe") if std::env::args().nth(2).as_deref() == Some("--write-test") => write_test(),
        Some("probe") => probe(),
        Some("service") => service::dispatch(),
        Some("install") => ctl::install(),
        Some("uninstall") => ctl::uninstall(),
        Some("start") => ctl::start(),
        Some("stop") => ctl::stop(),
        Some("restart") => ctl::restart(),
        Some("status") => ctl::status(),
        Some("autostart") => ctl::autostart(std::env::args().nth(2).as_deref()),
        Some("bench") => bench::bench(&std::env::args().skip(2).collect::<Vec<_>>()),
        Some("run") => run::run(&std::env::args().skip(2).collect::<Vec<_>>()),
        _ => {
            print!("{USAGE}");
            0
        }
    };
    std::process::exit(code);
}
