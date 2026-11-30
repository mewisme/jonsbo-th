//! Named-pipe server. The request dispatcher is pure and testable; the pipe layer
//! uses overlapped I/O so every read has a timeout and `stop` interrupts any wait.

use jonsbo_th_core::config::Config;
use jonsbo_th_core::ipc::{self, IpcError, PROTOCOL_VERSION, Request, Response, RuntimeStatus};
use std::io::{Read, Write};
use std::sync::Arc;

/// What the dispatcher needs from the running service.
pub trait Backend: Send + Sync {
    fn status(&self) -> RuntimeStatus;
    fn config(&self) -> Config;
    /// `Err((code, message))` on invalid or unwritable config.
    fn set_config(&self, cfg: Config) -> Result<(), (String, String)>;
    fn reconnect(&self) -> Result<(), (String, String)>;
}

/// Per-connection state.
#[derive(Default)]
pub struct Session {
    greeted: bool,
}

fn error(code: &str, message: impl Into<String>) -> Response {
    Response::Error {
        code: code.into(),
        message: message.into(),
    }
}

/// Returns the reply and whether the connection should stay open.
pub fn dispatch(req: Request, session: &mut Session, backend: &dyn Backend) -> (Response, bool) {
    match req {
        Request::Hello { version } if version == PROTOCOL_VERSION => {
            session.greeted = true;
            (
                Response::Hello {
                    version: PROTOCOL_VERSION,
                },
                true,
            )
        }
        Request::Hello { version } => (
            error(
                "version",
                format!("client protocol {version}, service protocol {PROTOCOL_VERSION}"),
            ),
            false,
        ),
        _ if !session.greeted => (error("handshake", "Hello required first"), false),
        Request::GetStatus => (Response::Status(backend.status()), true),
        Request::GetConfig => (Response::Config(backend.config()), true),
        Request::SetConfig { config } => match backend.set_config(config) {
            Ok(()) => (Response::Ok, true),
            Err((code, message)) => (Response::Error { code, message }, true),
        },
        Request::Reconnect => match backend.reconnect() {
            Ok(()) => (Response::Ok, true),
            Err((code, message)) => (Response::Error { code, message }, true),
        },
    }
}

/// Serves one connection until the peer closes, errors, or times out.
pub fn serve_connection<S: Read + Write>(stream: &mut S, backend: &dyn Backend) {
    let mut session = Session::default();
    loop {
        let req: Request = match ipc::read_frame(stream) {
            Ok(r) => r,
            Err(IpcError::Protocol(m)) => {
                let _ = ipc::write_frame(stream, &error("bad_request", m));
                return;
            }
            Err(_) => return,
        };
        let (resp, keep) = dispatch(req, &mut session, backend);
        if ipc::write_frame(stream, &resp).is_err() || !keep {
            return;
        }
    }
}

#[cfg(windows)]
pub use pipe::{StopEvent, serve};

