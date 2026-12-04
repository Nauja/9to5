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
use hal::i2c::I2C;
use hal::pac;
#[cfg(not(feature = "embedded-calendar"))]
use hal::spi::Spi;
use hal::uart::{DataBits, StopBits, UartConfig, UartPeripheral};
#[cfg(not(feature = "embedded-calendar"))]
use nineto5_lang::SD_BLOCK_SIZE;
use nineto5_lang::{
    EmbeddedReadService, GpioService, HalGpioService, Machine, MachineOptions, MachineStatus,
    Memory, MemoryError, PrintService, ReadService, SdBlockDevice, SdMemory, SyscallFlow,
    SyscallHandler, SyscallHandlerBuilder, TimeService, WritePrintServiceBuilder,
};
use panic_halt as _;
use rp2040_hal as hal;

#[cfg(feature = "rtc-clock")]
mod clock;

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
#[cfg(pico_calendar_ram2k)]
use nineto5_lang::CalendarRam4k as PicoCalendar;
#[cfg(pico_calendar_ram256)]
use nineto5_lang::CalendarRam512 as PicoCalendar;
#[cfg(pico_calendar_ram4k)]
use nineto5_lang::CalendarRam8k as PicoCalendar;
#[cfg(pico_calendar_rom128)]
use nineto5_lang::CalendarRom128 as PicoCalendar;
#[cfg(pico_calendar_rom16k)]
use nineto5_lang::CalendarRom16k as PicoCalendar;
#[cfg(pico_calendar_rom1k)]
use nineto5_lang::CalendarRom1k as PicoCalendar;
#[cfg(pico_calendar_rom256)]
use nineto5_lang::CalendarRom256 as PicoCalendar;
#[cfg(pico_calendar_rom2k)]
use nineto5_lang::CalendarRom2k as PicoCalendar;
#[cfg(pico_calendar_rom4k)]
use nineto5_lang::CalendarRom4k as PicoCalendar;
#[cfg(pico_calendar_rom512)]
use nineto5_lang::CalendarRom512 as PicoCalendar;
#[cfg(pico_calendar_rom8k)]
use nineto5_lang::CalendarRom8k as PicoCalendar;

const XOSC_CRYSTAL_HZ: u32 = 12_000_000;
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

#[cfg(feature = "rtc-clock")]
struct PicoUnknown<C> {
    timer: hal::Timer,
    clock: C,
}

#[cfg(not(feature = "rtc-clock"))]
struct PicoUnknown {
    timer: hal::Timer,
}

#[cfg(feature = "rtc-clock")]
trait PicoClockService {
    fn utc_seconds_since_midnight(&self) -> Option<u32>;
}

