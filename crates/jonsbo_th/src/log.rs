//! Rotating file logger (1 MiB, current + one rotated file) with optional stderr echo.

use log::{Level, LevelFilter, Log, Metadata, Record};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BYTES: u64 = 1024 * 1024;

struct Sink {
    path: PathBuf,
    file: File,
    size: u64,
}

struct Logger {
    sink: Option<Mutex<Sink>>,
    stderr: bool,
    level: LevelFilter,
}

/// `%ProgramData%\JonsboTH`, or `JONSBO_TH_DATA` when set (development and tests).
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("JONSBO_TH_DATA") {
        return PathBuf::from(d);
    }
    PathBuf::from(std::env::var_os("PROGRAMDATA").unwrap_or_else(|| r"C:\ProgramData".into()))
        .join("JonsboTH")
}

fn open_append(path: &Path) -> std::io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

/// Days since epoch to (y, m, d), proleptic Gregorian.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn timestamp() -> String {
    let s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    let (y, m, d) = civil(s.div_euclid(86_400));
    let t = s.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        t / 3600,
        t % 3600 / 60,
        t % 60
    )
}

impl Sink {
    fn write_line(&mut self, line: &str) {
        if self.size + line.len() as u64 > MAX_BYTES {
            let rotated = self.path.with_extension("log.1");
            let _ = std::fs::remove_file(&rotated);
            if std::fs::rename(&self.path, &rotated).is_ok()
                && let Ok(f) = open_append(&self.path)
            {
                self.file = f;
                self.size = 0;
            }
        }
        if self.file.write_all(line.as_bytes()).is_ok() {
            self.size += line.len() as u64;
        }
    }
}

impl Log for Logger {
    fn enabled(&self, m: &Metadata) -> bool {
        m.level() <= self.level
    }

    fn log(&self, r: &Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let lvl = match r.level() {
            Level::Error => "ERROR",
            Level::Warn => "WARN",
            Level::Info => "INFO",
            Level::Debug => "DEBUG",
            Level::Trace => "TRACE",
        };
        let line = format!("{} {lvl} {}\n", timestamp(), r.args());
        if self.stderr {
            eprint!("{line}");
        }
        if let Some(s) = &self.sink {
            s.lock()
                .unwrap_or_else(|e| e.into_inner())
                .write_line(&line);
        }
    }

    fn flush(&self) {}
}

/// Installs the global logger. File failures are tolerated (stderr only).
pub fn init(to_stderr: bool) {
    let level = match std::env::var("JONSBO_TH_LOG").as_deref() {
        Ok("debug") => LevelFilter::Debug,
        Ok("trace") => LevelFilter::Trace,
        _ => LevelFilter::Info,
    };
    let dir = data_dir().join("logs");
    let sink = std::fs::create_dir_all(&dir).ok().and_then(|()| {
        let path = dir.join("jonsbo_th.log");
        let file = open_append(&path).ok()?;
        let size = file.metadata().map_or(0, |m| m.len());
        Some(Mutex::new(Sink { path, file, size }))
    });
    let logger = Box::leak(Box::new(Logger {
        sink,
        stderr: to_stderr,
        level,
    }));
    if log::set_logger(logger).is_ok() {
        log::set_max_level(level);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(19_782), (2024, 2, 29));
        assert_eq!(civil(11_017), (2000, 3, 1));
    }

    #[test]
    fn rotates_at_limit_keeping_one_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("jonsbo_th.log");
        let file = open_append(&path).unwrap();
        let mut s = Sink {
            path: path.clone(),
            file,
            size: 0,
        };
        let line = "x".repeat(1000) + "\n";
        for _ in 0..1100 {
            s.write_line(&line);
        }
        assert!(path.with_extension("log.1").exists());
        assert!(std::fs::metadata(&path).unwrap().len() <= MAX_BYTES);
        assert!(!path.with_extension("log.2").exists());
    }
}
