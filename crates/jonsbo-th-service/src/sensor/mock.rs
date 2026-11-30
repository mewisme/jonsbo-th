use super::{SensorError, TemperatureProvider};
use std::collections::VecDeque;

/// Scripted provider for tests and `run --mock-temp`.
pub struct MockProvider {
    script: VecDeque<Result<f32, SensorError>>,
    steady: Result<f32, SensorError>,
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
        script: Vec<Result<f32, SensorError>>,
        steady: Result<f32, SensorError>,
    ) -> Self {
        Self {
            script: script.into(),
            steady,
        }
    }
}

impl TemperatureProvider for MockProvider {
    fn name(&self) -> &'static str {
        "Mock"
    }

    fn read_celsius(&mut self) -> Result<f32, SensorError> {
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
        let mut m = MockProvider::scripted(vec![Err(SensorError::DriverMissing)], Ok(50.0));
        assert_eq!(m.read_celsius(), Err(SensorError::DriverMissing));
        assert_eq!(m.read_celsius(), Ok(50.0));
        assert_eq!(m.read_celsius(), Ok(50.0));
    }
}
