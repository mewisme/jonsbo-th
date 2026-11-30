//! Named-pipe IPC wire types, framing and a blocking client.
//!
//! Frame: `u32` little-endian length, then that many bytes of JSON (max [`MAX_FRAME`]).

use crate::config::Config;
use crate::source::SourceKind;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::io::{Read, Write};

pub const PIPE_NAME: &str = r"\\.\pipe\JonsboTH";
pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_FRAME: usize = 4096;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Request {
    Hello { version: u32 },
    GetStatus,
    GetConfig,
    SetConfig { config: Config },
    Reconnect,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Response {
    Hello { version: u32 },
    Status(RuntimeStatus),
    Config(Config),
    Ok,
    Error { code: String, message: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceSummary {
    pub name: String,
    pub vid: u16,
    pub pid: u16,
    pub product: Option<String>,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuntimeStatus {
    pub service_version: String,
    pub device: Option<DeviceSummary>,
    pub connected: bool,
    /// What the display shows; `value` is in this kind's unit.
    pub source: SourceKind,
    pub value: Option<f32>,
    /// Backend that produces the value (for diagnostics).
    pub source_name: String,
    pub source_ok: bool,
    pub last_update_unix_ms: Option<u64>,
    pub last_error: Option<String>,
    pub config_error: Option<String>,
    pub autostart: bool,
}

#[derive(Debug)]
pub enum IpcError {
    /// Pipe does not exist: the service is not running.
    Unavailable,
    /// All pipe instances are busy.
    Busy,
    TooLarge(usize),
    Io(std::io::Error),
    Protocol(String),
    Remote {
        code: String,
        message: String,
    },
}

impl std::fmt::Display for IpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable => f.write_str("service is not running"),
            Self::Busy => f.write_str("service is busy"),
            Self::TooLarge(n) => write!(f, "frame of {n} bytes exceeds {MAX_FRAME}"),
            Self::Io(e) => write!(f, "pipe I/O error: {e}"),
            Self::Protocol(m) => write!(f, "protocol error: {m}"),
            Self::Remote { code, message } => write!(f, "{message} ({code})"),
        }
    }
}

impl std::error::Error for IpcError {}

pub fn write_frame<W: Write, T: Serialize>(w: &mut W, msg: &T) -> Result<(), IpcError> {
    let body = serde_json::to_vec(msg).map_err(|e| IpcError::Protocol(e.to_string()))?;
    if body.len() > MAX_FRAME {
        return Err(IpcError::TooLarge(body.len()));
    }
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    w.write_all(&out).map_err(IpcError::Io)
}

pub fn read_frame<R: Read, T: DeserializeOwned>(r: &mut R) -> Result<T, IpcError> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len).map_err(IpcError::Io)?;
    let n = u32::from_le_bytes(len) as usize;
    if n > MAX_FRAME {
        return Err(IpcError::TooLarge(n));
    }
    let mut body = vec![0u8; n];
    r.read_exact(&mut body).map_err(IpcError::Io)?;
    serde_json::from_slice(&body).map_err(|e| IpcError::Protocol(e.to_string()))
}

/// Opens the pipe, performs the version handshake, sends `req` and returns the reply.
/// Retries briefly while all pipe instances are busy.
#[cfg(windows)]
pub fn request(req: &Request) -> Result<Response, IpcError> {
    use std::fs::OpenOptions;
    use std::os::windows::fs::OpenOptionsExt;
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    /// FILE_READ_DATA | FILE_WRITE_DATA | FILE_READ_ATTRIBUTES | SYNCHRONIZE: exactly what the
    /// service grants users. GENERIC_WRITE would also ask for FILE_APPEND_DATA (the right to
    /// create pipe instances), which the pipe's ACL denies.
    const PIPE_CLIENT_ACCESS: u32 = 0x1 | 0x2 | 0x80 | 0x10_0000;
    const ERROR_PIPE_BUSY: i32 = 231;
    let mut tries = 0;
    let mut pipe = loop {
        match OpenOptions::new()
            .access_mode(PIPE_CLIENT_ACCESS)
            .open(PIPE_NAME)
        {
            Ok(f) => break f,
            Err(e) if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND) => {
                return Err(IpcError::Unavailable);
            }
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && tries < 20 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) => return Err(IpcError::Busy),
            Err(e) => return Err(IpcError::Io(e)),
        }
    };
    write_frame(
        &mut pipe,
        &Request::Hello {
            version: PROTOCOL_VERSION,
        },
    )?;
    match read_frame::<_, Response>(&mut pipe)? {
        Response::Hello { version } if version == PROTOCOL_VERSION => {}
        Response::Error { code, message } => return Err(IpcError::Remote { code, message }),
        other => {
            return Err(IpcError::Protocol(format!(
                "unexpected handshake reply {other:?}"
            )));
        }
    }
    write_frame(&mut pipe, req)?;
    match read_frame(&mut pipe)? {
        Response::Error { code, message } => Err(IpcError::Remote { code, message }),
        r => Ok(r),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn frame_round_trip() {
        let mut buf = Vec::new();
        write_frame(
            &mut buf,
            &Request::SetConfig {
                config: Config::default(),
            },
        )
        .unwrap();
        assert_eq!(
            u32::from_le_bytes(buf[..4].try_into().unwrap()) as usize,
            buf.len() - 4
        );
        let back: Request = read_frame(&mut Cursor::new(buf)).unwrap();
        assert_eq!(
            back,
            Request::SetConfig {
                config: Config::default()
            }
        );
    }

    #[test]
    fn oversize_frame_rejected_before_allocation() {
        let mut bytes = ((MAX_FRAME + 1) as u32).to_le_bytes().to_vec();
        bytes.extend(vec![b'x'; 10]);
        assert!(matches!(
            read_frame::<_, Request>(&mut Cursor::new(bytes)),
            Err(IpcError::TooLarge(_))
        ));
        let huge = Response::Error {
            code: "x".into(),
            message: "y".repeat(MAX_FRAME),
        };
        assert!(matches!(
            write_frame(&mut Vec::new(), &huge),
            Err(IpcError::TooLarge(_))
        ));
    }

    #[test]
    fn unknown_type_and_truncation_are_errors() {
        let body = br#"{"type":"FormatDisk"}"#;
        let mut bytes = (body.len() as u32).to_le_bytes().to_vec();
        bytes.extend_from_slice(body);
        assert!(matches!(
            read_frame::<_, Request>(&mut Cursor::new(bytes)),
            Err(IpcError::Protocol(_))
        ));
        let mut short = 50u32.to_le_bytes().to_vec();
        short.extend_from_slice(b"{}");
        assert!(matches!(
            read_frame::<_, Request>(&mut Cursor::new(short)),
            Err(IpcError::Io(_))
        ));
    }
}
