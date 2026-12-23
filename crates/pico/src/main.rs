#![no_std]
#![no_main]

use core::ptr::addr_of_mut;
extern crate alloc;

use embedded_alloc::LlffHeap;
#[cfg(not(feature = "embedded-calendar"))]
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{ErrorType, InputPin, OutputPin};
#[cfg(not(feature = "embedded-calendar"))]
use embedded_hal::spi::MODE_0;
#[cfg(not(feature = "embedded-calendar"))]
use embedded_hal_bus::spi::ExclusiveDevice;
#[cfg(not(feature = "embedded-calendar"))]
use embedded_sdmmc::{
    BlockDevice, Mode, RawFile, SdCard, TimeSource, Timestamp, VolumeIdx, VolumeManager,
};
use hal::clocks::Clock;
use hal::fugit::RateExtU32;
#[cfg(not(feature = "embedded-calendar"))]
use hal::gpio::FunctionSpi;
#[cfg(feature = "rtc-clock")]
use hal::i2c::I2C;
use hal::pac;
#[cfg(not(feature = "embedded-calendar"))]
use hal::spi::Spi;
use hal::uart::{DataBits, StopBits, UartConfig, UartPeripheral};
use nineto5_core::u7;
use nineto5_host::syscall::{
    EmbeddedReadService, EmptyCalendarCustomTypeRegistry, GpioService, HostServiceError,
    HostSyscallHandler, HostSyscallHandlerBuilder, PrintService, ReadService, TimeService,
    WritePrintServiceBuilder,
};
use nineto5_host::{HostReturnFrame, SdBlockDevice, SdMemory, SD_BLOCK_SIZE};
use nineto5_lang::{
    Machine, MachineOptions, MachineStatus, Memory, MemoryError, ReturnFrame, ReturnStack,
    ReturnStackArray, SyscallFlow, SyscallHandler,
};
use panic_halt as _;
use rp2040_hal as hal;

#[cfg(feature = "rtc-clock")]
mod clock;

#[cfg(pico_calendar_64)]
use nineto5_lang::Calendar128 as PicoCalendar;
#[cfg(pico_calendar_8k)]
use nineto5_lang::Calendar16k as PicoCalendar;
#[cfg(pico_calendar_512)]
use nineto5_lang::Calendar1k as PicoCalendar;
#[cfg(pico_calendar_128)]
use nineto5_lang::Calendar256 as PicoCalendar;
#[cfg(pico_calendar_1k)]
use nineto5_lang::Calendar2k as PicoCalendar;
#[cfg(pico_calendar_16k)]
use nineto5_lang::Calendar32k as PicoCalendar;
#[cfg(pico_calendar_2k)]
use nineto5_lang::Calendar4k as PicoCalendar;
#[cfg(pico_calendar_256)]
use nineto5_lang::Calendar512 as PicoCalendar;
#[cfg(pico_calendar_4k)]
use nineto5_lang::Calendar8k as PicoCalendar;
#[cfg(pico_calendar_ram8k)]
use nineto5_lang::CalendarRam16k as PicoCalendar;
#[cfg(pico_calendar_ram512)]
use nineto5_lang::CalendarRam1k as PicoCalendar;
#[cfg(pico_calendar_ram128)]
use nineto5_lang::CalendarRam256 as PicoCalendar;
#[cfg(pico_calendar_ram1k)]
use nineto5_lang::CalendarRam2k as PicoCalendar;
#[cfg(pico_calendar_ram16k)]
use nineto5_lang::CalendarRam32k as PicoCalendar;
#[cfg(pico_calendar_ram2k)]
use nineto5_lang::CalendarRam4k as PicoCalendar;
#[cfg(pico_calendar_ram256)]
use nineto5_lang::CalendarRam512 as PicoCalendar;
#[cfg(pico_calendar_ram4k)]
use nineto5_lang::CalendarRam8k as PicoCalendar;

const XOSC_CRYSTAL_HZ: u32 = 12_000_000;
const PICO_RETURN_STACK_CAPACITY: usize = 128;
const HEAP_SIZE: usize = 128 * 1024;
#[cfg(not(feature = "embedded-calendar"))]
const CALENDAR_FILENAME: &str = "CALENDAR.9T5C";
#[cfg(not(feature = "embedded-calendar"))]
#[cfg(not(feature = "embedded-calendar"))]
const PACKAGE_MAGIC: &[u8; 4] = b"9T5C";

