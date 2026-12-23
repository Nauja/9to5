//! Compile Brainfuck source into a single 9to5 schedule with an in-calendar data tape.

use nineto5_core::date::{day_to_date, weekday_of};
use nineto5_core::{MONTHS_SHORT_LOWER, WEEKDAYS_SHORT_LOWER};

const TAPE_LABEL: &str = "Tape";
const POINTER_LABEL: &str = "_Pointer";
const TAPE_CELLS: usize = 256;
const WORK_HOURS: [u8; 7] = [9, 10, 11, 13, 14, 15, 16];

/// Brainfuck compilation error.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct BrainfuckError(pub String);

/// Convert whitespace-separated Ook! command pairs to Brainfuck commands.
///
/// Ook! is a Brainfuck command substitution, so the resulting source can be
/// passed directly to [`compile`].
pub fn ook_to_brainfuck(source: &str) -> Result<String, BrainfuckError> {
    let tokens: Vec<_> = source.split_whitespace().collect();
    if tokens.len() % 2 != 0 {
        return Err(BrainfuckError(
            "incomplete Ook! command: expected a pair of tokens".into(),
        ));
    }

    let mut output = String::with_capacity(tokens.len() / 2);
    for pair in tokens.chunks_exact(2) {
        let command = match (pair[0], pair[1]) {
            ("Ook.", "Ook?") => '>',
            ("Ook?", "Ook.") => '<',
            ("Ook.", "Ook.") => '+',
            ("Ook!", "Ook!") => '-',
            ("Ook!", "Ook.") => '.',
            ("Ook.", "Ook!") => ',',
            ("Ook!", "Ook?") => '[',
            ("Ook?", "Ook!") => ']',
            (first, second) => {
                return Err(BrainfuckError(format!(
                    "invalid Ook! command `{first} {second}`"
                )))
            }
        };
        output.push(command);
    }
    Ok(output)
}

#[derive(Debug, Clone)]
enum Node {
    Plain(String),
    Branch {
        target: Option<usize>,
        if_zero: bool,
    },
}

fn push_inc_dec(nodes: &mut Vec<Node>, increment: bool, address: &str) {
    if increment {
        nodes.push(Node::Plain(format!("inc {address}")));
    } else {
        nodes.push(Node::Plain(format!("dec {address}")));
    }
}

/// Compile `source` into a runnable schedule named `name`, anchored at `start_day`.
///
/// The schedule holds instructions, a pointer label, and a 256-cell data tape.
pub fn compile(source: &str, name: &str, start_day: i32) -> Result<String, BrainfuckError> {
    let commands: Vec<char> = source
        .chars()
        .filter(|ch| matches!(ch, '+' | '-' | '<' | '>' | '.' | ',' | '[' | ']'))
        .collect();
    let mut nodes = vec![Node::Plain(format!("on {TAPE_LABEL}[{POINTER_LABEL}]"))];
    let mut open_brackets = Vec::new();

    for command in commands {
        match command {
            '+' => {
                // `inc`/`dec` use the active data-pointer type as their width.
                nodes.push(Node::Plain(format!("on {TAPE_LABEL}[{POINTER_LABEL}]")));
                push_inc_dec(&mut nodes, true, &format!("{TAPE_LABEL}[{POINTER_LABEL}]"));
            }
            '-' => {
                nodes.push(Node::Plain(format!("on {TAPE_LABEL}[{POINTER_LABEL}]")));
                push_inc_dec(&mut nodes, false, &format!("{TAPE_LABEL}[{POINTER_LABEL}]"));
            }
            '>' => {
                // Select the U14 pointer type before changing the tape index.
                nodes.push(Node::Plain(format!("on {POINTER_LABEL}")));
                push_inc_dec(&mut nodes, true, POINTER_LABEL);
            }
            '<' => {
                nodes.push(Node::Plain(format!("on {POINTER_LABEL}")));
                push_inc_dec(&mut nodes, false, POINTER_LABEL);
            }
            '.' => {
                nodes.push(Node::Plain(format!("on {TAPE_LABEL}[{POINTER_LABEL}]")));
                nodes.push(Node::Plain("shelve".into()));
                // The selected tape cell is already on the stack. Syscalls
                // now require call syntax, and `unshelve` consumes that value
                // without shelving a duplicate.
                nodes.push(Node::Plain("print(unshelve)".into()));
            }
            ',' => {
                nodes.push(Node::Plain(format!("on {TAPE_LABEL}[{POINTER_LABEL}]")));
                nodes.push(Node::Plain("brief".into()));
                nodes.push(Node::Plain(format!(
                    "unshelve {TAPE_LABEL}[{POINTER_LABEL}]"
                )));
            }
            '[' => {
                let start = nodes.len();
                nodes.push(Node::Plain(format!("on {TAPE_LABEL}[{POINTER_LABEL}]")));
                nodes.push(Node::Plain("compare 0".into()));
                nodes.push(Node::Branch {
                    target: None,
                    if_zero: true,
                });
                open_brackets.push(start);
            }
            ']' => {
                let Some(start) = open_brackets.pop() else {
                    return Err(BrainfuckError(
                        "Unbalanced Brainfuck: unexpected `]`.".into(),
                    ));
                };
                let end = nodes.len();
                nodes.push(Node::Plain(format!("on {TAPE_LABEL}[{POINTER_LABEL}]")));
                nodes.push(Node::Plain("compare 0".into()));
                nodes.push(Node::Branch {
                    target: Some(start),
                    if_zero: false,
                });
                let after_loop = nodes.len();
                if let Node::Branch { target, .. } = &mut nodes[start + 2] {
                    *target = Some(after_loop);
                }
                debug_assert!(end + 3 == nodes.len());
            }
            _ => unreachable!(),
        }
    }
    if !open_brackets.is_empty() {
        return Err(BrainfuckError(
            "Unbalanced Brainfuck: unmatched `[`.".into(),
        ));
    }
    nodes.push(Node::Plain("halt".into()));

    // Instructions cannot occupy weekend dates, so begin on the next workday.
    let start_day = match weekday_of(start_day as u32) {
        5 => start_day.checked_add(2),
        6 => start_day.checked_add(1),
        _ => Some(start_day),
    }
    .ok_or_else(|| BrainfuckError("Brainfuck schedule exceeds the date range.".into()))?;

    let source = render_schedule(name, start_day, &nodes)?;
    Ok(source)
}

