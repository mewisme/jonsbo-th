//! End-to-end: real process, real named pipe, mock sensor and display.
#![cfg(windows)]

use jonsbo_th_core::config::Config;
use jonsbo_th_core::ipc::{self, IpcError, Request, Response};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Proc(Child);
impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A connected, greeted client that stays open (like a GUI between two polls).
fn hold_connection() -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .access_mode(0x1 | 0x2 | 0x80 | 0x10_0000)
        .open(ipc::PIPE_NAME)
        .expect("open the pipe");
    ipc::write_frame(
        &mut f,
        &Request::Hello {
            version: ipc::PROTOCOL_VERSION,
        },
    )
    .unwrap();
    assert!(matches!(
        ipc::read_frame::<_, Response>(&mut f).unwrap(),
        Response::Hello { .. }
    ));
    f
}

fn wait_status() -> ipc::RuntimeStatus {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(Response::Status(s)) = ipc::request(&Request::GetStatus)
            && s.value.is_some()
            && s.connected
        {
            return s;
        }
        assert!(Instant::now() < end, "service never reported a reading");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn status_and_config_over_the_pipe() {
    assert!(
        matches!(
            ipc::request(&Request::GetStatus),
            Err(IpcError::Unavailable)
        ),
        "a jonsbo-th-service instance is already running; stop it before running this test"
    );
    let dir = tempfile::tempdir().unwrap();
    let _p = Proc(
        Command::new(env!("CARGO_BIN_EXE_jonsbo-th-service"))
            .args(["run", "--mock-temp", "55", "--dry-run"])
            .env("JONSBO_TH_DATA", dir.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let s = wait_status();
    assert_eq!(s.value, Some(55.0));
    assert!(s.source_ok);
    assert_eq!(s.device.unwrap().pid, 0x2007);

    let cfg = match ipc::request(&Request::GetConfig).unwrap() {
        Response::Config(c) => c,
        r => panic!("{r:?}"),
    };
    assert_eq!(cfg, Config::default());

    let new = Config {
        transmit_ms: 250,
        ..cfg.clone()
    };
    assert_eq!(
        ipc::request(&Request::SetConfig {
            config: new.clone()
        })
        .unwrap(),
        Response::Ok
    );
    assert_eq!(Config::load(&dir.path().join("config.toml")).unwrap(), new);

    let bad = Config {
        sample_ms: 1,
        ..cfg
    };
    match ipc::request(&Request::SetConfig { config: bad }) {
        Err(IpcError::Remote { code, message }) => {
            assert_eq!(code, "invalid");
            assert!(message.contains("sample_ms"));
        }
        r => panic!("{r:?}"),
    }
    assert_eq!(ipc::request(&Request::Reconnect).unwrap(), Response::Ok);

    clients_are_served_concurrently();
}

/// An idle client must not lock the others out, and a flood must not exhaust the service.
fn clients_are_served_concurrently() {
    // Several clients stay connected while another one gets a normal answer.
    let held: Vec<_> = (0..3).map(|_| hold_connection()).collect();
    assert!(matches!(
        ipc::request(&Request::GetStatus).unwrap(),
        Response::Status(_)
    ));
    // Each held client is still usable too.
    for mut f in held {
        ipc::write_frame(&mut f, &Request::GetStatus).unwrap();
        assert!(matches!(
            ipc::read_frame::<_, Response>(&mut f).unwrap(),
            Response::Status(_)
        ));
    }

    // At the connection cap one more client is dropped, and service resumes once clients leave.
    let flood: Vec<_> = (0..8).map(|_| hold_connection()).collect();
    assert!(
        ipc::request(&Request::GetStatus).is_err(),
        "a ninth simultaneous client must be refused"
    );
    drop(flood);
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        if matches!(ipc::request(&Request::GetStatus), Ok(Response::Status(_))) {
            break;
        }
        assert!(
            Instant::now() < end,
            "service did not recover after the flood"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}
