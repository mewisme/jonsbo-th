//! The display loop, run on its own thread inside the app: it alone owns the engine, the
//! hardware and every config write, so device I/O can never stall the window.

use crate::paths::DataPaths;
use jonsbo_th_core::config::Config;
use jonsbo_th_core::smoothing::Smoothing;
use jonsbo_th_core::source::SourceKind;
use jonsbo_th_engine::engine::{Command, DisplayFactory, Engine, EngineStatus, SourceFactory};
use jonsbo_th_engine::factory;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

/// A setting edited in the window; everything else in the config is kept as it is on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigChange {
    Smoothing(Smoothing),
    SampleMs(u32),
}

impl ConfigChange {
    fn apply(self, c: Config) -> Config {
        match self {
            Self::Smoothing(smoothing) => Config { smoothing, ..c },
            Self::SampleMs(sample_ms) => Config { sample_ms, ..c },
        }
    }
}

#[derive(Debug, Clone)]
pub enum RuntimeCommand {
    Engine(Command),
    Change(ConfigChange),
}

/// What the engine is running with, and what went wrong with the file.
#[derive(Debug, Clone, Default)]
pub struct ConfigState {
    pub applied: Config,
    /// The config file could not be used at startup (the defaults are running).
    pub error: Option<String>,
    /// The last requested change was not saved; handed out once by [`Runtime::snapshot`].
    pub save_failure: Option<String>,
}

#[derive(Default)]
pub struct Options {
    /// Replaces the temperature source (dry-run mode).
    pub mock_temp: Option<f32>,
    pub dry_run: bool,
}

