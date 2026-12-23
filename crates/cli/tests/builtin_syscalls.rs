use nineto5_host::syscall::{
    BcdType, HostSyscallHandlerBuilder, NullGpioService, NullPrintService, NullReadService,
    Syscall, TimeService,
};
use nineto5_host::HostMachine;
use nineto5_lang::{
    Calendar32k, CalendarRecordType, CalendarTypeDescriptor, ExecutionError, MachineError,
    MachineOptions, ReturnFrame, Stack, SyscallFlow,
};

fn host_calendar() -> Calendar32k {
    let mut calendar = Calendar32k::new();
    for (index, descriptor) in nineto5_host::types::BUILTIN_TYPES.into_iter().enumerate() {
        calendar.rom.set_type(index, descriptor).unwrap();
    }
    calendar
}

struct FixedClock(Option<u32>);

impl TimeService for FixedClock {
    fn local_seconds_since_midnight(&self) -> Option<u32> {
        self.0
    }
}

struct FixedMillis(Option<u64>);

impl TimeService for FixedMillis {
    fn monotonic_millis(&self) -> Option<u64> {
        self.0
    }
}

#[test]
fn datatype_shelves_the_data_pointer_type() {
    let mut machine =
        HostMachine::from_bytecode_calendar_with_return_frame(host_calendar(), MachineOptions);
    machine
        .frame
        .set_data_pointer_type(CalendarTypeDescriptor::U14);
    let handler = HostSyscallHandlerBuilder::default()
        .print_service(NullPrintService)
        .read_service(NullReadService)
        .gpio_service(NullGpioService)
        .time_service(nineto5_host::syscall::StdTimeService)
        .build()
        .unwrap();

    assert_eq!(
        handler
            .dispatch(Syscall::DataType.id(), 0, &mut machine)
            .unwrap(),
        Some(SyscallFlow::Advance)
    );
    assert_eq!(
        Stack::pop_value::<nineto5_lang::types::TypeType>(&mut machine)
            .unwrap()
            .value,
        5
    );
}

#[test]
fn millis_returns_low_then_high_and_wraps_at_28_bits() {
    for (millis, high, low) in [
        (0, 0, 0),
        (0x1234567, 0x48d, 0x567),
        ((1 << 28) + 0x4001, 1, 1),
    ] {
        let mut machine = HostMachine::from_bytecode_calendar_with_return_frame(
            host_calendar(),
            MachineOptions,
        );
        let handler = HostSyscallHandlerBuilder::default()
            .print_service(NullPrintService)
            .read_service(NullReadService)
            .gpio_service(NullGpioService)
            .time_service(FixedMillis(Some(millis)))
            .build()
            .unwrap();
        assert_eq!(
            handler
                .dispatch(Syscall::Millis.id(), 0, &mut machine)
                .unwrap(),
            Some(SyscallFlow::Advance)
        );
        assert_eq!(
            Stack::pop_primitive::<nineto5_lang::types::U14>(&mut machine).unwrap(),
            low as nineto5_core::u14
        );
        assert_eq!(
            Stack::pop_primitive::<nineto5_lang::types::U14>(&mut machine).unwrap(),
            high as nineto5_core::u14
        );
    }

    let mut machine =
        HostMachine::from_bytecode_calendar_with_return_frame(host_calendar(), MachineOptions);
    let handler = HostSyscallHandlerBuilder::default()
        .print_service(NullPrintService)
        .read_service(NullReadService)
        .gpio_service(NullGpioService)
        .time_service(FixedMillis(None))
        .build()
        .unwrap();
    assert!(matches!(
        handler.dispatch(Syscall::Millis.id(), 0, &mut machine),
        Err(MachineError::Execution(ExecutionError::Syscall { .. }))
    ));
}

#[test]
fn time_pushes_bcd_record_with_second_minute_hour_fields() {
    let mut calendar = host_calendar();
    calendar
        .rom
        .set_type(
            9,
            CalendarTypeDescriptor::Record(CalendarRecordType::Custom(1), 3).with_indices(9, 9),
        )
        .unwrap();
    let mut machine =
        HostMachine::from_bytecode_calendar_with_return_frame(calendar, MachineOptions);
    let handler = HostSyscallHandlerBuilder::default()
        .print_service(NullPrintService)
        .read_service(NullReadService)
        .gpio_service(NullGpioService)
        .time_service(FixedClock(Some(23 * 3600 + 45 * 60 + 59)))
        .build()
        .unwrap();
    assert_eq!(
        handler
            .dispatch(Syscall::Time.id(), 0, &mut machine)
            .unwrap(),
        Some(SyscallFlow::Advance)
    );
    let bcd = machine.peek_value::<BcdType>().unwrap();
    assert_eq!([bcd.second, bcd.minute, bcd.hour], [0x59, 0x45, 0x23]);

    let unavailable = HostSyscallHandlerBuilder::default()
        .print_service(NullPrintService)
        .read_service(NullReadService)
        .gpio_service(NullGpioService)
        .time_service(FixedClock(None))
        .build()
        .unwrap();
    assert!(matches!(
        unavailable.dispatch(Syscall::Time.id(), 0, &mut machine),
        Err(MachineError::Execution(ExecutionError::Syscall { .. }))
    ));
}
