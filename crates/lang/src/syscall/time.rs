//! Host-provided clock and delay services for time-related syscalls.

use nineto5_core::U14;

/// Clock and delay operations used by the `sleep`, `time`, and `millis`
/// builtins.
pub trait TimeService {
    /// Wait for the requested number of milliseconds.
    fn sleep_ms(&self, _millis: U14) {}

    /// UTC seconds since midnight, or `None` when no wall clock is available.
    fn utc_seconds_since_midnight(&self) -> Option<u32> {
        None
    }

    /// Monotonic milliseconds from an unspecified origin, or `None` when
    /// unavailable.
    fn monotonic_millis(&self) -> Option<u64> {
        None
    }
}

/// Standard host time service. With `std` enabled it provides wall clock,
/// monotonic time, and sleeping. Hosts that need platform-specific behavior
/// should supply their own [`TimeService`] implementation.
#[derive(Debug, Default, Clone, Copy)]
pub struct StdTimeService;

impl TimeService for StdTimeService {
    fn sleep_ms(&self, millis: U14) {
        #[cfg(feature = "std")]
        std::thread::sleep(std::time::Duration::from_millis(u64::from(millis)));
        #[cfg(not(feature = "std"))]
        let _ = millis;
    }

    fn utc_seconds_since_midnight(&self) -> Option<u32> {
        #[cfg(feature = "std")]
        {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|duration| (duration.as_secs() % 86_400) as u32)
        }
        #[cfg(not(feature = "std"))]
        {
            None
        }
    }

    fn monotonic_millis(&self) -> Option<u64> {
        #[cfg(feature = "std")]
        {
            static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            Some(
                ORIGIN
                    .get_or_init(std::time::Instant::now)
                    .elapsed()
                    .as_millis() as u64,
            )
        }
        #[cfg(not(feature = "std"))]
        {
            None
        }
    }
}

/// Time service with no clock or delay support.
#[derive(Debug, Default, Clone, Copy)]
pub struct NullTimeService;

impl TimeService for NullTimeService {}

/// Default time service selected by the crate's `std` feature.
#[cfg(feature = "std")]
pub type DefaultTimeService = StdTimeService;
/// Default time service selected when the crate is built without `std`.
#[cfg(not(feature = "std"))]
pub type DefaultTimeService = NullTimeService;