#[global_allocator]
static HEAP: LlffHeap = LlffHeap::empty();

#[repr(align(8))]
struct HeapStorage([u8; HEAP_SIZE]);

static mut HEAP_STORAGE: HeapStorage = HeapStorage([0; HEAP_SIZE]);

#[link_section = ".boot2"]
#[used]
pub static BOOT2: [u8; 256] = rp2040_boot2::BOOT_LOADER_W25Q080;

type PicoInputPin =
    hal::gpio::Pin<hal::gpio::DynPinId, hal::gpio::FunctionSioInput, hal::gpio::PullNone>;
type PicoOutputPin =
    hal::gpio::Pin<hal::gpio::DynPinId, hal::gpio::FunctionSioOutput, hal::gpio::PullNone>;

enum PicoGpioPin {
    Reserved,
    Input(PicoInputPin),
    Output(PicoOutputPin),
}

struct PicoGpioService {
    pins: core::cell::RefCell<[PicoGpioPin; 30]>,
}

impl PicoGpioService {
    fn new(pins: [PicoGpioPin; 30]) -> Self {
        Self {
            pins: core::cell::RefCell::new(pins),
        }
    }
}

impl GpioService for PicoGpioService {
    fn get(&self, pin: u7) -> bool {
        self.pins
            .borrow_mut()
            .get_mut(usize::from(pin))
            .is_some_and(|pin| pin.is_high().unwrap_or(false))
    }

    fn set(&self, pin: u7, high: bool) {
        if let Some(pin) = self.pins.borrow_mut().get_mut(usize::from(pin)) {
            pin.set_output(high);
        }
    }

    fn release(&self, pin: u7) {
        if let Some(pin) = self.pins.borrow_mut().get_mut(usize::from(pin)) {
            pin.release();
        }
    }
}

struct PicoTimeService<C> {
    timer: hal::Timer,
    clock: C,
}

trait PicoClockService {
    fn seconds_since_midnight(&self) -> Option<u32>;
}

impl PicoClockService for () {
    fn seconds_since_midnight(&self) -> Option<u32> {
        None
    }
}

#[cfg(feature = "rtc-clock")]
impl<I: embedded_hal::i2c::I2c> PicoClockService for clock::Ds3231Clock<I> {
    fn seconds_since_midnight(&self) -> Option<u32> {
        clock::Ds3231Clock::seconds_since_midnight(self)
    }
}

#[cfg(not(feature = "embedded-calendar"))]
struct CardTime;

/// Presents a `.9t5c` package's complete calendar image to `SdMemory`.
#[cfg(not(feature = "embedded-calendar"))]
struct CalendarFile<D, T>
where
    D: BlockDevice,
    T: TimeSource,
    D::Error: core::fmt::Debug,
{
    volumes: VolumeManager<D, T>,
    file: RawFile,
    length: u32,
    calendar_words: usize,
    image_start: usize,
}

