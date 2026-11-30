//! `bench`: measures sensor read latency (and, with `--write` and a typed YES, HID write latency).

use hidapi::HidApi;
use jonsbo_th_core::protocol::{self, REPORT_LEN};
use jonsbo_th_engine::device::{self, Display};
use jonsbo_th_engine::source::{PawnIoIntelPackage, Source};
use std::time::{Duration, Instant};

const ITERATIONS: usize = 1000;

/// (p50, p99, max) of `samples`; sorts in place. Empty input yields zeros.
pub fn percentiles(samples: &mut [Duration]) -> (Duration, Duration, Duration) {
    if samples.is_empty() {
        return Default::default();
    }
    samples.sort_unstable();
    let at = |q: f64| samples[(((samples.len() - 1) as f64) * q).round() as usize];
    (at(0.50), at(0.99), samples[samples.len() - 1])
}

fn report(label: &str, samples: &mut [Duration]) {
    let (p50, p99, max) = percentiles(samples);
    println!(
        "{label}: n={} p50={p50:?} p99={p99:?} max={max:?}",
        samples.len()
    );
}

pub fn bench(write: bool) -> i32 {
    {
        match PawnIoIntelPackage::open() {
            Err(e) => println!("sensor: {e} (skipping sensor benchmark; run elevated)"),
            Ok(mut s) => {
                let mut t = Vec::with_capacity(ITERATIONS);
                for _ in 0..ITERATIONS {
                    let a = Instant::now();
                    if s.read().is_err() {
                        println!("sensor read failed; aborting sensor benchmark");
                        break;
                    }
                    t.push(a.elapsed());
                }
                report("sensor read", &mut t);
            }
        }
    }
    if !write {
        println!("HID write benchmark skipped (pass --write to send {ITERATIONS} frames of 45 C).");
        return 0;
    }
    let Ok(api) = HidApi::new() else {
        eprintln!("error: cannot initialise HID");
        return 1;
    };
    let found = device::discover(&api);
    let [info] = found.as_slice() else {
        eprintln!(
            "error: expected exactly one supported device, found {}",
            found.len()
        );
        return 1;
    };
    println!(
        "This writes {ITERATIONS} frames of 45 C at 20 ms spacing to {}. Type YES to continue:",
        info.profile.name
    );
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() || !crate::writetest::confirmed(&line) {
        eprintln!("aborted: confirmation not given");
        return 1;
    }
    let _guard = match crate::cli::lock_hardware() {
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
    let mut buf = [0u8; REPORT_LEN];
    protocol::encode(&mut buf, 45, info.profile);
    let mut t = Vec::with_capacity(ITERATIONS);
    for _ in 0..ITERATIONS {
        let a = Instant::now();
        if let Err(e) = disp.write(&buf) {
            eprintln!("write failed: {e}");
            return 1;
        }
        t.push(a.elapsed());
        std::thread::sleep(Duration::from_millis(20));
    }
    report("HID write", &mut t);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_selection() {
        let mut v: Vec<Duration> = (1..=100).rev().map(Duration::from_millis).collect();
        let (p50, p99, max) = percentiles(&mut v);
        assert_eq!(p50, Duration::from_millis(51));
        assert_eq!(p99, Duration::from_millis(99));
        assert_eq!(max, Duration::from_millis(100));
        assert_eq!(percentiles(&mut []), Default::default());
    }
}
