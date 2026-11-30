//! Pure geometry for the temperature gauge and the history sparkline (SVG path strings
//! rendered by Slint `Path` elements). No Slint types, so everything here is unit-tested.

use std::collections::VecDeque;

/// Gauge viewbox: a 200x200 square, the arc centred in it.
pub const GAUGE_SIZE: f32 = 200.0;
const GAUGE_RADIUS: f32 = 82.0;
/// The gauge spans 270 degrees, starting bottom-left and sweeping clockwise.
const GAUGE_START_DEG: f32 = 135.0;
const GAUGE_SWEEP_DEG: f32 = 270.0;
/// Temperature that fills the gauge.
pub const GAUGE_MAX_C: f32 = 100.0;

/// Sparkline viewbox; must match the `Sparkline` element size in the UI.
pub const SPARK_W: f32 = 372.0;
pub const SPARK_H: f32 = 48.0;
/// Samples kept for the sparkline (one per second, so five minutes).
pub const HISTORY_LEN: usize = 300;
/// The vertical axis never spans less than this, so a flat line stays flat.
const MIN_SPAN_C: f32 = 10.0;

fn point(angle_deg: f32) -> (f32, f32) {
    let c = GAUGE_SIZE / 2.0;
    let a = angle_deg.to_radians();
    (c + GAUGE_RADIUS * a.cos(), c + GAUGE_RADIUS * a.sin())
}

/// Arc covering `fraction` (0..=1) of the gauge; empty when there is nothing to draw.
pub fn gauge_arc(fraction: f32) -> String {
    let f = fraction.clamp(0.0, 1.0);
    if f <= 0.0 {
        return String::new();
    }
    let sweep = GAUGE_SWEEP_DEG * f;
    let (x0, y0) = point(GAUGE_START_DEG);
    let (x1, y1) = point(GAUGE_START_DEG + sweep);
    let large = i32::from(sweep > 180.0);
    format!("M {x0:.2} {y0:.2} A {GAUGE_RADIUS} {GAUGE_RADIUS} 0 {large} 1 {x1:.2} {y1:.2}")
}

/// Fraction of the gauge for a temperature (negative and over-range values are clamped).
pub fn gauge_fraction(temp_c: f32) -> f32 {
    (temp_c / GAUGE_MAX_C).clamp(0.0, 1.0)
}

/// Colour band of a temperature: 0 normal, 1 warm, 2 hot. Display only, not configurable.
pub fn band(temp_c: f32) -> i32 {
    if temp_c < 60.0 {
        0
    } else if temp_c < 80.0 {
        1
    } else {
        2
    }
}

/// Recent temperatures, oldest first.
#[derive(Debug, Default)]
pub struct History {
    samples: VecDeque<f32>,
}