#[cfg(not(feature = "embedded-calendar"))]
impl<D, T> CalendarFile<D, T>
where
    D: BlockDevice,
    T: TimeSource,
    D::Error: core::fmt::Debug,
{
    fn new(volumes: VolumeManager<D, T>, file: RawFile, length: u32) -> Option<Self> {
        let mut this = Self {
            volumes,
            file,
            length,
            calendar_words: PicoCalendar::MEMORY_WORDS,
            image_start: 0,
        };
        if length < 6 {
            return None;
        }
        let mut prefix = [0; 5];
        this.read_at(0, &mut prefix).ok()?;
        if &prefix[..4] != PACKAGE_MAGIC {
            return None;
        }
        let mut legacy = [0; 6];
        this.read_at(0, &mut legacy).ok()?;
        let (calendar_type, image_start) = if matches!(prefix[4], 1 | 5) && legacy[5] <= 2 {
            (legacy[5], 6usize)
        } else {
            let version_len = usize::from(prefix[4]);
            if version_len == 0 {
                return None;
            }
            let calendar_type_offset = 5usize.checked_add(version_len)?;
            let mut kind = [0; 1];
            this.read_at(calendar_type_offset as u32, &mut kind).ok()?;
            (kind[0], calendar_type_offset + 1)
        };
        // The SD startup path uses the configured Pico calendar layout;
        // smaller profiles have different type/label/program boundaries.
        if calendar_type != 0 {
            return None;
        }
        this.image_start = image_start;
        let image_end = image_start.checked_add(this.calendar_words.checked_mul(2)?)?;
        let mut ram_len_bytes = [0; 2];
        this.read_at(image_end as u32, &mut ram_len_bytes).ok()?;
        let ram_len = usize::from(u16::from_le_bytes(ram_len_bytes));
        if ram_len != usize::from(nineto5_core::U14_MAX) + 1 {
            return None;
        }
        let ram_end = image_end.checked_add(2)?.checked_add(ram_len)?;
        let package_end = if length as usize == ram_end {
            ram_end
        } else {
            let mut source_len = [0; 4];
            this.read_at(ram_end as u32, &mut source_len).ok()?;
            let source_len = u32::from_le_bytes(source_len) as usize;
            if source_len == 0 {
                return None;
            }
            ram_end.checked_add(4)?.checked_add(source_len)?
        };
        if package_end != length as usize {
            return None;
        }
        Some(this)
    }

    fn seek(&mut self, offset: u32) -> Result<(), MemoryError> {
        self.volumes
            .file_seek_from_start(self.file, offset)
            .map_err(|_| MemoryError::Unavailable)
    }

    fn read_at(&mut self, offset: u32, output: &mut [u8]) -> Result<(), MemoryError> {
        output.fill(0);
        if offset >= self.length || output.is_empty() {
            return Ok(());
        }
        self.seek(offset)?;
        let mut read = 0;
        let available = (self.length - offset).min(output.len() as u32) as usize;
        while read < available {
            let count = self
                .volumes
                .read(self.file, &mut output[read..available])
                .map_err(|_| MemoryError::Unavailable)?;
            if count == 0 {
                break;
            }
            read += count;
        }
        Ok(())
    }

    fn write_at(&mut self, offset: u32, input: &[u8]) -> Result<(), MemoryError> {
        let end = offset
            .checked_add(input.len() as u32)
            .ok_or_else(|| MemoryError::out_of_range(offset as usize))?;
        let zeros = [0u8; SD_BLOCK_SIZE];
        while self.length < offset {
            let count = (offset - self.length).min(zeros.len() as u32) as usize;
            self.seek(self.length)?;
            self.volumes
                .write(self.file, &zeros[..count])
                .map_err(|_| MemoryError::Unavailable)?;
            self.length += count as u32;
        }
        self.seek(offset)?;
        self.volumes
            .write(self.file, input)
            .map_err(|_| MemoryError::Unavailable)?;
        self.length = self.length.max(end);
        Ok(())
    }

    fn word_location(&self, index: usize) -> WordLocation {
        if index < self.calendar_words {
            return WordLocation::File((self.image_start + index * 2) as u32);
        }
        let ram_word = index - self.calendar_words;
        if ram_word < (usize::from(nineto5_core::U14_MAX) + 1) / 2 {
            return WordLocation::File(
                (self.image_start + self.calendar_words * 2 + 2 + ram_word * 2) as u32,
            );
        }
        WordLocation::Inline(0)
    }

    fn read_logical_block(
        &mut self,
        block: u32,
        output: &mut [u8; SD_BLOCK_SIZE],
    ) -> Result<(), MemoryError> {
        let first_word = block as usize * (SD_BLOCK_SIZE / 2);
        let mut word_offset = 0;
        while word_offset < SD_BLOCK_SIZE / 2 {
            match self.word_location(first_word + word_offset) {
                WordLocation::Inline(word) => {
                    output[word_offset * 2..word_offset * 2 + 2]
                        .copy_from_slice(&word.to_le_bytes());
                    word_offset += 1;
                }
                location @ WordLocation::File(_) => {
                    let start = location.offset();
                    let mut run_words = 1;
                    while word_offset + run_words < SD_BLOCK_SIZE / 2 {
                        let next = self.word_location(first_word + word_offset + run_words);
                        if next.offset() != start + (run_words * 2) as u32 {
                            break;
                        }
                        run_words += 1;
                    }
                    let byte_start = word_offset * 2;
                    let byte_len = run_words * 2;
                    self.read_at(start, &mut output[byte_start..byte_start + byte_len])?;
                    word_offset += run_words;
                }
            }
        }
        Ok(())
    }

    fn write_logical_block(
        &mut self,
        block: u32,
        input: &[u8; SD_BLOCK_SIZE],
    ) -> Result<(), MemoryError> {
        let first_word = block as usize * (SD_BLOCK_SIZE / 2);
        let mut word_offset = 0;
        while word_offset < SD_BLOCK_SIZE / 2 {
            match self.word_location(first_word + word_offset) {
                WordLocation::Inline(_) => word_offset += 1,
                location @ WordLocation::File(_) => {
                    let start = location.offset();
                    let mut run_words = 1;
                    while word_offset + run_words < SD_BLOCK_SIZE / 2 {
                        let next = self.word_location(first_word + word_offset + run_words);
                        if next.offset() != start + (run_words * 2) as u32 {
                            break;
                        }
                        run_words += 1;
                    }
                    let byte_start = word_offset * 2;
                    let byte_len = run_words * 2;
                    self.write_at(start, &input[byte_start..byte_start + byte_len])?;
                    word_offset += run_words;
                }
            }
        }
        Ok(())
    }
}

