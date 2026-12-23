use std::cell::RefCell;
use std::rc::Rc;

use nineto5_host::syscall::{
    GpioService, HostSyscallHandlerBuilder, NullPrintService, NullReadService, TimeService,
};
use nineto5_host::HostMachine;
use nineto5_lang::{MachineOptions, MachineStatus, ReturnFrame};

struct Clock(u32);
impl TimeService for Clock {
    fn local_seconds_since_midnight(&self) -> Option<u32> {
        Some(self.0)
    }
}

#[derive(Default)]
struct Display {
    pins: [bool; 30],
    bit_count: u8,
    byte: u8,
    frame: Option<Vec<u8>>,
    frames: Vec<Vec<u8>>,
}

struct Gpio(Rc<RefCell<Display>>);
impl GpioService for Gpio {
    fn get(&self, pin: u8) -> bool {
        self.0.borrow().pins[pin as usize]
    }

    fn set(&self, pin: u8, high: bool) {
        let mut display = self.0.borrow_mut();
        let previous_clock = display.pins[3];
        let previous_data = display.pins[4];
        display.pins[pin as usize] = high;

        if pin == 4 && display.pins[3] {
            if previous_data && !high && display.frame.is_none() {
                display.frame = Some(Vec::new());
                display.bit_count = 0;
                display.byte = 0;
            } else if !previous_data && high {
                if let Some(frame) = display.frame.take() {
                    display.frames.push(frame);
                }
            }
        }

        if pin == 3 && !previous_clock && high && display.frame.is_some() {
            if display.bit_count < 8 {
                if display.pins[4] {
                    display.byte |= 1 << display.bit_count;
                }
                display.bit_count += 1;
                if display.bit_count == 8 {
                    let byte = display.byte;
                    display.frame.as_mut().unwrap().push(byte);
                    display.byte = 0;
                }
            } else {
                // The ninth pulse is the display's acknowledge bit.
                display.bit_count = 0;
            }
        }
    }

    fn release(&self, pin: u8) {
        // The pull-up raises a released line. Process that edge too, since
        // releasing DIO while CLK is high ends a TM1637 frame.
        self.set(pin, true);
    }
}

#[test]
fn pico_time_sends_bcd_hours_and_minutes_to_tm1637() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("public/examples/pico-time.9t5");
    let home = root.as_path();
    let package = nineto5_sck::compile_packer_with_setup(
        nineto5_sck::packer_from_path_with_home(&path, Some(home)).unwrap(),
        &nineto5_host::compiler::compile_options(),
        |compiler| {
            nineto5_host::compiler::configure_compiler(compiler)?;
            Ok(())
        },
    )
    .unwrap();
    for (seconds, expected_digits) in [
        (0, [63, 63, 63, 63]),
        (23 * 3600 + 45 * 60 + 59, [91, 79, 102, 109]),
    ] {
        let display = Rc::new(RefCell::new(Display::default()));
        let mut machine =
            HostMachine::from_bytecode_calendar_with_return_frame(package.clone(), MachineOptions);
        let handler = HostSyscallHandlerBuilder::default()
            .print_service(NullPrintService)
            .read_service(NullReadService)
            .gpio_service(Gpio(display.clone()))
            .time_service(Clock(seconds))
            .build()
            .unwrap();
        let target_steps = machine.steps + 5000;
        while machine.steps < target_steps {
            match machine.status {
                MachineStatus::Running => machine.step(),
                MachineStatus::DispatchRequired(id) => {
                    let count = machine.pop_syscall_argument_count().unwrap();
                    let result = handler.dispatch(id, count, &mut machine);
                    machine.complete_pending_syscall(id, result).unwrap();
                }
                MachineStatus::TaskRootReturnRequired => {
                    machine.complete_task_root_return(false).unwrap();
                }
                _ => break,
            }
        }

        let display = display.borrow();
        let expected_data = vec![
            0xc0,
            expected_digits[0],
            expected_digits[1] | 0x80,
            expected_digits[2],
            expected_digits[3],
        ];
        assert!(
            display.frames.len() >= 3,
            "display did not complete a frame: status {:?}, steps {}, pc {}, source {:?}",
            machine.status,
            machine.steps,
            machine.frame.instruction_pointer(),
            package
                .source_map
                .days
                .values()
                .flat_map(|day| &day.slots)
                .find(|slot| slot.instruction == machine.frame.instruction_pointer())
                .map(|slot| &slot.source.raw),
        );
        assert_eq!(display.frames[0], [0x40]);
        assert_eq!(display.frames[1], expected_data);
        assert_eq!(display.frames[2], [0x8f]);
    }
}
