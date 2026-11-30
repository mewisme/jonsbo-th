//! Jonsbo TH wire protocol. This module is the only writer of wire bytes.

/// USB vendor ID of the TH-series display.
pub const VID: u16 = 0x5131;
/// Vendor-defined HID usage page.
pub const USAGE_PAGE: u16 = 0xFF00;
/// Vendor-defined HID usage.
pub const USAGE: u16 = 0x01;
/// Windows output buffer: report-ID prefix byte plus 64-byte payload.
pub const REPORT_LEN: usize = 65;

/// Static description of a supported device model.
#[derive(Debug, PartialEq, Eq)]
pub struct DeviceProfile {
    pub name: &'static str,
    pub pid: u16,
    /// Highest value the two-digit display can show.
    pub display_max: u8,
}

/// Supported devices. TH-240 and TH-360 are indistinguishable over USB.
pub const PROFILES: &[DeviceProfile] = &[DeviceProfile {
    name: "Jonsbo TH-240/TH-360",
    pid: 0x2007,
    display_max: 99,
}];

/// Returns the profile only when VID, PID, usage page and usage all match.
pub fn profile_for(
    vid: u16,
    pid: u16,
    usage_page: u16,
    usage: u16,
) -> Option<&'static DeviceProfile> {
    if vid != VID || usage_page != USAGE_PAGE || usage != USAGE {
        return None;
    }
    PROFILES.iter().find(|p| p.pid == pid)
}

/// Fills `buf` with the output report for `value` (saturating at the profile maximum).
pub fn encode(buf: &mut [u8; REPORT_LEN], value: u8, profile: &DeviceProfile) {
    buf.fill(0);
    // buf[0] is the report-ID prefix (0). Payload starts at buf[1].
    buf[2] = 0x01;
    buf[3] = 0x02;
    buf[4] = value.min(profile.display_max);
    // buf[5] hundredths = 0, buf[6] unit = 0 (°C), buf[16] unit copy = 0.
}

/// The reading cannot be shown (NaN or negative).
#[derive(Debug, PartialEq, Eq)]
pub struct OutOfRange;

/// Rounds half-up and saturates at the profile maximum. Never wraps.
pub fn to_display_value(value: f32, profile: &DeviceProfile) -> Result<u8, OutOfRange> {
    if value.is_nan() || value < 0.0 {
        return Err(OutOfRange);
    }
    let rounded = (value + 0.5).floor();
    Ok(if rounded >= f32::from(profile.display_max) {
        profile.display_max
    } else {
        rounded as u8
    })
}

/// Why a report descriptor was rejected.
#[derive(Debug, PartialEq, Eq)]
pub enum DescriptorError {
    Truncated,
    HasReportId,
    WrongUsagePage,
    WrongUsage,
    NoOutput64,
}

impl std::fmt::Display for DescriptorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Truncated => "descriptor truncated",
            Self::HasReportId => "descriptor declares a Report ID",
            Self::WrongUsagePage => "usage page is not 0xFF00",
            Self::WrongUsage => "usage is not 0x01",
            Self::NoOutput64 => "no 64-byte output report",
        })
    }
}

impl std::error::Error for DescriptorError {}