#[cfg(not(feature = "embedded-calendar"))]
#[derive(Clone, Copy)]
enum WordLocation {
    Inline(u16),
    File(u32),
}

#[cfg(not(feature = "embedded-calendar"))]
impl WordLocation {
    fn offset(self) -> u32 {
        match self {
            Self::File(offset) => offset,
            Self::Inline(_) => 0,
        }
    }
}

#[cfg(feature = "embedded-calendar")]
struct EmbeddedCalendar(&'static [u8]);

#[cfg(feature = "embedded-calendar")]
impl SdBlockDevice for EmbeddedCalendar {
    fn read_block(
        &mut self,
        block: u32,
        bytes: &mut [u8; SD_BLOCK_SIZE],
    ) -> Result<(), MemoryError> {
        let start = (block as usize)
            .checked_mul(SD_BLOCK_SIZE)
            .ok_or_else(|| MemoryError::out_of_range(block as usize))?;
        bytes.fill(0);
        if let Some(source) = self.0.get(start..) {
            let count = source.len().min(bytes.len());
            bytes[..count].copy_from_slice(&source[..count]);
        }
        Ok(())
    }

    fn write_block(
        &mut self,
        _block: u32,
        _bytes: &[u8; SD_BLOCK_SIZE],
    ) -> Result<(), MemoryError> {
        Err(MemoryError::Unavailable)
    }
}

#[cfg(not(feature = "embedded-calendar"))]
impl<D, T> SdBlockDevice for CalendarFile<D, T>
where
    D: BlockDevice,
    T: TimeSource,
    D::Error: core::fmt::Debug,
{
    fn read_block(
        &mut self,
        block: u32,
        bytes: &mut [u8; SD_BLOCK_SIZE],
    ) -> Result<(), MemoryError> {
        self.read_logical_block(block, bytes)
    }

    fn write_block(&mut self, block: u32, bytes: &[u8; SD_BLOCK_SIZE]) -> Result<(), MemoryError> {
        self.write_logical_block(block, bytes)
    }
}

#[cfg(not(feature = "embedded-calendar"))]
#[derive(Clone, Copy)]
struct BusyDelay {
    hz: u32,
}

#[cfg(not(feature = "embedded-calendar"))]
impl DelayNs for BusyDelay {
    fn delay_ns(&mut self, ns: u32) {
        let cycles =
            (u64::from(ns) * u64::from(self.hz) / 1_000_000_000).min(u64::from(u32::MAX)) as u32;
        cortex_m::asm::delay(cycles);
    }
}

#[cfg(not(feature = "embedded-calendar"))]
impl TimeSource for CardTime {
    fn get_timestamp(&self) -> Timestamp {
        Timestamp {
            year_since_1970: 56,
            zero_indexed_month: 0,
            zero_indexed_day: 0,
            hours: 0,
            minutes: 0,
            seconds: 0,
        }
    }
}

impl ErrorType for PicoGpioPin {
    type Error = core::convert::Infallible;
}

impl InputPin for PicoGpioPin {
    fn is_high(&mut self) -> Result<bool, Self::Error> {
        Ok(match self {
            PicoGpioPin::Input(pin) => pin.as_input().is_high().unwrap_or(false),
            PicoGpioPin::Output(pin) => pin.as_input().is_high().unwrap_or(false),
            PicoGpioPin::Reserved => false,
        })
    }

    fn is_low(&mut self) -> Result<bool, Self::Error> {
        self.is_high().map(|high| !high)
    }
}

impl PicoGpioPin {
    fn set_output(&mut self, high: bool) {
        let current = core::mem::replace(self, PicoGpioPin::Reserved);
        *self = match current {
            PicoGpioPin::Reserved => PicoGpioPin::Reserved,
            PicoGpioPin::Output(mut output) => {
                if high {
                    let _ = output.set_high();
                } else {
                    let _ = output.set_low();
                }
                PicoGpioPin::Output(output)
            }
            PicoGpioPin::Input(input) => {
                match input.try_into_function::<hal::gpio::FunctionSioOutput>() {
                    Ok(mut output) => {
                        if high {
                            let _ = output.set_high();
                        } else {
                            let _ = output.set_low();
                        }
                        PicoGpioPin::Output(output)
                    }
                    Err(input) => PicoGpioPin::Input(input),
                }
            }
        };
    }

    fn release(&mut self) {
        let current = core::mem::replace(self, PicoGpioPin::Reserved);
        *self = match current {
            PicoGpioPin::Reserved => PicoGpioPin::Reserved,
            PicoGpioPin::Input(input) => PicoGpioPin::Input(input),
            PicoGpioPin::Output(output) => {
                match output.try_into_function::<hal::gpio::FunctionSioInput>() {
                    Ok(input) => PicoGpioPin::Input(input),
                    Err(output) => PicoGpioPin::Output(output),
                }
            }
        };
    }
}

impl OutputPin for PicoGpioPin {
    fn set_low(&mut self) -> Result<(), Self::Error> {
        self.set_output(false);
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Self::Error> {
        self.set_output(true);
        Ok(())
    }
}

impl<C: PicoClockService> TimeService for PicoTimeService<C> {
    fn monotonic_millis(&self) -> Option<u64> {
        Some(self.timer.get_counter().ticks() / 1_000)
    }

    fn local_seconds_since_midnight(&self) -> Option<u32> {
        self.clock.seconds_since_midnight()
    }

    fn sleep_ms(&self, millis: nineto5_core::u14) {
        // RP2040 runs at the configured 125 MHz system clock.
        cortex_m::asm::delay(u32::from(millis).saturating_mul(125_000));
    }
}

struct PicoSyscallHandler<P: PrintService, R: ReadService, G: GpioService, T: TimeService> {
    language: HostSyscallHandler<P, R, G, T>,
}

impl<P: PrintService, R: ReadService, G: GpioService, T: TimeService>
    PicoSyscallHandler<P, R, G, T>
{
    fn new(print_service: P, read_service: R, gpio: G, time: T) -> Self {
        Self {
            language: HostSyscallHandlerBuilder::default()
                .print_service(print_service)
                .read_service(read_service)
                .gpio_service(gpio)
                .time_service(time)
                .build()
                .expect("Pico syscall handler has all required services"),
        }
    }

    fn dispatch<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default>(
        &self,
        id: nineto5_core::u14,
        argument_count: nineto5_core::u7,
        machine: &mut Machine<M, F, S, HostServiceError>,
    ) -> Result<Option<SyscallFlow>, nineto5_lang::MachineError<HostServiceError>> {
        if let Some(result) = self.dispatch_extra(id, machine)? {
            return Ok(Some(result));
        }
        self.language.dispatch(id, argument_count, machine)
    }

    fn report_error<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default>(
        &self,
        machine: &Machine<M, F, S, HostServiceError>,
    ) where
        for<'a> &'a P: core::fmt::Write,
    {
        let mut output = self.language.print_service();
        let _ = nineto5_lang::report_error(&mut output, machine);
        self.language.print_service().flush();
    }

    fn dispatch_extra<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default>(
        &self,
        _id: nineto5_core::u14,
        _machine: &mut Machine<M, F, S, HostServiceError>,
    ) -> Result<Option<SyscallFlow>, nineto5_lang::MachineError<HostServiceError>> {
        Ok(None)
    }
}

impl<P: PrintService, R: ReadService, G: GpioService, T: TimeService>
    SyscallHandler<HostServiceError>
    for PicoSyscallHandler<P, R, G, T>
{
    fn dispatch<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default>(
        &self,
        id: nineto5_core::u14,
        argument_count: nineto5_core::u7,
        machine: &mut Machine<M, F, S, HostServiceError>,
    ) -> Result<Option<SyscallFlow>, nineto5_lang::MachineError<HostServiceError>> {
        PicoSyscallHandler::dispatch(self, id, argument_count, machine)
    }
}
#[hal::entry]
fn main() -> ! {
    // Initialize the allocator before decoding the embedded package.
    unsafe {
        let heap_start = addr_of_mut!(HEAP_STORAGE.0) as *mut u8 as usize;
        HEAP.init(heap_start, HEAP_SIZE);
    }

    let mut peripherals = pac::Peripherals::take().unwrap();
    let sio = hal::Sio::new(peripherals.SIO);
    let mut watchdog = hal::Watchdog::new(peripherals.WATCHDOG);
    let clocks = hal::clocks::init_clocks_and_plls(
        XOSC_CRYSTAL_HZ,
        peripherals.XOSC,
        peripherals.CLOCKS,
        peripherals.PLL_SYS,
        peripherals.PLL_USB,
        &mut peripherals.RESETS,
        &mut watchdog,
    )
    .unwrap();

    let pins = hal::gpio::Pins::new(
        peripherals.IO_BANK0,
        peripherals.PADS_BANK0,
        sio.gpio_bank0,
        &mut peripherals.RESETS,
    );
    let mut gpio: [PicoGpioPin; 30] = core::array::from_fn(|_| PicoGpioPin::Reserved);
    gpio[2] = PicoGpioPin::Input(pins.gpio2.into_floating_input().into_dyn_pin());
    gpio[3] = PicoGpioPin::Input(pins.gpio3.into_floating_input().into_dyn_pin());
    #[cfg(not(all(feature = "rtc-clock", not(feature = "pimoroni"))))]
    {
        gpio[4] = PicoGpioPin::Input(pins.gpio4.into_floating_input().into_dyn_pin());
        gpio[5] = PicoGpioPin::Input(pins.gpio5.into_floating_input().into_dyn_pin());
    }
    gpio[6] = PicoGpioPin::Input(pins.gpio6.into_floating_input().into_dyn_pin());
    gpio[7] = PicoGpioPin::Input(pins.gpio7.into_floating_input().into_dyn_pin());
    gpio[8] = PicoGpioPin::Input(pins.gpio8.into_floating_input().into_dyn_pin());
    gpio[9] = PicoGpioPin::Input(pins.gpio9.into_floating_input().into_dyn_pin());
    gpio[10] = PicoGpioPin::Input(pins.gpio10.into_floating_input().into_dyn_pin());
    gpio[11] = PicoGpioPin::Input(pins.gpio11.into_floating_input().into_dyn_pin());
    gpio[12] = PicoGpioPin::Input(pins.gpio12.into_floating_input().into_dyn_pin());
    gpio[13] = PicoGpioPin::Input(pins.gpio13.into_floating_input().into_dyn_pin());
    gpio[14] = PicoGpioPin::Input(pins.gpio14.into_floating_input().into_dyn_pin());
    gpio[15] = PicoGpioPin::Input(pins.gpio15.into_floating_input().into_dyn_pin());
    #[cfg(not(all(feature = "rtc-clock", feature = "pimoroni")))]
    {
        gpio[20] = PicoGpioPin::Input(pins.gpio20.into_floating_input().into_dyn_pin());
        gpio[21] = PicoGpioPin::Input(pins.gpio21.into_floating_input().into_dyn_pin());
    }
    gpio[22] = PicoGpioPin::Input(pins.gpio22.into_floating_input().into_dyn_pin());
    gpio[23] = PicoGpioPin::Input(pins.gpio23.into_floating_input().into_dyn_pin());
    gpio[24] = PicoGpioPin::Input(pins.gpio24.into_floating_input().into_dyn_pin());
    gpio[25] = PicoGpioPin::Input(pins.gpio25.into_floating_input().into_dyn_pin());
    gpio[26] = PicoGpioPin::Input(pins.gpio26.into_floating_input().into_dyn_pin());
    gpio[27] = PicoGpioPin::Input(pins.gpio27.into_floating_input().into_dyn_pin());
    gpio[28] = PicoGpioPin::Input(pins.gpio28.into_floating_input().into_dyn_pin());
    gpio[29] = PicoGpioPin::Input(pins.gpio29.into_floating_input().into_dyn_pin());
    let gpio_service = PicoGpioService::new(gpio);
    let uart_pins = (pins.gpio0.into_function(), pins.gpio1.into_function());
    let uart = UartPeripheral::new(peripherals.UART0, uart_pins, &mut peripherals.RESETS)
        .enable(
            UartConfig::new(115_200.Hz(), DataBits::Eight, None, StopBits::One),
            clocks.peripheral_clock.freq(),
        )
        .unwrap();

    let timer = hal::Timer::new(peripherals.TIMER, &mut peripherals.RESETS, &clocks);
    #[cfg(all(feature = "rtc-clock", feature = "pimoroni"))]
    let clock = {
        // The Pimoroni Pico Explorer Base's labeled I2C terminal uses GP20/GP21.
        let i2c = I2C::i2c0(
            peripherals.I2C0,
            pins.gpio20
                .into_function()
                .into_pull_type::<hal::gpio::PullUp>(),
            pins.gpio21
                .into_function()
                .into_pull_type::<hal::gpio::PullUp>(),
            100.kHz(),
            &mut peripherals.RESETS,
            clocks.peripheral_clock.freq(),
        );
        let clock = clock::Ds3231Clock::new(i2c);
        let rtc_startup = clock.ensure_valid();
        (clock, rtc_startup)
    };
    #[cfg(all(feature = "rtc-clock", not(feature = "pimoroni")))]
    let clock = {
        // Use the common Pico I2C0 pair GP4 (SDA) and GP5 (SCL).
        let i2c = I2C::i2c0(
            peripherals.I2C0,
            pins.gpio4
                .into_function()
                .into_pull_type::<hal::gpio::PullUp>(),
            pins.gpio5
                .into_function()
                .into_pull_type::<hal::gpio::PullUp>(),
            100.kHz(),
            &mut peripherals.RESETS,
            clocks.peripheral_clock.freq(),
        );
        let clock = clock::Ds3231Clock::new(i2c);
        let rtc_startup = clock.ensure_valid();
        (clock, rtc_startup)
    };
    #[cfg(not(feature = "rtc-clock"))]
    let clock = ();
    let (uart_reader, mut uart_writer) = uart.split();
    #[cfg(feature = "rtc-clock")]
    let (clock, rtc_startup) = clock;
    #[cfg(feature = "rtc-clock")]
    {
        use core::fmt::Write as _;
        #[cfg(feature = "pimoroni")]
        let _ = writeln!(&mut uart_writer, "RTC bus: I2C0 GP20 SDA, GP21 SCL");
        #[cfg(not(feature = "pimoroni"))]
        let _ = writeln!(&mut uart_writer, "RTC bus: I2C0 GP4 SDA, GP5 SCL");
        match rtc_startup {
            clock::RtcStartupStatus::AlreadyValid => {
                let _ = writeln!(&mut uart_writer, "RTC: time is valid");
            }
            clock::RtcStartupStatus::Initialized => {
                let _ = writeln!(
                    &mut uart_writer,
                    "RTC: initialized to 2000-01-01 17:00:00 UTC"
                );
            }
            clock::RtcStartupStatus::Failed(stage, Some(kind)) => {
                let _ = writeln!(
                    &mut uart_writer,
                    "RTC: initialization failed while {stage}: {kind:?}"
                );
                let (addresses, count) = clock.scan_i2c_addresses();
                if count == 0 {
                    let _ = writeln!(&mut uart_writer, "I2C scan: no devices found");
                } else {
                    let _ = write!(&mut uart_writer, "I2C scan:");
                    for address in &addresses[..count] {
                        let _ = write!(&mut uart_writer, " 0x{address:02x}");
                    }
                    let _ = writeln!(&mut uart_writer);
                }
            }
            clock::RtcStartupStatus::Failed(stage, None) => {
                let _ = writeln!(&mut uart_writer, "RTC: initialization failed while {stage}");
            }
        }
    }
    let print_service = WritePrintServiceBuilder::default()
        .writer(uart_writer)
        .custom_type_registry(EmptyCalendarCustomTypeRegistry)
        .build()
        .expect("UART output is configured");
    let read_service = EmbeddedReadService::new(uart_reader);
    let handler = PicoSyscallHandler::new(
        print_service,
        read_service,
        gpio_service,
        PicoTimeService { timer, clock },
    );
    let mut calendar = PicoCalendar::new();

    #[cfg(feature = "embedded-calendar")]
    {
        static EMBEDDED_IMAGE: &[u8] =
            include_bytes!(concat!(env!("OUT_DIR"), "/embedded-calendar.bin"));
        let memory = SdMemory::<
            _,
            { PicoCalendar::TYPES_CAPACITY },
            { PicoCalendar::LABELS_CAPACITY },
            { PicoCalendar::PROGRAM_WORD_CAPACITY },
        >::new(EmbeddedCalendar(EMBEDDED_IMAGE), 0)
        .unwrap();
        memory.copy_to_calendar(&mut calendar).unwrap();
    }
    #[cfg(not(feature = "embedded-calendar"))]
    {
        // SD card wiring on SPI0: GP16=MISO, GP17=CS, GP18=SCK, GP19=MOSI.
        let sd_miso = pins.gpio16.into_function::<FunctionSpi>();
        let sd_cs = pins.gpio17.into_push_pull_output();
        let sd_sclk = pins.gpio18.into_function::<FunctionSpi>();
        let sd_mosi = pins.gpio19.into_function::<FunctionSpi>();
        let sd_spi = Spi::<_, _, _, 8>::new(peripherals.SPI0, (sd_mosi, sd_miso, sd_sclk)).init(
            &mut peripherals.RESETS,
            clocks.peripheral_clock.freq(),
            400_000.Hz(),
            MODE_0,
        );
        let delay = BusyDelay {
            hz: clocks.system_clock.freq().to_Hz(),
        };
        let spi_device = ExclusiveDevice::new(sd_spi, sd_cs, delay).unwrap();
        let sd_card = SdCard::new(spi_device, delay);
        let mut volumes = VolumeManager::new(sd_card, CardTime);
        let volume = volumes.open_raw_volume(VolumeIdx(0)).unwrap();
        let root = volumes.open_root_dir(volume).unwrap();
        let file = volumes
            .open_file_in_dir(root, CALENDAR_FILENAME, Mode::ReadOnly)
            .unwrap();
        let file_size = volumes.file_length(file).unwrap();
        let calendar_file = CalendarFile::new(volumes, file, file_size).unwrap();
        let memory = SdMemory::<
            _,
            { PicoCalendar::TYPES_CAPACITY },
            { PicoCalendar::LABELS_CAPACITY },
            { PicoCalendar::PROGRAM_WORD_CAPACITY },
        >::new(calendar_file, 0)
        .unwrap();

        // SdMemory is only used here as the startup image loader; runtime reads
        // and writes use the calendar owned by the Machine.
        memory.copy_to_calendar(&mut calendar).unwrap();
    }

    let mut machine = Machine::<
        _,
        HostReturnFrame,
        ReturnStackArray<HostReturnFrame, PICO_RETURN_STACK_CAPACITY>,
        HostServiceError,
    >::from_bytecode_calendar_with_return_frame(calendar, MachineOptions);
    machine.start();

    loop {
        machine.run();
        match machine.status {
            MachineStatus::DispatchRequired(id) => {
                let count = machine.pop_syscall_argument_count()?;
                let result = handler.dispatch(id, count, &mut machine);
                let _ = machine.complete_pending_syscall(id, result);
            }
            MachineStatus::TaskRootReturnRequired => {
                let _ = machine.complete_task_root_return(false);
            }
            MachineStatus::WaitingForInput => machine.resume(),
            MachineStatus::Running => {}
            MachineStatus::Error(_) => {
                handler.report_error(&machine);
                loop {
                    cortex_m::asm::wfi();
                }
            }
            MachineStatus::Paused | MachineStatus::Halted => loop {
                cortex_m::asm::wfi();
            },
        }
    }
}