pub struct Runtime {
    tx: Sender<RuntimeCommand>,
    status: Arc<Mutex<EngineStatus>>,
    config: Arc<Mutex<ConfigState>>,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Runtime {
    /// Loads the config and starts the display thread.
    pub fn start(paths: Arc<DataPaths>, opts: &Options) -> Result<Self, String> {
        let (cfg, error) = match paths.read_config() {
            Ok(c) => (c, None),
            Err(e) => {
                log::error!("config unusable, running with defaults: {e}");
                (Config::default(), Some(e))
            }
        };
        if opts.mock_temp.is_some() && cfg.source != SourceKind::CpuTemp {
            return Err("a dry-run needs a config whose source is cpu_temp".into());
        }
        Self::spawn(
            paths,
            cfg,
            error,
            factory::source_factory(opts.mock_temp),
            factory::display_factory(opts.dry_run),
        )
    }

    fn spawn(
        paths: Arc<DataPaths>,
        cfg: Config,
        error: Option<String>,
        source_factory: SourceFactory,
        display_factory: DisplayFactory,
    ) -> Result<Self, String> {
        let (tx, rx) = channel();
        let status = Arc::new(Mutex::new(EngineStatus::default()));
        let config = Arc::new(Mutex::new(ConfigState {
            applied: cfg.clone(),
            error,
            save_failure: None,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let join = std::thread::Builder::new()
            .name("display".into())
            .spawn({
                let (status, config, stop) = (status.clone(), config.clone(), stop.clone());
                move || {
                    let mut engine =
                        Engine::new(cfg, source_factory, display_factory, status, Instant::now());
                    run(&mut engine, &rx, &paths, &config, &stop);
                    // Hardware handles close here, before the thread ends.
                    drop(engine);
                }
            })
            .map_err(|e| format!("cannot start the display thread: {e}"))?;
        Ok(Self {
            tx,
            status,
            config,
            stop,
            join: Some(join),
        })
    }

    pub fn sender(&self) -> Sender<RuntimeCommand> {
        self.tx.clone()
    }

    pub fn send(&self, c: RuntimeCommand) {
        let _ = self.tx.send(c);
    }

    /// Current engine status and config state; a pending save failure is reported once.
    pub fn snapshot(&self) -> (EngineStatus, ConfigState) {
        let status = locked(&self.status).clone();
        let mut config = locked(&self.config);
        let state = config.clone();
        config.save_failure = None;
        (status, state)
    }

    /// Stops the thread and waits until the hardware has been released. Idempotent.
    pub fn shutdown(&mut self) {
        let Some(join) = self.join.take() else { return };
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.tx.send(RuntimeCommand::Engine(Command::Stop));
        let _ = join.join();
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run(
    engine: &mut Engine,
    rx: &std::sync::mpsc::Receiver<RuntimeCommand>,
    paths: &DataPaths,
    config: &Mutex<ConfigState>,
    stop: &AtomicBool,
) {
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let next = engine.tick(Instant::now());
        match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(cmd) => {
                // Quitting wins over anything still queued.
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                match cmd {
                    RuntimeCommand::Engine(c) => {
                        if !engine.command(c, Instant::now()) {
                            break;
                        }
                    }
                    RuntimeCommand::Change(change) => {
                        apply_change(engine, paths, config, change);
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// Re-reads the file, edits one setting, saves, then applies. Any failure leaves the file
/// and the running config as they were.
fn apply_change(
    engine: &mut Engine,
    paths: &DataPaths,
    config: &Mutex<ConfigState>,
    change: ConfigChange,
) {
    let result = (|| {
        let base = paths.read_config()?;
        let next = change.apply(base.clone());
        next.validate().map_err(|e| e.to_string())?;
        if next != base {
            next.save(&paths.config).map_err(|e| e.to_string())?;
        }
        Ok::<_, String>(next)
    })();
    let mut state = locked(config);
    match result {
        Ok(next) => {
            if next != state.applied {
                engine.command(Command::ConfigChanged(next.clone()), Instant::now());
            }
            state.applied = next;
            state.error = None;
        }
        Err(e) => {
            log::warn!("config change not saved: {e}");
            state.save_failure = Some(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths;
    use jonsbo_th_engine::device::{DeviceError, Display};
    use jonsbo_th_engine::engine::mock_summary;
    use jonsbo_th_engine::source::MockProvider;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    struct Counted {
        frames: Arc<AtomicUsize>,
        drops: Arc<AtomicUsize>,
    }

    impl Display for Counted {
        fn write(
            &mut self,
            _: &[u8; jonsbo_th_core::protocol::REPORT_LEN],
        ) -> Result<(), DeviceError> {
            self.frames.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    impl Drop for Counted {
        fn drop(&mut self) {
            self.drops.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn rig(dir: &std::path::Path) -> (Runtime, Arc<AtomicUsize>, Arc<AtomicUsize>) {
        let paths = Arc::new(paths::mock(dir).unwrap());
        let (frames, drops) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (f2, d2) = (frames.clone(), drops.clone());
        let (cfg, error) = match paths.read_config() {
            Ok(c) => (c, None),
            Err(e) => (Config::default(), Some(e)),
        };
        let rt = Runtime::spawn(
            paths,
            cfg,
            error,
            Box::new(|_| Ok(Box::new(MockProvider::fixed(55.0)))),
            Box::new(move || {
                Ok((
                    Box::new(Counted {
                        frames: f2.clone(),
                        drops: d2.clone(),
                    }) as Box<dyn Display>,
                    &jonsbo_th_core::protocol::PROFILES[0],
                    mock_summary(),
                ))
            }),
        )
        .unwrap();
        (rt, frames, drops)
    }

    fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !cond() {
            assert!(Instant::now() < end, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn shutdown_joins_after_the_hardware_is_released_and_nothing_more_is_sent() {
        let dir = tempfile::tempdir().unwrap();
        let (mut rt, frames, drops) = rig(dir.path());
        wait_for("a frame", || frames.load(Ordering::SeqCst) > 0);
        assert_eq!(drops.load(Ordering::SeqCst), 0);
        rt.shutdown();
        assert_eq!(
            drops.load(Ordering::SeqCst),
            1,
            "display dropped before join returned"
        );
        let sent = frames.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(frames.load(Ordering::SeqCst), sent);
        rt.shutdown();
    }

    #[test]
    fn a_change_keeps_every_other_field_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            "source = \"cpu_usage\"\ntransmit_ms = 220\n",
        )
        .unwrap();
        let (rt, _, _) = rig(dir.path());
        rt.send(RuntimeCommand::Change(ConfigChange::SampleMs(2000)));
        wait_for("the change", || rt.snapshot().1.applied.sample_ms == 2000);
        let on_disk = Config::load(&dir.path().join("config.toml")).unwrap();
        assert_eq!(
            (on_disk.sample_ms, on_disk.transmit_ms, on_disk.source),
            (2000, 220, SourceKind::CpuUsage)
        );
        assert_eq!(rt.snapshot().1.applied, on_disk);
    }

    #[test]
    fn a_broken_file_or_invalid_value_changes_nothing_and_is_reported_once() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.toml");
        std::fs::write(&file, "smoothing = ").unwrap();
        let (rt, _, _) = rig(dir.path());
        assert!(rt.snapshot().1.error.is_some());
        rt.send(RuntimeCommand::Change(ConfigChange::SampleMs(2000)));
        wait_for("the failure", || rt.snapshot().1.save_failure.is_some());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "smoothing = ");
        assert_eq!(rt.snapshot().1.applied.sample_ms, 1000);
        assert!(rt.snapshot().1.save_failure.is_none(), "reported once");

        std::fs::write(&file, "").unwrap();
        rt.send(RuntimeCommand::Change(ConfigChange::SampleMs(10)));
        wait_for("the rejection", || rt.snapshot().1.save_failure.is_some());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "");
        assert_eq!(rt.snapshot().1.applied.sample_ms, 1000);
    }
}
