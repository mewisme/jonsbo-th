//! Sampling and transmission engine. A deterministic step machine: callers pass `now`.
//!
//! Policy: a reading is never fabricated. With no sample younger than
//! `3 x sample_ms` nothing is transmitted.

use crate::device::Display;
use crate::sensor::{SensorError, TemperatureProvider};
use jonsbo_th_core::config::Config;
use jonsbo_th_core::ipc::DeviceSummary;
use jonsbo_th_core::protocol::{self, DeviceProfile, REPORT_LEN};
use jonsbo_th_core::smoothing::Smoother;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DISPLAY_RETRY: Duration = Duration::from_secs(2);
const SENSOR_BACKOFF_MAX: Duration = Duration::from_secs(60);
const STALE_FACTOR: u32 = 3;

pub type SensorFactory =
    Box<dyn FnMut() -> Result<Box<dyn TemperatureProvider>, SensorError> + Send>;
/// Returns the display, its profile and identity. Called only while disconnected.
pub type DisplayFactory = Box<
    dyn FnMut() -> Result<(Box<dyn Display>, &'static DeviceProfile, DeviceSummary), String> + Send,
>;

/// Commands from other threads.
#[derive(Debug, Clone)]
// Suspend/Resume/Reconnect/ConfigChanged are sent by the service and IPC (next phase).
#[allow(dead_code)]
pub enum Command {
    Stop,
    Reconnect,
    Suspend,
    Resume,
    ConfigChanged(Config),
}

/// Observable state; updated only when a field changes (plus `last_update_unix_ms` per write).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EngineStatus {
    pub connected: bool,
    pub device: Option<DeviceSummary>,
    pub temp_c: Option<f32>,
    pub sensor_name: Option<&'static str>,
    pub sensor_ok: bool,
    pub last_error: Option<String>,
    pub last_update_unix_ms: Option<u64>,
}

pub struct Engine {
    cfg: Config,
    smoother: Smoother,
    sensor_factory: SensorFactory,
    display_factory: DisplayFactory,
    sensor: Option<Box<dyn TemperatureProvider>>,
    display: Option<(Box<dyn Display>, &'static DeviceProfile)>,
    sensor_retry_at: Instant,
    sensor_backoff: Duration,
    display_retry_at: Instant,
    next_sample: Instant,
    next_tx: Instant,
    last_good: Option<(u8, Instant)>,
    suspended: bool,
    buf: [u8; REPORT_LEN],
    status: Arc<Mutex<EngineStatus>>,
}

impl Engine {
    pub fn new(
        cfg: Config,
        sensor_factory: SensorFactory,
        display_factory: DisplayFactory,
        status: Arc<Mutex<EngineStatus>>,
        now: Instant,
    ) -> Self {
        Self {
            cfg,
            smoother: Smoother::default(),
            sensor_factory,
            display_factory,
            sensor: None,
            display: None,
            sensor_retry_at: now,
            sensor_backoff: Duration::from_secs(1),
            display_retry_at: now,
            next_sample: now,
            next_tx: now,
            last_good: None,
            suspended: false,
            buf: [0; REPORT_LEN],
            status,
        }
    }

    fn set_sensor_error(&self, e: &SensorError) {
        let msg = e.to_string();
        let mut s = self.status.lock().unwrap_or_else(|x| x.into_inner());
        if s.last_error.as_deref() != Some(msg.as_str()) {
            log::warn!("sensor unavailable: {msg}");
            s.last_error = Some(msg);
        }
        s.sensor_ok = false;
        s.temp_c = None;
    }

    /// Runs all work due at `now`; returns the next deadline.
    pub fn tick(&mut self, now: Instant) -> Instant {
        if self.suspended {
            // Only a command can wake the engine; poll rarely.
            return now + Duration::from_secs(3600);
        }
        self.tick_sensor(now);
        self.tick_display(now);
        self.tick_transmit(now);

        let mut next = if self.sensor.is_some() {
            self.next_sample
        } else {
            self.sensor_retry_at
        };
        let d = if self.display.is_some() {
            self.next_tx
        } else {
            self.display_retry_at
        };
        if d < next {
            next = d;
        }
        next
    }

