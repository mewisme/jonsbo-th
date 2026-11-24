//! Jonsbo TH service and CLI.

const USAGE: &str = "jonsbo_th - Jonsbo TH CPU temperature service

usage: jonsbo_th <verb>
  probe     list matching HID devices and read the sensor (read-only)
";

fn main() {
    print!("{USAGE}");
}