#[cfg(windows)]
mod pipe {
    use super::*;
    use std::io;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL,
        LocalFree, WAIT_OBJECT_0,
    };
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX, ReadFile,
        WriteFile,
    };
    use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows::Win32::System::Threading::{
        CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
    };
    use windows::core::{PCWSTR, w};

    /// SYSTEM and Administrators full control. Interactive users may read and write data
    /// (0x12008B: READ_DATA, WRITE_DATA, READ_EA, READ_ATTRIBUTES, READ_CONTROL, SYNCHRONIZE)
    /// but not create pipe instances (FILE_APPEND_DATA / FILE_CREATE_PIPE_INSTANCE, 0x4):
    /// with several instances alive, that right would let any user plant a rogue server.
    /// Clients must therefore open the pipe with exactly these rights, not GENERIC_WRITE.
    /// The owner (whoever runs the server: SYSTEM for the service, the developer for a foreground
    /// run) keeps full control so it can create the further instances itself.
    const PIPE_SDDL: PCWSTR = w!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;OW)(A;;0x12008B;;;IU)");
    const READ_TIMEOUT_MS: u32 = 2000;
    /// Clients served at once; further ones are dropped so a flood cannot exhaust threads.
    const MAX_CONNECTIONS: usize = 8;

    /// Manual-reset event that interrupts the server.
    pub struct StopEvent(HANDLE);

    // SAFETY: event handles are thread-safe kernel objects.
    unsafe impl Send for StopEvent {}
    unsafe impl Sync for StopEvent {}

    impl StopEvent {
        pub fn new() -> io::Result<Self> {
            // SAFETY: plain event creation, no pointers.
            unsafe { CreateEventW(None, true, false, None) }
                .map(Self)
                .map_err(io::Error::other)
        }

        fn is_set(&self) -> bool {
            // SAFETY: handle is valid for the lifetime of `self`.
            unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
        }

        pub fn signal(&self) {
            // SAFETY: handle is valid for the lifetime of `self`.
            unsafe {
                let _ = SetEvent(self.0);
            }
        }
    }

    impl Drop for StopEvent {
        fn drop(&mut self) {
            // SAFETY: handle owned by `self`, closed once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    /// Owns one pipe instance and the event used for its overlapped I/O.
    struct Conn {
        pipe: HANDLE,
        io_event: HANDLE,
        stop: Arc<StopEvent>,
    }

    // SAFETY: both fields are plain kernel handles, valid from any thread; a `Conn` is only
    // ever used by one thread at a time.
    unsafe impl Send for Conn {}

    impl Drop for Conn {
        fn drop(&mut self) {
            // SAFETY: both handles are owned by `self` and closed exactly once.
            unsafe {
                let _ = CloseHandle(self.io_event);
                let _ = CloseHandle(self.pipe);
            }
        }
    }

    enum Wait {
        Done(u32),
        Timeout,
        Stopped,
        Failed(windows::core::Error),
    }

    impl Conn {
        fn new(pipe: HANDLE, stop: Arc<StopEvent>) -> io::Result<Self> {
            // SAFETY: plain event creation.
            match unsafe { CreateEventW(None, true, false, None) } {
                Ok(io_event) => Ok(Self {
                    pipe,
                    io_event,
                    stop,
                }),
                Err(e) => {
                    // SAFETY: `pipe` is a fresh handle nobody else owns.
                    unsafe {
                        let _ = CloseHandle(pipe);
                    }
                    Err(io::Error::other(e))
                }
            }
        }

        /// Waits for a pending overlapped op; cancels it on timeout or stop.
        fn finish(&self, ov: &mut OVERLAPPED, timeout: u32) -> Wait {
            let handles = [self.io_event, self.stop.0];
            // SAFETY: both handles are valid events.
            let r = unsafe { WaitForMultipleObjects(&handles, false, timeout) };
            let mut n = 0u32;
            if r.0 == WAIT_OBJECT_0.0 {
                // SAFETY: `ov` belongs to the completed operation on `pipe`.
                return match unsafe { GetOverlappedResult(self.pipe, ov, &mut n, false) } {
                    Ok(()) => Wait::Done(n),
                    Err(e) => Wait::Failed(e),
                };
            }
            // SAFETY: cancel then wait for the cancelled op so `ov` and the buffer are idle.
            unsafe {
                let _ = CancelIoEx(self.pipe, Some(ov));
                let _ = GetOverlappedResult(self.pipe, ov, &mut n, true);
            }
            if r.0 == WAIT_OBJECT_0.0 + 1 {
                Wait::Stopped
            } else {
                Wait::Timeout
            }
        }

        fn new_overlapped(&self) -> OVERLAPPED {
            OVERLAPPED {
                hEvent: self.io_event,
                ..Default::default()
            }
        }

        /// Waits (briefly) for the client to close so our last reply is not discarded when
        /// the instance is closed. Bounded, and interrupted by the stop event.
        fn drain(&mut self) {
            let mut buf = [0u8; 256];
            for _ in 0..16 {
                match self.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
            }
        }
    }

    fn map(w: Wait) -> io::Result<usize> {
        match w {
            Wait::Done(n) => Ok(n as usize),
            Wait::Timeout => Err(io::ErrorKind::TimedOut.into()),
            Wait::Stopped => Err(io::ErrorKind::Interrupted.into()),
            Wait::Failed(e) if e.code() == ERROR_BROKEN_PIPE.to_hresult() => Ok(0),
            Wait::Failed(e) => Err(io::Error::other(e)),
        }
    }

    impl Read for Conn {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let mut ov = self.new_overlapped();
            // SAFETY: buffer and `ov` outlive the operation; `finish` waits or cancels it.
            let r = unsafe { ReadFile(self.pipe, Some(buf), None, Some(&mut ov)) };
            match r {
                Ok(()) => map(self.finish(&mut ov, 0)),
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                    map(self.finish(&mut ov, READ_TIMEOUT_MS))
                }
                Err(e) if e.code() == ERROR_BROKEN_PIPE.to_hresult() => Ok(0),
                Err(e) => Err(io::Error::other(e)),
            }
        }
    }

    impl Write for Conn {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let mut ov = self.new_overlapped();
            // SAFETY: as in `read`.
            let r = unsafe { WriteFile(self.pipe, Some(buf), None, Some(&mut ov)) };
            match r {
                Ok(()) => map(self.finish(&mut ov, 0)),
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                    map(self.finish(&mut ov, READ_TIMEOUT_MS))
                }
                Err(e) => Err(io::Error::other(e)),
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Creates one instance of the pipe. The first one claims the name exclusively; later
    /// ones join it (users cannot create instances: see `PIPE_SDDL`).
    fn create_pipe(first: bool) -> io::Result<HANDLE> {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: valid SDDL literal; `sd` receives a LocalAlloc'd descriptor freed below.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PIPE_SDDL,
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
        }
        .map_err(io::Error::other)?;
        let sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: false.into(),
        };
        let mut open_mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
        if first {
            open_mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        // SAFETY: `sa` and the descriptor are live for the call; the kernel copies them.
        let h = unsafe {
            CreateNamedPipeW(
                w!(r"\\.\pipe\JonsboTH"),
                open_mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                8192,
                8192,
                0,
                Some(&sa),
            )
        };
        // SAFETY: `sd.0` was allocated by the conversion call above.
        unsafe {
            LocalFree(Some(HLOCAL(sd.0)));
        }
        if h.is_invalid() {
            Err(io::Error::last_os_error())
        } else {
            Ok(h)
        }
    }

    enum Accepted {
        Client,
        Stopped,
    }

    /// Waits for a client to connect to `conn`, or for the stop event.
    fn accept(conn: &mut Conn) -> io::Result<Accepted> {
        let mut ov = conn.new_overlapped();
        // SAFETY: `ov` is live until `finish` returns.
        let r = unsafe { ConnectNamedPipe(conn.pipe, Some(&mut ov)) };
        match r {
            Ok(()) => Ok(Accepted::Client),
            Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => Ok(Accepted::Client),
            Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                match conn.finish(&mut ov, INFINITE) {
                    Wait::Done(_) => Ok(Accepted::Client),
                    Wait::Stopped => Ok(Accepted::Stopped),
                    Wait::Timeout => Err(io::ErrorKind::TimedOut.into()),
                    Wait::Failed(e) => Err(io::Error::other(e)),
                }
            }
            Err(e) => Err(io::Error::other(e)),
        }
    }

    /// Serves clients concurrently (one thread each, at most [`MAX_CONNECTIONS`]) until
    /// `stop` is signalled, then waits for the sessions to end.
    pub fn serve(backend: Arc<dyn Backend>, stop: Arc<StopEvent>) -> io::Result<()> {
        let active = Arc::new(AtomicUsize::new(0));
        let mut sessions: Vec<std::thread::JoinHandle<()>> = Vec::new();
        let mut first = true;
        let result = loop {
            let pipe = match create_pipe(first) {
                Ok(h) => h,
                // Another process owns the name: nothing to serve.
                Err(e) if first => break Err(e),
                Err(e) => {
                    log::warn!("cannot create a pipe instance: {e}");
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    if stop.is_set() {
                        break Ok(());
                    }
                    continue;
                }
            };
            first = false;
            let mut conn = match Conn::new(pipe, stop.clone()) {
                Ok(c) => c,
                Err(e) => break Err(e),
            };
            match accept(&mut conn) {
                Ok(Accepted::Stopped) => break Ok(()),
                Ok(Accepted::Client) => {}
                Err(e) => {
                    // A client that vanished while connecting; the instance is just dropped.
                    log::debug!("pipe accept failed: {e}");
                    continue;
                }
            }
            if active.fetch_add(1, Ordering::AcqRel) >= MAX_CONNECTIONS {
                active.fetch_sub(1, Ordering::AcqRel);
                log::warn!("too many pipe clients; dropping one");
                continue;
            }
            sessions.retain(|h| !h.is_finished());
            let (backend, active_for_thread) = (backend.clone(), active.clone());
            let spawned = std::thread::Builder::new()
                .name("ipc-session".into())
                .spawn(move || {
                    let mut conn = conn;
                    serve_connection(&mut conn, backend.as_ref());
                    conn.drain();
                    active_for_thread.fetch_sub(1, Ordering::AcqRel);
                });
            match spawned {
                Ok(h) => sessions.push(h),
                Err(e) => {
                    active.fetch_sub(1, Ordering::AcqRel);
                    log::warn!("cannot start a pipe session thread: {e}");
                }
            }
        };
        for h in sessions {
            let _ = h.join();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jonsbo_th_core::ipc::DeviceSummary;
    use std::io::Cursor;
    use std::sync::Mutex;

    struct Fake(Mutex<Config>);
    impl Backend for Fake {
        fn status(&self) -> RuntimeStatus {
            RuntimeStatus {
                service_version: "t".into(),
                device: None::<DeviceSummary>,
                connected: false,
                source: jonsbo_th_core::source::SourceKind::default(),
                value: None,
                source_name: "x".into(),
                source_ok: false,
                last_update_unix_ms: None,
                last_error: None,
                config_error: None,
                autostart: true,
            }
        }
        fn config(&self) -> Config {
            self.0.lock().unwrap().clone()
        }
        fn set_config(&self, cfg: Config) -> Result<(), (String, String)> {
            cfg.validate()
                .map_err(|e| ("invalid".to_string(), e.to_string()))?;
            *self.0.lock().unwrap() = cfg;
            Ok(())
        }
        fn reconnect(&self) -> Result<(), (String, String)> {
            Ok(())
        }
    }

    fn fake() -> Fake {
        Fake(Mutex::new(Config::default()))
    }

    fn hello() -> Request {
        Request::Hello {
            version: PROTOCOL_VERSION,
        }
    }

    #[test]
    fn handshake_required_and_version_checked() {
        let b = fake();
        let mut s = Session::default();
        let (r, keep) = dispatch(Request::GetStatus, &mut s, &b);
        assert!(matches!(r, Response::Error { ref code, .. } if code == "handshake") && !keep);
        let mut s = Session::default();
        let (r, keep) = dispatch(Request::Hello { version: 99 }, &mut s, &b);
        assert!(matches!(r, Response::Error { ref code, .. } if code == "version") && !keep);
        let (r, keep) = dispatch(hello(), &mut s, &b);
        assert!(matches!(r, Response::Hello { .. }) && keep);
    }

    #[test]
    fn set_config_validates_and_applies() {
        let b = fake();
        let mut s = Session::default();
        dispatch(hello(), &mut s, &b);
        let bad = Config {
            sample_ms: 1,
            ..Config::default()
        };
        let (r, keep) = dispatch(Request::SetConfig { config: bad }, &mut s, &b);
        assert!(
            matches!(r, Response::Error { ref code, ref message } if code == "invalid" && message.contains("sample_ms"))
        );
        assert!(keep);
        let good = Config {
            transmit_ms: 250,
            ..Config::default()
        };
        assert_eq!(
            dispatch(
                Request::SetConfig {
                    config: good.clone()
                },
                &mut s,
                &b
            )
            .0,
            Response::Ok
        );
        assert_eq!(
            dispatch(Request::GetConfig, &mut s, &b).0,
            Response::Config(good)
        );
    }

    /// Duplex test stream: reads from `input`, collects `output`.
    struct Duplex(Cursor<Vec<u8>>, Vec<u8>);
    impl Read for Duplex {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            self.0.read(b)
        }
    }
    impl Write for Duplex {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.1.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn connection_serves_requests_and_rejects_garbage() {
        let b = fake();
        let mut input = Vec::new();
        ipc::write_frame(&mut input, &hello()).unwrap();
        ipc::write_frame(&mut input, &Request::GetStatus).unwrap();
        let mut d = Duplex(Cursor::new(input), Vec::new());
        serve_connection(&mut d, &b);
        let mut out = Cursor::new(d.1);
        assert!(matches!(
            ipc::read_frame::<_, Response>(&mut out).unwrap(),
            Response::Hello { .. }
        ));
        assert!(matches!(
            ipc::read_frame::<_, Response>(&mut out).unwrap(),
            Response::Status(_)
        ));

        let body = br#"{"type":"Nope"}"#;
        let mut bad = (body.len() as u32).to_le_bytes().to_vec();
        bad.extend_from_slice(body);
        let mut d = Duplex(Cursor::new(bad), Vec::new());
        serve_connection(&mut d, &b);
        let r: Response = ipc::read_frame(&mut Cursor::new(d.1)).unwrap();
        assert!(matches!(r, Response::Error { code, .. } if code == "bad_request"));

        let mut huge = ((ipc::MAX_FRAME + 1) as u32).to_le_bytes().to_vec();
        huge.extend(vec![0; 16]);
        let mut d = Duplex(Cursor::new(huge), Vec::new());
        serve_connection(&mut d, &b);
        assert!(
            d.1.is_empty(),
            "oversize frame must drop the connection silently"
        );
    }
}