    fn tick_sensor(&mut self, now: Instant) {
        if self.sensor.is_none() && now >= self.sensor_retry_at {
            match (self.sensor_factory)() {
                Ok(s) => {
                    log::info!("sensor opened: {}", s.name());
                    self.status
                        .lock()
                        .unwrap_or_else(|x| x.into_inner())
                        .sensor_name = Some(s.name());
                    self.sensor = Some(s);
                    self.sensor_backoff = Duration::from_secs(1);
                    self.next_sample = now;
                }
                Err(e) => {
                    self.set_sensor_error(&e);
                    self.sensor_retry_at = now + self.sensor_backoff;
                    self.sensor_backoff = (self.sensor_backoff * 2).min(SENSOR_BACKOFF_MAX);
                }
            }
        }
        let Some(sensor) = self.sensor.as_mut() else {
            return;
        };
        if now < self.next_sample {
            return;
        }
        self.next_sample = now + Duration::from_millis(u64::from(self.cfg.sample_ms));
        let reading = sensor.read_celsius().and_then(|t| {
            let smooth = self.smoother.push(t, self.cfg.smoothing);
            protocol::to_display_c(smooth, &protocol::PROFILES[0])
                .map_err(|_| SensorError::Implausible(t as i32))
        });
        match reading {
            Ok(c) => {
                self.last_good = Some((c, now));
                let mut s = self.status.lock().unwrap_or_else(|x| x.into_inner());
                if s.last_error.is_some() || !s.sensor_ok {
                    log::info!("sensor ok");
                }
                s.sensor_ok = true;
                s.last_error = None;
                s.temp_c = Some(f32::from(c));
            }
            Err(e) => {
                self.last_good = None;
                self.smoother.reset();
                self.sensor = None;
                self.set_sensor_error(&e);
                self.sensor_retry_at = now + self.sensor_backoff;
                self.sensor_backoff = (self.sensor_backoff * 2).min(SENSOR_BACKOFF_MAX);
            }
        }
    }

    fn tick_display(&mut self, now: Instant) {
        if self.display.is_some() || now < self.display_retry_at {
            return;
        }
        match (self.display_factory)() {
            Ok((d, p, summary)) => {
                log::info!("display connected: {}", p.name);
                let mut s = self.status.lock().unwrap_or_else(|x| x.into_inner());
                s.connected = true;
                s.device = Some(summary);
                drop(s);
                self.display = Some((d, p));
                self.next_tx = now;
            }
            Err(e) => {
                let mut s = self.status.lock().unwrap_or_else(|x| x.into_inner());
                if s.connected {
                    log::info!("display disconnected: {e}");
                }
                s.connected = false;
                drop(s);
                self.display_retry_at = now + DISPLAY_RETRY;
            }
        }
    }

    fn tick_transmit(&mut self, now: Instant) {
        let Some((display, profile)) = self.display.as_mut() else {
            return;
        };
        if now < self.next_tx {
            return;
        }
        self.next_tx = now + Duration::from_millis(u64::from(self.cfg.transmit_ms));
        let window = Duration::from_millis(u64::from(self.cfg.sample_ms)) * STALE_FACTOR;
        let Some((c, at)) = self.last_good else {
            return;
        };
        if now.duration_since(at) >= window {
            return;
        }
        protocol::encode(&mut self.buf, c, profile);
        match display.write(&self.buf) {
            Ok(()) => {
                let ms = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as u64);
                self.status
                    .lock()
                    .unwrap_or_else(|x| x.into_inner())
                    .last_update_unix_ms = Some(ms);
            }
            Err(e) => {
                log::warn!("display write failed: {e}; reconnecting");
                self.display = None;
                self.display_retry_at = now + DISPLAY_RETRY;
                self.status
                    .lock()
                    .unwrap_or_else(|x| x.into_inner())
                    .connected = false;
            }
        }
    }

    /// Applies a command. Returns `false` when the engine should stop.
    pub fn command(&mut self, cmd: Command, now: Instant) -> bool {
        match cmd {
            Command::Stop => return false,
            Command::Suspend => {
                log::info!("suspend: releasing handles");
                self.release();
                self.suspended = true;
            }
            Command::Resume | Command::Reconnect => {
                log::info!("reopening sensor and display");
                self.release();
                self.suspended = false;
                self.sensor_retry_at = now;
                self.display_retry_at = now;
                self.sensor_backoff = Duration::from_secs(1);
            }
            Command::ConfigChanged(cfg) => {
                log::info!("config applied");
                self.cfg = cfg;
                self.next_sample = self
                    .next_sample
                    .min(now + Duration::from_millis(u64::from(self.cfg.sample_ms)));
                self.next_tx = self
                    .next_tx
                    .min(now + Duration::from_millis(u64::from(self.cfg.transmit_ms)));
            }
        }
        true
    }

    fn release(&mut self) {
        self.sensor = None;
        self.display = None;
        self.last_good = None;
        self.smoother.reset();
        let mut s = self.status.lock().unwrap_or_else(|x| x.into_inner());
        s.connected = false;
        s.sensor_ok = false;
        s.temp_c = None;
    }
}

/// Identity used by dry-run mode and tests.
pub fn mock_summary() -> DeviceSummary {
    DeviceSummary {
        name: protocol::PROFILES[0].name.into(),
        vid: protocol::VID,
        pid: protocol::PROFILES[0].pid,
        product: None,
        path: "mock".into(),
    }
}

