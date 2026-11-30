use super::{Source, SourceError};
use jonsbo_th_core::source::SourceKind;
use std::collections::VecDeque;

/// Scripted provider for tests and `run --mock-temp`.
pub struct MockProvider {
    script: VecDeque<Result<f32, SourceError>>,
    steady: Result<f32, SourceError>,
}

impl MockProvider {
    /// Always returns `celsius`.
    pub fn fixed(celsius: f32) -> Self {
        Self {
            script: VecDeque::new(),
            steady: Ok(celsius),
        }
    }

    #[cfg(test)]
    /// Returns `script` in order, then `steady` forever.
    pub fn scripted(
        script: Vec<Result<f32, SourceError>>,
        steady: Result<f32, SourceError>,
    ) -> Self {
        Self {
            script: script.into(),
            steady,
        }
    }
}

impl Source for MockProvider {
    fn kind(&self) -> SourceKind {
        SourceKind::CpuTemp
    }

    fn name(&self) -> &'static str {
        "Mock"
    }

    fn read(&mut self) -> Result<f32, SourceError> {
        self.script
            .pop_front()
            .unwrap_or_else(|| self.steady.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_then_steady() {
        let mut m = MockProvider::scripted(vec![Err(SourceError::DriverMissing)], Ok(50.0));
        assert_eq!(m.read(), Err(SourceError::DriverMissing));
        assert_eq!(m.read(), Ok(50.0));
        assert_eq!(m.read(), Ok(50.0));
    }
}
