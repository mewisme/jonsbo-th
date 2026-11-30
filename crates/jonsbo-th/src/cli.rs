//! Command line: what the single executable does for a given set of arguments, and the
//! diagnostic modes that run without the window.

use crate::{bench, instance, signin, writetest};
use hidapi::HidApi;
use jonsbo_th_core::protocol::validate_descriptor;
use jonsbo_th_engine::device;
use std::ffi::OsString;
use std::path::PathBuf;

pub const MINIMIZED_ARG: &str = "--minimized";

pub const USAGE: &str = "jonsbo-th - Jonsbo TH tray app

usage: jonsbo-th [--minimized]
            start the tray app (--minimized stays in the tray)
       jonsbo-th [--minimized] --dry-run --mock-temp C --data-dir DIR
            hardware-free run: a fixed temperature, files only inside the existing DIR
       jonsbo-th --autostart on|off
            register or remove the sign-in task (elevated, installed copy only)
       jonsbo-th bench [--write]
            measure sensor read (and HID write) latency; --write needs YES
       jonsbo-th probe
            list matching HID devices (read-only, never writes)
       jonsbo-th probe --write-test
            send test values to a validated device after typing YES
       jonsbo-th --help
";

#[derive(Debug, Clone, PartialEq)]
pub struct Mock {
    pub temp: f32,
    pub data_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    App { minimized: bool, mock: Option<Mock> },
    Autostart(bool),
    Probe { write_test: bool },
    Bench { write: bool },
    Help,
}

