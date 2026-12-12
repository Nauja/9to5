//! Dependency-free baseline benchmark for the bytecode interpreter.
//!
//! Run with `cargo bench -p nineto5-lang --bench runtime`. This repeatedly
//! executes a fixed `book` instruction stream on the normal fixed-size memory
//! backend and reports elapsed time per executed instruction.

use std::hint::black_box;
use std::time::{Duration, Instant};

use nineto5_lang::{BranchCondition, Bytecode, Calendar32k, Machine, MachineOptions};

const INSTRUCTION_COUNT: usize = 10_000;
const RUNS_PER_SAMPLE: usize = 100;
const SAMPLE_COUNT: usize = 5;

fn make_machine() -> Machine<Calendar32k> {
    let mut calendar = Calendar32k::new();
    let program_start = Calendar32k::PROGRAM_START;
    calendar.rom.metadata.start_address = program_start as u16;
    calendar.rom.program[..INSTRUCTION_COUNT].fill(Bytecode::BookData.opcode_id());

    let halt = INSTRUCTION_COUNT;
    let halt_opcode = Bytecode::Halt(BranchCondition::Always);
    calendar.rom.program[halt] = halt_opcode.opcode_id();
    calendar.rom.program[halt + 1] = halt_opcode.opcode_argument().unwrap();

    Machine::from_bytecode_calendar(calendar, MachineOptions)
}

fn main() {
    let mut machine = make_machine();
    let mut samples = Vec::with_capacity(SAMPLE_COUNT);

    for _ in 0..SAMPLE_COUNT {
        let started = Instant::now();
        for _ in 0..RUNS_PER_SAMPLE {
            machine.start();
            machine.run();
            black_box(machine.steps);
        }
        samples.push(started.elapsed());
    }

    samples.sort_unstable();
    let median = samples[SAMPLE_COUNT / 2];
    let executed = (INSTRUCTION_COUNT + 1) * RUNS_PER_SAMPLE;
    let ns_per_instruction = median.as_nanos() as f64 / executed as f64;
    let instructions_per_second = executed as f64 / median.as_secs_f64();

    println!("9to5 runtime baseline: BookData loop, Calendar32k");
    println!("{INSTRUCTION_COUNT} BookData instructions per run, {RUNS_PER_SAMPLE} runs/sample");
    println!("median sample: {}", format_duration(median));
    println!("{ns_per_instruction:.1} ns/instruction");
    println!(
        "{:.2} million instructions/second",
        instructions_per_second / 1_000_000.0
    );
}

fn format_duration(duration: Duration) -> String {
    if duration.as_secs() > 0 {
        format!("{:.3} s", duration.as_secs_f64())
    } else {
        format!("{:.3} ms", duration.as_secs_f64() * 1_000.0)
    }
}
