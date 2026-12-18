//! Host-provided clock and delay services for time-related syscalls.

use nineto5_core::u14;

/// Clock and delay operations used by the `sleep`, `time`, and `millis`
/// builtins.
pub trait TimeService {
    /// Wait for the requested number of milliseconds.
    fn sleep_ms(&self, _millis: u14) {}

    /// Local wall-clock seconds since midnight, or `None` when unavailable.
    fn local_seconds_since_midnight(&self) -> Option<u32> {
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
    fn sleep_ms(&self, millis: u14) {
        #[cfg(feature = "std")]
        std::thread::sleep(std::time::Duration::from_millis(u64::from(millis)));
        #[cfg(not(feature = "std"))]
        let _ = millis;
    }

    fn local_seconds_since_midnight(&self) -> Option<u32> {
        #[cfg(feature = "std")]
        {
            let timestamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|duration| duration.as_secs())?;
            #[cfg(unix)]
            {
                let timestamp = libc::time_t::try_from(timestamp).ok()?;
                let mut local = core::mem::MaybeUninit::<libc::tm>::uninit();
                // SAFETY: localtime_r initializes `local` when it returns non-null.
                let result = unsafe { libc::localtime_r(&timestamp, local.as_mut_ptr()) };
                if result.is_null() {
                    return None;
                }
                // SAFETY: checked the non-null return from localtime_r above.
                let local = unsafe { local.assume_init() };
                Some((local.tm_hour * 3600 + local.tm_min * 60 + local.tm_sec) as u32)
            }
            #[cfg(windows)]
            {
                let timestamp = libc::time_t::try_from(timestamp).ok()?;
                let mut local = core::mem::MaybeUninit::<libc::tm>::uninit();
                // SAFETY: localtime_s initializes `local` when it returns zero.
                if unsafe { libc::localtime_s(local.as_mut_ptr(), &timestamp) } != 0 {
                    return None;
                }
                // SAFETY: checked the success return from localtime_s above.
                let local = unsafe { local.assume_init() };
                Some((local.tm_hour * 3600 + local.tm_min * 60 + local.tm_sec) as u32)
            }
            #[cfg(not(any(unix, windows)))]
            {
                Some((timestamp % 86_400) as u32)
            }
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