impl History {
    pub fn push(&mut self, temp_c: f32) {
        if self.samples.len() == HISTORY_LEN {
            self.samples.pop_front();
        }
        self.samples.push_back(temp_c);
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    pub fn sparkline(&self) -> Option<Sparkline> {
        let values: Vec<f32> = self.samples.iter().copied().collect();
        let mut spark = sparkline(&values)?;
        spark.span = span_label(values.len());
        Some(spark)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sparkline {
    pub commands: String,
    /// How much time the line covers, e.g. `last 40 s` or `last 5 min`.
    pub span: String,
    /// Axis range label, e.g. `42-58 °C`.
    pub range: String,
}

/// One sample per second, so the sample count is the covered time in seconds.
pub fn span_label(samples: usize) -> String {
    if samples < 90 {
        format!("last {samples} s")
    } else {
        format!("last {} min", samples / 60)
    }
}

/// Polyline over the samples scaled into `SPARK_W` x `SPARK_H`; `None` below two samples.
pub fn sparkline(values: &[f32]) -> Option<Sparkline> {
    if values.len() < 2 {
        return None;
    }
    let (mut lo, mut hi) = values
        .iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    let (shown_lo, shown_hi) = (lo, hi);
    if hi - lo < MIN_SPAN_C {
        let mid = (lo + hi) / 2.0;
        lo = mid - MIN_SPAN_C / 2.0;
        hi = mid + MIN_SPAN_C / 2.0;
    }
    let last = (values.len() - 1) as f32;
    let mut commands = String::with_capacity(values.len() * 14);
    for (i, v) in values.iter().enumerate() {
        let x = i as f32 / last * SPARK_W;
        let y = SPARK_H - (v - lo) / (hi - lo) * SPARK_H;
        commands.push_str(if i == 0 { "M " } else { " L " });
        commands.push_str(&format!("{x:.1} {y:.1}"));
    }
    let range = if shown_lo.round() == shown_hi.round() {
        format!("{:.0} \u{b0}C", shown_lo)
    } else {
        format!("{:.0}-{:.0} \u{b0}C", shown_lo, shown_hi)
    };
    Some(Sparkline {
        commands,
        span: String::new(),
        range,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_gauge_draws_nothing_and_full_gauge_ends_at_the_far_end() {
        assert_eq!(gauge_arc(0.0), "");
        let full = gauge_arc(1.0);
        // 270 degrees is a large arc, clockwise, ending bottom-right (mirror of the start).
        assert!(full.contains(" 0 1 1 "), "{full}");
        let nums: Vec<f32> = full
            .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
            .filter_map(|s| s.parse().ok())
            .collect();
        let (x0, y0, x1, y1) = (nums[0], nums[1], nums[nums.len() - 2], nums[nums.len() - 1]);
        assert!((x0 + x1 - GAUGE_SIZE).abs() < 0.02, "{full}");
        assert!((y0 - y1).abs() < 0.02, "{full}");
        assert!(y0 > GAUGE_SIZE / 2.0, "ends below the centre: {full}");
    }

    #[test]
    fn short_arc_is_not_a_large_arc() {
        assert!(gauge_arc(0.3).contains(" 0 0 1 "));
    }

    #[test]
    fn fraction_and_band_clamp_and_split_at_the_documented_limits() {
        assert_eq!(gauge_fraction(-5.0), 0.0);
        assert_eq!(gauge_fraction(150.0), 1.0);
        assert_eq!(gauge_fraction(50.0), 0.5);
        assert_eq!(
            [band(59.9), band(60.0), band(79.9), band(80.0)],
            [0, 1, 1, 2]
        );
    }

    #[test]
    fn sparkline_needs_two_points_and_keeps_a_minimum_span() {
        assert!(sparkline(&[50.0]).is_none());
        let flat = sparkline(&[50.0, 50.0, 50.0]).unwrap();
        // flat data sits mid-height instead of stretching to the edges
        assert!(
            flat.commands.contains(&format!("{:.1}", SPARK_H / 2.0)),
            "{}",
            flat.commands
        );
        assert_eq!(flat.range, "50 \u{b0}C");
    }

    #[test]
    fn sparkline_maps_extremes_to_the_box_edges() {
        let s = sparkline(&[40.0, 60.0]).unwrap();
        assert_eq!(
            s.commands,
            format!("M 0.0 {:.1} L {:.1} 0.0", SPARK_H, SPARK_W)
        );
        assert_eq!(s.range, "40-60 \u{b0}C");
    }

    #[test]
    fn span_label_counts_seconds_then_minutes() {
        assert_eq!(span_label(2), "last 2 s");
        assert_eq!(span_label(89), "last 89 s");
        assert_eq!(span_label(90), "last 1 min");
        assert_eq!(span_label(300), "last 5 min");
    }

    #[test]
    fn history_keeps_only_the_newest_samples() {
        let mut h = History::default();
        for i in 0..(HISTORY_LEN + 10) {
            h.push(i as f32);
        }
        let s = h.sparkline().unwrap();
        assert!(s.range.starts_with("10-"), "{}", s.range);
        assert_eq!(s.span, "last 5 min");
        h.clear();
        assert!(h.sparkline().is_none());
    }
}
