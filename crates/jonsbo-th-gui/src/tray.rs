//! Notification-area icon: the current value drawn on the icon, a tooltip and a small menu.
//! Everything that touches Windows lives in [`Tray`]; the icon drawing is pure and tested.

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const ICON_SIZE: u32 = 32;

/// What the user asked for through the tray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Open,
    Reconnect,
    ToggleAutostart,
    ToggleSignIn,
    OpenLogs,
    Quit,
}

/// Everything the tray displays; the caller rebuilds it each second.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    /// Number on the icon (`None` draws `--`).
    pub value: Option<u8>,
    /// Colour band: 0 normal, 1 warm, 2 hot, anything else grey.
    pub band: i32,
    pub tooltip: String,
    /// First menu line (not clickable).
    pub status_line: String,
    pub reachable: bool,
    pub autostart: bool,
    pub sign_in: bool,
}

/// 3x5 digit bitmaps, one row per `u8` (bit 2 = left column).
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b001, 0b001],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];
const DASH: [u8; 5] = [0b000, 0b000, 0b111, 0b000, 0b000];

const SCALE: u32 = 4;
const GLYPH_W: u32 = 3 * SCALE;
const GLYPH_H: u32 = 5 * SCALE;
const GAP: u32 = 2;

fn band_color(band: i32) -> [u8; 3] {
    match band {
        0 => [0x2e, 0xa0, 0x43],
        1 => [0xd2, 0x99, 0x22],
        2 => [0xe5, 0x48, 0x4d],
        _ => [0x6e, 0x76, 0x81],
    }
}

/// RGBA pixels of the icon: a rounded square in the band colour with the value on it.
pub fn render(value: Option<u8>, band: i32) -> Vec<u8> {
    let bg = band_color(band);
    // Dark digits on amber (white is unreadable there), white elsewhere.
    let fg: [u8; 3] = if band == 1 {
        [0x1b, 0x1b, 0x1b]
    } else {
        [0xff; 3]
    };
    let n = ICON_SIZE as i32;
    let radius = 6;
    let mut px = vec![0u8; (ICON_SIZE * ICON_SIZE * 4) as usize];
    let inside = |x: i32, y: i32| {
        // Distance from the nearest corner centre when in a corner square.
        let cx = if x < radius {
            radius
        } else if x >= n - radius {
            n - 1 - radius
        } else {
            x
        };
        let cy = if y < radius {
            radius
        } else if y >= n - radius {
            n - 1 - radius
        } else {
            y
        };
        let (dx, dy) = (x - cx, y - cy);
        dx * dx + dy * dy <= radius * radius
    };
    for y in 0..n {
        for x in 0..n {
            if inside(x, y) {
                let i = ((y * n + x) * 4) as usize;
                px[i..i + 3].copy_from_slice(&bg);
                px[i + 3] = 0xff;
            }
        }
    }

    let glyphs: Vec<[u8; 5]> = match value {
        None => vec![DASH, DASH],
        Some(v) => {
            let v = v.min(99);
            if v < 10 {
                vec![DIGITS[v as usize]]
            } else {
                vec![DIGITS[(v / 10) as usize], DIGITS[(v % 10) as usize]]
            }
        }
    };
    let total_w = glyphs.len() as u32 * GLYPH_W + (glyphs.len() as u32 - 1) * GAP;
    let x0 = (ICON_SIZE - total_w) / 2;
    let y0 = (ICON_SIZE - GLYPH_H) / 2;
    for (gi, g) in glyphs.iter().enumerate() {
        let gx = x0 + gi as u32 * (GLYPH_W + GAP);
        for (row, bits) in g.iter().enumerate() {
            for col in 0..3u32 {
                if bits & (0b100 >> col) == 0 {
                    continue;
                }
                for sy in 0..SCALE {
                    for sx in 0..SCALE {
                        let x = gx + col * SCALE + sx;
                        let y = y0 + row as u32 * SCALE + sy;
                        let i = ((y * ICON_SIZE + x) * 4) as usize;
                        px[i..i + 3].copy_from_slice(&fg);
                        px[i + 3] = 0xff;
                    }
                }
            }
        }
    }
    px
}

fn icon(value: Option<u8>, band: i32) -> Result<Icon, String> {
    Icon::from_rgba(render(value, band), ICON_SIZE, ICON_SIZE).map_err(|e| e.to_string())
}

pub struct Tray {
    icon: TrayIcon,
    open: MenuItem,
    status: MenuItem,
    reconnect: MenuItem,
    autostart: CheckMenuItem,
    sign_in: CheckMenuItem,
    logs: MenuItem,
    quit: MenuItem,
    last: Option<Shown>,
}