/// Drives `engine` until `Stop` arrives or all senders drop. Sleeps on the channel; never spins.
pub fn run_loop(engine: &mut Engine, rx: &std::sync::mpsc::Receiver<Command>) {
    use std::sync::mpsc::RecvTimeoutError;
    loop {
        let next = engine.tick(Instant::now());
        match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(cmd) => {
                if !engine.command(cmd, Instant::now()) {
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::DeviceError;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    struct Counting;
    thread_local! { static ALLOCS: Cell<usize> = const { Cell::new(0) }; }
    // SAFETY: delegates to System; only bumps a thread-local counter.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
            unsafe { System.alloc(l) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            unsafe { System.dealloc(p, l) }
        }
    }
    #[global_allocator]
    static A: Counting = Counting;

    type Shared<T> = Arc<Mutex<T>>;

    /// Provider whose answer the test controls.
    struct Switch(Shared<Result<f32, SensorError>>);
    impl TemperatureProvider for Switch {
        fn name(&self) -> &'static str {
            "Switch"
        }
        fn read_celsius(&mut self) -> Result<f32, SensorError> {
            self.0.lock().unwrap().clone()
        }
    }

    /// Display that records frames and can be told to fail.
    #[derive(Clone, Default)]
    struct Probe {
        frames: Shared<Vec<u8>>, // temperature byte of each frame
        fail: Shared<bool>,
        opens: Shared<u32>,
        absent: Shared<bool>,
    }
    struct ProbeDisplay(Probe);
    impl Display for ProbeDisplay {
        fn write(&mut self, r: &[u8; REPORT_LEN]) -> Result<(), DeviceError> {
            if *self.0.fail.lock().unwrap() {
                return Err(DeviceError::Hid("unplugged".into()));
            }
            self.0.frames.lock().unwrap().push(r[4]);
            Ok(())
        }
    }

    struct Rig {
        e: Engine,
        temp: Shared<Result<f32, SensorError>>,
        probe: Probe,
        status: Shared<EngineStatus>,
        t0: Instant,
    }

    fn rig(cfg: Config) -> Rig {
        let temp = Arc::new(Mutex::new(Ok(55.0)));
        let probe = Probe::default();
        let (t2, p2) = (temp.clone(), probe.clone());
        let status = Arc::new(Mutex::new(EngineStatus::default()));
        let t0 = Instant::now();
        let e = Engine::new(
            cfg,
            Box::new(move || Ok(Box::new(Switch(t2.clone())) as Box<dyn TemperatureProvider>)),
            Box::new(move || {
                if *p2.absent.lock().unwrap() {
                    return Err("no device".into());
                }
                *p2.opens.lock().unwrap() += 1;
                Ok((
                    Box::new(ProbeDisplay(p2.clone())) as Box<dyn Display>,
                    &protocol::PROFILES[0],
                    mock_summary(),
                ))
            }),
            status.clone(),
            t0,
        );
        Rig {
            e,
            temp,
            probe,
            status,
            t0,
        }
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Ticks every 100 ms from `from` to `to` (exclusive end).
    fn run(r: &mut Rig, from: u64, to: u64) {
        let mut t = from;
        while t < to {
            r.e.tick(r.t0 + ms(t));
            t += 100;
        }
    }

    #[test]
    fn frames_at_transmit_cadence() {
        let mut r = rig(Config {
            transmit_ms: 500,
            ..Config::default()
        });
        run(&mut r, 0, 3000);
        let n = r.probe.frames.lock().unwrap().len();
        assert!((5..=7).contains(&n), "got {n} frames in 3 s at 500 ms");
        assert!(r.probe.frames.lock().unwrap().iter().all(|&b| b == 55));
    }

    #[test]
    fn sensor_error_stops_frames_and_recovery_resumes() {
        let mut r = rig(Config::default());
        run(&mut r, 0, 2000);
        *r.temp.lock().unwrap() = Err(SensorError::Io(5));
        run(&mut r, 2000, 2600);
        let after_error = r.probe.frames.lock().unwrap().len();
        run(&mut r, 2600, 10_000);
        assert_eq!(
            r.probe.frames.lock().unwrap().len(),
            after_error,
            "frames sent without a reading"
        );
        assert!(r.status.lock().unwrap().temp_c.is_none());
        *r.temp.lock().unwrap() = Ok(60.0);
        run(&mut r, 10_000, 14_000);
        assert_eq!(*r.probe.frames.lock().unwrap().last().unwrap(), 60);
        assert!(r.probe.frames.lock().unwrap().len() > after_error);
    }

    #[test]
    fn stale_reading_is_not_resent() {
        // Sensor read keeps failing silently only via error; emulate a stalled sampler by a huge sample_ms.
        let mut r = rig(Config {
            sample_ms: 500,
            transmit_ms: 500,
            ..Config::default()
        });
        r.e.tick(r.t0);
        // jump far ahead without letting the sampler run: reading older than 3 x 500 ms.
        r.e.next_sample = r.t0 + Duration::from_secs(100);
        let n = r.probe.frames.lock().unwrap().len();
        for t in (600..4000).step_by(100) {
            r.e.tick(r.t0 + ms(t));
        }
        assert_eq!(
            r.probe.frames.lock().unwrap().len(),
            n + 2,
            "only frames inside the 1.5 s window"
        );
    }

    #[test]
    fn write_error_reconnects_every_two_seconds() {
        let mut r = rig(Config::default());
        run(&mut r, 0, 1000);
        assert_eq!(*r.probe.opens.lock().unwrap(), 1);
        *r.probe.fail.lock().unwrap() = true;
        run(&mut r, 1000, 1700);
        assert!(!r.status.lock().unwrap().connected);
        *r.probe.fail.lock().unwrap() = false;
        *r.probe.absent.lock().unwrap() = true;
        run(&mut r, 1700, 2900); // retry window not reached yet / device absent
        assert_eq!(*r.probe.opens.lock().unwrap(), 1);
        *r.probe.absent.lock().unwrap() = false;
        run(&mut r, 2900, 4000);
        assert_eq!(*r.probe.opens.lock().unwrap(), 2);
        assert!(r.status.lock().unwrap().connected);
    }

    #[test]
    fn config_change_applies_live() {
        let mut r = rig(Config::default());
        run(&mut r, 0, 3000);
        let before = r.probe.frames.lock().unwrap().len();
        let fast = Config {
            transmit_ms: 200,
            ..Config::default()
        };
        assert!(r.e.command(Command::ConfigChanged(fast), r.t0 + ms(3000)));
        run(&mut r, 3000, 5000);
        let n = r.probe.frames.lock().unwrap().len() - before;
        assert!((9..=11).contains(&n), "got {n} frames in 2 s at 200 ms");
    }

    #[test]
    fn suspend_releases_and_resume_reopens() {
        let mut r = rig(Config::default());
        run(&mut r, 0, 1000);
        r.e.command(Command::Suspend, r.t0 + ms(1000));
        assert!(!r.status.lock().unwrap().connected);
        let n = r.probe.frames.lock().unwrap().len();
        run(&mut r, 1000, 5000);
        assert_eq!(r.probe.frames.lock().unwrap().len(), n);
        r.e.command(Command::Resume, r.t0 + ms(5000));
        run(&mut r, 5000, 6000);
        assert!(r.probe.frames.lock().unwrap().len() > n);
        assert!(!r.e.command(Command::Stop, r.t0));
    }

    #[test]
    fn sensor_open_failure_backs_off_exponentially() {
        let attempts = Arc::new(Mutex::new(0u32));
        let a2 = attempts.clone();
        let t0 = Instant::now();
        let status = Arc::new(Mutex::new(EngineStatus::default()));
        let mut e = Engine::new(
            Config::default(),
            Box::new(move || {
                *a2.lock().unwrap() += 1;
                Err(SensorError::DriverMissing)
            }),
            Box::new(|| Err("none".into())),
            status.clone(),
            t0,
        );
        for s in 0..=190 {
            e.tick(t0 + Duration::from_secs(s));
        }
        // Attempts at 0,1,3,7,15,31,63,123 and (capped at 60 s) 183 = 9. Uncapped would be 8.
        assert_eq!(*attempts.lock().unwrap(), 9);
        let st = status.lock().unwrap();
        assert!(st.last_error.as_ref().unwrap().contains("PawnIO"));
        assert!(!st.sensor_ok);
    }

    #[test]
    fn steady_state_tick_does_not_allocate() {
        struct Null;
        impl Display for Null {
            fn write(&mut self, _: &[u8; REPORT_LEN]) -> Result<(), DeviceError> {
                Ok(())
            }
        }
        let t0 = Instant::now();
        let status = Arc::new(Mutex::new(EngineStatus::default()));
        let mut e = Engine::new(
            Config::default(),
            Box::new(|| {
                Ok(Box::new(crate::sensor::MockProvider::fixed(50.0))
                    as Box<dyn TemperatureProvider>)
            }),
            Box::new(|| {
                Ok((
                    Box::new(Null) as Box<dyn Display>,
                    &protocol::PROFILES[0],
                    mock_summary(),
                ))
            }),
            status,
            t0,
        );
        for i in 0..10 {
            e.tick(t0 + ms(i * 100)); // warm up: opens, first sample, first frame
        }
        let before = ALLOCS.with(Cell::get);
        for i in 10..100 {
            e.tick(t0 + ms(i * 100));
        }
        assert_eq!(
            ALLOCS.with(Cell::get),
            before,
            "steady-state ticks allocated"
        );
    }
}