/// Minimal HID item walker. Accepts only: no Report ID, usage page `0xFF00`,
/// usage `0x01`, and an Output item of exactly 512 bits.
pub fn validate_descriptor(desc: &[u8]) -> Result<(), DescriptorError> {
    let (mut page, mut usage) = (None::<u32>, None::<u32>);
    let (mut size, mut count) = (0u32, 0u32);
    let mut output_ok = false;
    let mut i = 0;
    while i < desc.len() {
        let prefix = desc[i];
        if prefix == 0xFE {
            // Long item: next byte is data length.
            let len = *desc.get(i + 1).ok_or(DescriptorError::Truncated)? as usize;
            i += 3 + len;
            continue;
        }
        let n = match prefix & 3 {
            3 => 4,
            n => usize::from(n),
        };
        let data = desc
            .get(i + 1..i + 1 + n)
            .ok_or(DescriptorError::Truncated)?;
        let value = data
            .iter()
            .rev()
            .fold(0u32, |a, &b| (a << 8) | u32::from(b));
        match (prefix >> 2 & 3, prefix >> 4) {
            (1, 0) => page = page.or(Some(value)),
            (1, 7) => size = value,
            (1, 8) => return Err(DescriptorError::HasReportId),
            (1, 9) => count = value,
            (2, 0) => usage = usage.or(Some(value)),
            (0, 9) if size * count == 512 => output_ok = true,
            _ => {}
        }
        i += 1 + n;
    }
    if page != Some(u32::from(USAGE_PAGE)) {
        return Err(DescriptorError::WrongUsagePage);
    }
    if usage != Some(u32::from(USAGE)) {
        return Err(DescriptorError::WrongUsage);
    }
    if output_ok {
        Ok(())
    } else {
        Err(DescriptorError::NoOutput64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: &DeviceProfile = &PROFILES[0];
    const DESC: &[u8] = &[
        0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95,
        0x40, 0x09, 0x01, 0x81, 0x02, 0x95, 0x40, 0x09, 0x01, 0x91, 0x02, 0xC0,
    ];

    #[test]
    fn encode_42_matches_fixture() {
        let mut buf = [0xAA; REPORT_LEN];
        encode(&mut buf, 42, P);
        let mut want = [0u8; REPORT_LEN];
        want[2] = 1;
        want[3] = 2;
        want[4] = 42;
        assert_eq!(buf, want);
        assert_eq!(&buf[..6], &[0x00, 0x00, 0x01, 0x02, 0x2A, 0x00]);
    }

    #[test]
    fn encode_saturates() {
        for t in [99u8, 100, 255] {
            let mut buf = [0; REPORT_LEN];
            encode(&mut buf, t, P);
            assert_eq!(buf[4], 99);
        }
    }

    #[test]
    fn display_conversion() {
        assert_eq!(to_display_value(41.5, P), Ok(42));
        assert_eq!(to_display_value(41.49, P), Ok(41));
        assert_eq!(to_display_value(0.0, P), Ok(0));
        assert_eq!(to_display_value(98.6, P), Ok(99));
        assert_eq!(to_display_value(150.0, P), Ok(99));
        assert_eq!(to_display_value(f32::INFINITY, P), Ok(99));
        assert_eq!(to_display_value(f32::NAN, P), Err(OutOfRange));
        assert_eq!(to_display_value(-1.0, P), Err(OutOfRange));
    }

    #[test]
    fn profile_matching() {
        assert!(profile_for(VID, 0x2007, USAGE_PAGE, USAGE).is_some());
        assert!(profile_for(VID, 0x2009, USAGE_PAGE, USAGE).is_none());
        assert!(profile_for(VID, 0x200A, USAGE_PAGE, USAGE).is_none());
        assert!(profile_for(VID, 0x2007, 0x0001, USAGE).is_none());
        assert!(profile_for(VID, 0x2007, USAGE_PAGE, 0x02).is_none());
        assert!(profile_for(0x1234, 0x2007, USAGE_PAGE, USAGE).is_none());
    }

    #[test]
    fn descriptor_accepts_64_byte_output() {
        assert_eq!(validate_descriptor(DESC), Ok(()));
    }

    #[test]
    fn descriptor_rejects_report_id() {
        let mut d = DESC[..7].to_vec();
        d.extend_from_slice(&[0x85, 0x01]);
        d.extend_from_slice(&DESC[7..]);
        assert_eq!(validate_descriptor(&d), Err(DescriptorError::HasReportId));
    }

    #[test]
    fn descriptor_rejects_other_shapes() {
        let mut small = DESC.to_vec();
        small[15] = 0x20; // report count 32 for the first (input) item and shared state
        small[21] = 0x20; // output count 32
        assert_eq!(
            validate_descriptor(&small),
            Err(DescriptorError::NoOutput64)
        );
        let mut page = DESC.to_vec();
        page[2] = 0x01;
        assert_eq!(
            validate_descriptor(&page),
            Err(DescriptorError::WrongUsagePage)
        );
        assert_eq!(
            validate_descriptor(&DESC[..3]),
            Err(DescriptorError::WrongUsage)
        );
        assert_eq!(
            validate_descriptor(&[0x06, 0x00]),
            Err(DescriptorError::Truncated)
        );
    }
}