fn render_schedule(name: &str, start_day: i32, nodes: &[Node]) -> Result<String, BrainfuckError> {
    let mut output = format!(
        "name: {}\nblurb: Brainfuck compiled to calendar instructions.\n---\n",
        yaml_string(name),
    );
    // Branch targets must begin a day because labels resolve to that day's
    // first instruction. Pack straight-line instructions into the remaining
    // slots (up to seven per working day).
    let mut group_starts = vec![false; nodes.len()];
    group_starts[0] = true;
    for node in nodes {
        if let Node::Branch {
            target: Some(target),
            ..
        } = node
        {
            if let Some(start) = group_starts.get_mut(*target) {
                *start = true;
            }
        }
    }
    let mut groups = Vec::new();
    let mut first = 0;
    while first < nodes.len() {
        let limit = (first + WORK_HOURS.len()).min(nodes.len());
        let end = (first + 1..limit)
            .find(|&index| group_starts[index])
            .unwrap_or(limit);
        groups.push((first, end));
        first = end;
    }

    let mut addresses = Vec::with_capacity(groups.len());
    let mut day = start_day;
    for index in 0..groups.len() {
        addresses.push(day);
        if index + 1 < groups.len() {
            day = next_workday(day).ok_or_else(|| {
                BrainfuckError("Brainfuck schedule exceeds the date range.".into())
            })?;
        }
    }

    for (group_index, &(first, end)) in groups.iter().enumerate() {
        let day = addresses[group_index];
        let day_label = format!("BfDay{first}");
        output.push_str(&format!("{} {day_label}:\n", calendar_header(day)?));

        for (slot, node) in nodes[first..end].iter().enumerate() {
            let instruction = match node {
                Node::Plain(instruction) => instruction.clone(),
                Node::Branch { target, if_zero } => {
                    let target = target.ok_or_else(|| {
                        BrainfuckError("Unbalanced Brainfuck: unresolved loop target.".into())
                    })?;
                    if !group_starts.get(target).copied().unwrap_or(false) {
                        return Err(BrainfuckError(
                            "Brainfuck loop target does not begin a generated day.".into(),
                        ));
                    }
                    format!(
                        "handoff BfDay{target} if {}",
                        if *if_zero { "==" } else { "!=" },
                    )
                }
            };
            output.push_str(&format!("  {:02}:00 {instruction}\n", WORK_HOURS[slot]));
        }
    }
    output.push_str(&format!("u14 {POINTER_LABEL} = 128\n"));
    output.push_str(&format!("char[{TAPE_CELLS}] {TAPE_LABEL}\n"));
    Ok(output)
}

fn next_workday(day: i32) -> Option<i32> {
    let next = day.checked_add(1)?;
    match weekday_of(next as u32) {
        5 => next.checked_add(2),
        6 => next.checked_add(1),
        _ => Some(next),
    }
}

fn calendar_header(day: i32) -> Result<String, BrainfuckError> {
    let day = u32::try_from(day)
        .map_err(|_| BrainfuckError("Brainfuck schedule precedes the date epoch.".into()))?;
    let date = day_to_date(day);
    let weekday = weekday_of(day) as usize;
    let month = *MONTHS_SHORT_LOWER.get(date.month).ok_or_else(|| {
        BrainfuckError("Invalid date while generating Brainfuck schedule.".into())
    })?;
    Ok(format!(
        "{} {} {} {:04}",
        WEEKDAYS_SHORT_LOWER[weekday], date.day, month, date.year
    ))
}

fn yaml_string(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}