impl Tray {
    /// Creates the icon and menu. Must run on the thread that runs the UI event loop.
    pub fn new() -> Result<Self, String> {
        let open = MenuItem::new("Open Jonsbo TH", true, None);
        let status = MenuItem::new("Connecting...", false, None);
        let reconnect = MenuItem::new("Reconnect display", true, None);
        let autostart = CheckMenuItem::new("Service starts with Windows", true, false, None);
        let sign_in = CheckMenuItem::new("Open this app at sign-in", true, false, None);
        let logs = MenuItem::new("Open log folder", true, None);
        let quit = MenuItem::new("Quit", true, None);
        let menu = Menu::new();
        menu.append_items(&[
            &open,
            &status,
            &PredefinedMenuItem::separator(),
            &reconnect,
            &autostart,
            &sign_in,
            &logs,
            &PredefinedMenuItem::separator(),
            &quit,
        ])
        .map_err(|e| e.to_string())?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("Jonsbo TH")
            .with_icon(icon(None, 3)?)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            icon: tray,
            open,
            status,
            reconnect,
            autostart,
            sign_in,
            logs,
            quit,
            last: None,
        })
    }

    /// Applies `shown`, touching only what changed.
    pub fn update(&mut self, shown: Shown) {
        if self.last.as_ref() == Some(&shown) {
            return;
        }
        let prev = self.last.as_ref();
        if prev.map(|p| (p.value, p.band)) != Some((shown.value, shown.band))
            && let Ok(i) = icon(shown.value, shown.band)
        {
            let _ = self.icon.set_icon(Some(i));
        }
        if prev.map(|p| &p.tooltip) != Some(&shown.tooltip) {
            let _ = self.icon.set_tooltip(Some(&shown.tooltip));
        }
        if prev.map(|p| &p.status_line) != Some(&shown.status_line) {
            self.status.set_text(&shown.status_line);
        }
        self.reconnect.set_enabled(shown.reachable);
        self.autostart.set_enabled(shown.reachable);
        self.autostart.set_checked(shown.autostart);
        self.sign_in.set_checked(shown.sign_in);
        self.last = Some(shown);
    }

    /// Drains pending tray and menu events.
    pub fn poll(&self) -> Vec<Action> {
        let mut out = Vec::new();
        while let Ok(e) = MenuEvent::receiver().try_recv() {
            let id = e.id();
            let action = if id == self.open.id() {
                Action::Open
            } else if id == self.reconnect.id() {
                Action::Reconnect
            } else if id == self.autostart.id() {
                Action::ToggleAutostart
            } else if id == self.sign_in.id() {
                Action::ToggleSignIn
            } else if id == self.logs.id() {
                Action::OpenLogs
            } else if id == self.quit.id() {
                Action::Quit
            } else {
                continue;
            };
            out.push(action);
        }
        while let Ok(e) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
            | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = e
            {
                out.push(Action::Open);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(px: &[u8], x: u32, y: u32) -> u8 {
        px[((y * ICON_SIZE + x) * 4 + 3) as usize]
    }

    fn rgb(px: &[u8], x: u32, y: u32) -> [u8; 3] {
        let i = ((y * ICON_SIZE + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2]]
    }

    #[test]
    fn icon_is_a_rounded_square_in_the_band_colour() {
        for band in [0, 1, 2, 3] {
            let px = render(Some(42), band);
            assert_eq!(px.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
            assert_eq!(alpha(&px, 0, 0), 0, "corner pixel is transparent");
            assert_eq!(alpha(&px, ICON_SIZE / 2, 1), 0xff);
            assert_eq!(rgb(&px, ICON_SIZE / 2, 1), band_color(band));
        }
    }

    #[test]
    fn different_values_draw_different_pixels_and_never_overflow() {
        assert_ne!(render(Some(41), 0), render(Some(42), 0));
        assert_ne!(render(None, 0), render(Some(0), 0));
        // Values above the display range clamp instead of indexing past the font.
        assert_eq!(render(Some(255), 2), render(Some(99), 2));
        // One digit is centred, so it differs from two digits.
        assert_ne!(render(Some(7), 0), render(Some(77), 0));
    }

    #[test]
    fn digit_pixels_are_drawn_in_the_foreground_colour() {
        let px = render(Some(88), 0);
        let white = (0..ICON_SIZE)
            .flat_map(|y| (0..ICON_SIZE).map(move |x| (x, y)))
            .filter(|&(x, y)| alpha(&px, x, y) == 0xff && rgb(&px, x, y) == [0xff; 3])
            .count();
        // Two eights: 13 lit cells of the 3x5 grid each, SCALE x SCALE pixels per cell.
        assert_eq!(white as u32, 2 * 13 * SCALE * SCALE);
    }
}