#[cfg(feature = "rtc-clock")]
impl<I: embedded_hal::i2c::I2c> PicoClockService for clock::Ds3231Clock<I> {
    fn utc_seconds_since_midnight(&self) -> Option<u32> {
        clock::Ds3231Clock::utc_seconds_since_midnight(self)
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
            .ok_or(MemoryError::OutOfRange)?;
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
        bytes: &mut [u8; nineto5_lang::SD_BLOCK_SIZE],
    ) -> Result<(), MemoryError> {
        let start = (block as usize)
            .checked_mul(nineto5_lang::SD_BLOCK_SIZE)
            .ok_or(MemoryError::OutOfRange)?;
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
        _bytes: &[u8; nineto5_lang::SD_BLOCK_SIZE],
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

#[cfg(feature = "rtc-clock")]
impl<C: PicoClockService> UnknownSyscallHandler for PicoUnknown<C> {
    fn monotonic_millis(&self) -> Option<u64> {
        Some(self.timer.get_counter().ticks() / 1_000)
    }
    #[cfg(feature = "rtc-clock")]
    fn utc_seconds_since_midnight(&self) -> Option<u32> {
        self.clock.utc_seconds_since_midnight()
    }
    fn sleep_ms(&self, millis: nineto5_core::U14) {
        // RP2040 runs at the configured 125 MHz system clock.
        cortex_m::asm::delay(u32::from(millis).saturating_mul(125_000));
    }

    fn dispatch_unknown(
        &self,
        _id: nineto5_core::U14,
        _context: &mut dyn nineto5_lang::SyscallContext,
    ) -> Result<Option<nineto5_lang::SyscallFlow>, nineto5_lang::MachineError> {
        Ok(None)
    }
}

#[cfg(not(feature = "rtc-clock"))]
impl UnknownSyscallHandler for PicoUnknown {
    fn monotonic_millis(&self) -> Option<u64> {
        Some(self.timer.get_counter().ticks() / 1_000)
    }
    fn sleep_ms(&self, millis: nineto5_core::U14) {
        cortex_m::asm::delay(u32::from(millis).saturating_mul(125_000));
    }
}

struct PicoSyscallHandler<P: PrintService, R: ReadService, G: GpioService> {
    language: SyscallHandler<P, R, G, PicoTimeService>,
}

impl<P: PrintService, R: ReadService, G: GpioService> PicoSyscallHandler<P, R, G> {
    fn new(print_service: P, read_service: R, gpio: G, time: PicoTimeService) -> Self {
        Self {
            language: SyscallHandlerBuilder::default()
                .print_service(print_service)
                .read_service(read_service)
                .gpio_service(gpio)
                .time_service(time)
                .build()
                .expect("Pico syscall handler has all required services"),
        }
    }

    fn dispatch<M: Memory>(
        &self,
        id: nineto5_core::U14,
        machine: &mut Machine<M>,
    ) -> Result<Option<SyscallFlow>, nineto5_lang::MachineError> {
        if let Some(result) = self.dispatch_extra(id, machine)? {
            return Ok(Some(result));
        }
        self.language.dispatch(id, machine)
    }

    fn report_error<M: Memory>(&self, machine: &Machine<M>)
    where
        for<'a> &'a P: core::fmt::Write,
    {
        let mut output = self.language.print_service();
        let _ = nineto5_lang::report_error(&mut output, machine);
        self.language.print_service().flush();
    }

    fn dispatch_extra<M: Memory>(
        &self,
        _id: nineto5_core::U14,
        _machine: &mut Machine<M>,
    ) -> Result<Option<SyscallFlow>, nineto5_lang::MachineError> {
        Ok(None)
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
    gpio[4] = PicoGpioPin::Input(pins.gpio4.into_floating_input().into_dyn_pin());
    gpio[5] = PicoGpioPin::Input(pins.gpio5.into_floating_input().into_dyn_pin());
    gpio[6] = PicoGpioPin::Input(pins.gpio6.into_floating_input().into_dyn_pin());
    gpio[7] = PicoGpioPin::Input(pins.gpio7.into_floating_input().into_dyn_pin());
    gpio[8] = PicoGpioPin::Input(pins.gpio8.into_floating_input().into_dyn_pin());
    gpio[9] = PicoGpioPin::Input(pins.gpio9.into_floating_input().into_dyn_pin());
    gpio[10] = PicoGpioPin::Input(pins.gpio10.into_floating_input().into_dyn_pin());
    gpio[11] = PicoGpioPin::Input(pins.gpio11.into_floating_input().into_dyn_pin());
    gpio[12] = PicoGpioPin::Input(pins.gpio12.into_floating_input().into_dyn_pin());
    gpio[13] = PicoGpioPin::Input(pins.gpio13.into_floating_input().into_dyn_pin());
    #[cfg(not(feature = "rtc-clock"))]
    {
        gpio[14] = PicoGpioPin::Input(pins.gpio14.into_floating_input().into_dyn_pin());
        gpio[15] = PicoGpioPin::Input(pins.gpio15.into_floating_input().into_dyn_pin());
    }
    gpio[20] = PicoGpioPin::Input(pins.gpio20.into_floating_input().into_dyn_pin());
    gpio[21] = PicoGpioPin::Input(pins.gpio21.into_floating_input().into_dyn_pin());
    gpio[22] = PicoGpioPin::Input(pins.gpio22.into_floating_input().into_dyn_pin());
    gpio[23] = PicoGpioPin::Input(pins.gpio23.into_floating_input().into_dyn_pin());
    gpio[24] = PicoGpioPin::Input(pins.gpio24.into_floating_input().into_dyn_pin());
    gpio[25] = PicoGpioPin::Input(pins.gpio25.into_floating_input().into_dyn_pin());
    gpio[26] = PicoGpioPin::Input(pins.gpio26.into_floating_input().into_dyn_pin());
    gpio[27] = PicoGpioPin::Input(pins.gpio27.into_floating_input().into_dyn_pin());
    gpio[28] = PicoGpioPin::Input(pins.gpio28.into_floating_input().into_dyn_pin());
    gpio[29] = PicoGpioPin::Input(pins.gpio29.into_floating_input().into_dyn_pin());
    let gpio_service = HalGpioService::new(gpio);
    let uart_pins = (pins.gpio0.into_function(), pins.gpio1.into_function());
    let uart = UartPeripheral::new(peripherals.UART0, uart_pins, &mut peripherals.RESETS)
        .enable(
            UartConfig::new(115_200.Hz(), DataBits::Eight, None, StopBits::One),
            clocks.peripheral_clock.freq(),
        )
        .unwrap();

    let timer = hal::Timer::new(peripherals.TIMER, &mut peripherals.RESETS, &clocks);
    #[cfg(feature = "rtc-clock")]
    let clock = {
        // DS3231-compatible modules commonly expose SDA on GP14 and SCL on GP15.
        let i2c = I2C::i2c1(
            peripherals.I2C1,
            pins.gpio14.into_function(),
            pins.gpio15.into_function(),
            100.kHz(),
            &mut peripherals.RESETS,
            clocks.peripheral_clock.freq(),
        );
        clock::Ds3231Clock::new(i2c)
    };
    let (uart_reader, uart_writer) = uart.split();
    let print_service = WritePrintServiceBuilder::default()
        .writer(uart_writer)
        .build()
        .expect("UART output is configured");
    let read_service = EmbeddedReadService::new(uart_reader);
    let handler = PicoSyscallHandler::new(
        print_service,
        read_service,
        gpio_service,
        PicoTimeService {
            timer,
            #[cfg(feature = "rtc-clock")]
            clock,
        },
    );
    let mut machine = Machine::<PicoCalendar>::new_empty(MachineOptions);

    #[cfg(feature = "embedded-calendar")]
    {
        static EMBEDDED_IMAGE: &[u8] =
            include_bytes!(concat!(env!("OUT_DIR"), "/embedded-calendar.bin"));
        let memory = SdMemory::<
            _,
            { PicoCalendar::TYPES_CAPACITY },
            { PicoCalendar::LABELS_CAPACITY },
            { PicoCalendar::PROGRAM_WORD_CAPACITY },
        >::new(EmbeddedCalendar(EMBEDDED_IMAGE), 0);
        memory.copy_to_calendar(&mut machine.memory).unwrap();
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
        >::new(calendar_file, 0);

        // SdMemory is only used here as the startup image loader; runtime reads
        // and writes use the calendar owned by the Machine.
        memory.copy_to_calendar(&mut machine.memory).unwrap();
    }

    machine.start();

    loop {
        machine.run();
        match machine.status {
            MachineStatus::DispatchRequired(id) => {
                let result = handler.dispatch(id, &mut machine);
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
