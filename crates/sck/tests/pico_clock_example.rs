use std::cell::RefCell;
use std::rc::Rc;

use nineto5_lang::{
    GpioService, Machine, MachineError, MachineOptions, MachineStatus, NullIoService,
    SyscallContext, SyscallFlow, UnknownSyscallHandler,
};

struct Clock(u32);
impl UnknownSyscallHandler for Clock {
    fn dispatch_unknown(
        &self,
        _: u16,
        _: &mut dyn SyscallContext,
    ) -> Result<Option<SyscallFlow>, MachineError> {
        Ok(None)
    }
    fn sleep_ms(&self, _: u16) {}
    fn utc_seconds_since_midnight(&self) -> Option<u32> {
        Some(self.0)
    }
}

#[derive(Default)]
struct Display {
    pins: [bool; 13],
    enabled: Vec<(u8, u8)>,
}
struct Gpio(Rc<RefCell<Display>>);
impl GpioService for Gpio {
    fn get(&self, pin: u8) -> bool {
        self.0.borrow().pins[pin as usize]
    }
    fn set(&self, pin: u8, high: bool) {
        let mut display = self.0.borrow_mut();
        if (2..=8).contains(&pin) {
            assert!(
                !display.pins[9..13].iter().any(|value| *value),
                "segment changed while a digit was enabled"
            );
        }
        display.pins[pin as usize] = high;
        if (9..=12).contains(&pin) && high {
            assert_eq!(
                display.pins[9..13].iter().filter(|value| **value).count(),
                1
            );
            let pattern = (2..=8).fold(0, |mask, segment| {
                mask | (u8::from(display.pins[segment]) << (segment - 2))
            });
            display.enabled.push((pin, pattern));
        }
    }
}

#[test]
fn pico_clock_displays_bcd_hours_and_minutes_without_ghosting() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../public/examples/pico-seven-segment-clock.9t5");
    let package = nineto5_sck::compile_path(&path).unwrap();
    for (seconds, expected) in [
        (0, [63, 63, 63, 63]),
        (23 * 3600 + 45 * 60 + 59, [91, 79, 102, 109]),
    ] {
        let display = Rc::new(RefCell::new(Display::default()));
        let mut machine = Machine::from_bytecode_calendar_with_services_gpio(
            package.clone(),
            MachineOptions,
            Clock(seconds),
            NullIoService,
            Gpio(display.clone()),
        );
        machine.run_bounded(3000);
        assert_eq!(machine.status, MachineStatus::Running);
        let display = display.borrow();
        assert!(
            display.enabled.len() >= 4,
            "display did not complete one frame"
        );
        assert_eq!(
            &display.enabled[..4],
            &[
                (9, expected[0]),
                (10, expected[1]),
                (11, expected[2]),
                (12, expected[3])
            ]
        );
    }
}
