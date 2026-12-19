//! Dependency-free benchmark for bytecode interpreter workloads.
//!
//! Run with `cargo bench -p nineto5-lang --bench runtime`. The cases use the
//! normal fixed-size memory backend and report median elapsed time per VM
//! instruction.

use std::hint::black_box;
use std::time::{Duration, Instant};

use nineto5_lang::{u14, BranchCondition, Bytecode, Calendar32k, Machine, MachineOptions};

// Leave room for argument words in the stack workload on the 32K calendar ROM.
const INSTRUCTION_COUNT: usize = 7_000;
const RUNS_PER_SAMPLE: usize = 100;
const SAMPLE_COUNT: usize = 5;

struct Workload {
    name: &'static str,
    words: Vec<u14>,
    instructions_per_run: usize,
}

fn append_opcode(words: &mut Vec<u14>, opcode: Bytecode) {
    words.push(opcode.opcode_id());
    if let Some(argument) = opcode.opcode_argument() {
        words.push(argument);
    }
}

fn workload(name: &'static str, pattern: &[Bytecode]) -> Workload {
    assert!(!pattern.is_empty());
    assert_eq!(INSTRUCTION_COUNT % pattern.len(), 0);

    let mut words = Vec::with_capacity(INSTRUCTION_COUNT + 1);
    for _ in 0..INSTRUCTION_COUNT / pattern.len() {
        for &opcode in pattern {
            append_opcode(&mut words, opcode);
        }
    }
    append_opcode(&mut words, Bytecode::Halt(BranchCondition::Always));

    Workload {
        name,
        words,
        instructions_per_run: INSTRUCTION_COUNT + 1,
    }
}

fn make_machine(workload: &Workload) -> Machine<Calendar32k> {
    assert!(workload.words.len() <= Calendar32k::PROGRAM_CAPACITY);
    let mut calendar = Calendar32k::new();
    let program_start = Calendar32k::PROGRAM_START;
    calendar.rom.metadata.start_address = program_start as u16;
    calendar.rom.program[..workload.words.len()].copy_from_slice(&workload.words);
    Machine::from_bytecode_calendar(calendar, MachineOptions)
}

fn benchmark(workload: &Workload) {
    let mut machine = make_machine(workload);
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
    let executed = workload.instructions_per_run * RUNS_PER_SAMPLE;
    let ns_per_instruction = median.as_nanos() as f64 / executed as f64;
    let instructions_per_second = executed as f64 / median.as_secs_f64();

    println!("{}", workload.name);
    println!("  {INSTRUCTION_COUNT} workload instructions per run, {RUNS_PER_SAMPLE} runs/sample");
    println!("  median sample: {}", format_duration(median));
    println!("  {ns_per_instruction:.1} ns/instruction");
    println!(
        "  {:.2} million instructions/second",
        instructions_per_second / 1_000_000.0
    );
}

fn main() {
    let cases = [
        workload("BookData dispatch baseline", &[Bytecode::BookData]),
        workload("typed data read/modify/write", &[Bytecode::BookNotData]),
        workload(
            "typed stack push/pop round trip",
            &[Bytecode::ShelveData, Bytecode::UnshelveData(false)],
        ),
    ];

    for case in &cases {
        benchmark(case);
    }
}

fn format_duration(duration: Duration) -> String {
    if duration.as_secs() > 0 {
        format!("{:.3} s", duration.as_secs_f64())
    } else {
        format!("{:.3} ms", duration.as_secs_f64() * 1_000.0)
    }
}