/// Maps the arguments (without the program name) to a mode. Anything unexpected is an error.
pub fn parse(args: &[OsString]) -> Result<Mode, String> {
    let words: Vec<Option<&str>> = args.iter().map(|a| a.to_str()).collect();
    match words.as_slice() {
        [Some("--help" | "-h")] => return Ok(Mode::Help),
        [Some("--autostart"), Some("on")] => return Ok(Mode::Autostart(true)),
        [Some("--autostart"), Some("off")] => return Ok(Mode::Autostart(false)),
        [Some("--autostart"), ..] => return Err("--autostart takes exactly 'on' or 'off'".into()),
        [Some("probe")] => return Ok(Mode::Probe { write_test: false }),
        [Some("probe"), Some("--write-test")] => return Ok(Mode::Probe { write_test: true }),
        [Some("bench")] => return Ok(Mode::Bench { write: false }),
        [Some("bench"), Some("--write")] => return Ok(Mode::Bench { write: true }),
        [Some("probe" | "bench"), ..] => return Err("unexpected argument".into()),
        _ => {}
    }
    let (mut minimized, mut dry_run, mut temp, mut dir) = (false, false, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.to_str() {
            Some(MINIMIZED_ARG) if !minimized => minimized = true,
            Some("--dry-run") if !dry_run => dry_run = true,
            Some("--mock-temp") if temp.is_none() => {
                let v = it
                    .next()
                    .and_then(|v| v.to_str())
                    .ok_or("--mock-temp needs a value")?;
                let t: f32 = v
                    .parse()
                    .map_err(|_| format!("invalid --mock-temp value '{v}'"))?;
                if !t.is_finite() || !(0.0..=99.0).contains(&t) {
                    return Err("--mock-temp must be between 0 and 99".into());
                }
                temp = Some(t);
            }
            Some("--data-dir") if dir.is_none() => {
                dir = Some(PathBuf::from(it.next().ok_or("--data-dir needs a value")?));
            }
            _ => return Err(format!("unexpected argument {a:?}")),
        }
    }
    let mock = match (dry_run, temp, dir) {
        (false, None, None) => None,
        (true, Some(temp), Some(data_dir)) => Some(Mock { temp, data_dir }),
        _ => return Err("--dry-run, --mock-temp and --data-dir go together".into()),
    };
    Ok(Mode::App { minimized, mock })
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Takes the machine-wide display lock, or reports who is in the way.
pub fn lock_hardware() -> Result<instance::HardwareGuard, i32> {
    instance::HardwareGuard::acquire().map_err(|e| {
        match e {
            instance::GuardError::Busy => eprintln!(
                "error: Jonsbo TH (or the old Jonsbo TH service) is running; quit it first"
            ),
            instance::GuardError::Os(e) => eprintln!("error: {e}"),
        }
        1
    })
}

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
    let _guard = match lock_hardware() {
        Ok(g) => g,
        Err(code) => return code,
    };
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

fn probe_sensor() {
    use jonsbo_th_engine::source::{PawnIoIntelPackage, Source};
    match PawnIoIntelPackage::open() {
        Err(e) => println!("sensor: {e}"),
        Ok(mut s) => {
            println!("sensor: {} TjMax {} C", s.name(), s.tjmax());
            for _ in 0..3 {
                match s.read() {
                    Ok(t) => println!("  package temperature {t} C"),
                    Err(e) => println!("  read failed: {e}"),
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
    }
}

/// Runs a diagnostic mode (console attached by the caller) and returns the exit code:
/// 0 success, 1 runtime or permission failure.
pub fn run_diagnostic(mode: &Mode) -> i32 {
    match mode {
        Mode::Help => {
            print!("{USAGE}");
            0
        }
        Mode::Autostart(on) => match signin::set_enabled_blocking(*on) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("error: {e}");
                1
            }
        },
        Mode::Probe { write_test: true } => write_test(),
        Mode::Probe { write_test: false } => probe(),
        Mode::Bench { write } => bench::bench(*write),
        Mode::App { .. } => unreachable!("the app is not a diagnostic mode"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(s: &[&str]) -> Vec<OsString> {
        s.iter().map(OsString::from).collect()
    }

    #[test]
    fn plain_launches_start_the_app() {
        assert_eq!(
            parse(&a(&[])),
            Ok(Mode::App {
                minimized: false,
                mock: None
            })
        );
        assert_eq!(
            parse(&a(&["--minimized"])),
            Ok(Mode::App {
                minimized: true,
                mock: None
            })
        );
    }

    #[test]
    fn diagnostic_modes_are_exact() {
        assert_eq!(parse(&a(&["--autostart", "on"])), Ok(Mode::Autostart(true)));
        assert_eq!(
            parse(&a(&["--autostart", "off"])),
            Ok(Mode::Autostart(false))
        );
        assert_eq!(
            parse(&a(&["probe", "--write-test"])),
            Ok(Mode::Probe { write_test: true })
        );
        assert_eq!(parse(&a(&["bench"])), Ok(Mode::Bench { write: false }));
        assert_eq!(parse(&a(&["--help"])), Ok(Mode::Help));
        for bad in [
            &["--autostart"][..],
            &["--autostart", "maybe"],
            &["--autostart", "on", "x"],
            &["probe", "x"],
            &["bench", "--write", "x"],
            &["--bogus"],
            &["--minimized", "--minimized"],
            &["run"],
        ] {
            assert!(parse(&a(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_mock_flags_go_together_and_stay_in_range() {
        let m = parse(&a(&[
            "--minimized",
            "--dry-run",
            "--mock-temp",
            "55",
            "--data-dir",
            "C:\\t",
        ]));
        assert_eq!(
            m,
            Ok(Mode::App {
                minimized: true,
                mock: Some(Mock {
                    temp: 55.0,
                    data_dir: PathBuf::from("C:\\t")
                })
            })
        );
        for bad in [
            &["--dry-run"][..],
            &["--mock-temp", "55"],
            &["--data-dir", "x"],
            &["--dry-run", "--mock-temp", "55"],
            &["--dry-run", "--mock-temp", "100", "--data-dir", "x"],
            &["--dry-run", "--mock-temp", "NaN", "--data-dir", "x"],
            &["--dry-run", "--mock-temp", "-1", "--data-dir", "x"],
        ] {
            assert!(parse(&a(bad)).is_err(), "{bad:?}");
        }
    }
}
