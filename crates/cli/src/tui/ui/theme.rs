//! Colour theme for the TUI on a transparent / default terminal background
//! (no paper fill). Warm light text, muted borders, brand accents brightened
//! for dark terminals.

use ratatui::style::Color;

// ---- surfaces / type ----
/// Primary text (warm paper tone).
pub const FG: Color = Color::Rgb(0xec, 0xe6, 0xd8);
/// Secondary / muted text.
pub const FG_SOFT: Color = Color::Rgb(0x9a, 0x92, 0x7c);
/// Idle panel / calendar borders.
pub const LINE: Color = Color::Rgb(0x5c, 0x56, 0x48);
/// Dark fill for footer bars and badge text contrast.
pub const INK: Color = Color::Rgb(0x1a, 0x1c, 0x22);
/// Subtle alternate fill to distinguish neighboring day columns in the grid.
pub const CELL_ALT: Color = Color::Rgb(0x20, 0x22, 0x28);
/// Light-on-accent label text (same warm tone as [`FG`]).
pub const PAPER: Color = FG;

// ---- accents ----
pub const RED: Color = Color::Rgb(0xe0, 0x5a, 0x3c);
pub const YELLOW: Color = Color::Rgb(0xf2, 0xc6, 0x3d);
/// Muted selection / focus fill (less flashy than [`YELLOW`]).
pub const SELECT: Color = Color::Rgb(0x3a, 0x34, 0x28);
/// Subtle column fill for days reserved by a multi-day label.
pub const LABEL_SPAN: Color = Color::Rgb(0x27, 0x31, 0x3d);
pub const GREEN: Color = Color::Rgb(0x5a, 0xb0, 0x70);
/// Accent for focused borders and data highlights (readable as fg on dark).
pub const NAVY: Color = Color::Rgb(0x7a, 0xa3, 0xd9);
/// Deep navy for focused title chips / stamps.
pub const NAVY_DEEP: Color = Color::Rgb(0x2c, 0x4a, 0x72);
pub const TEAL: Color = Color::Rgb(0x3d, 0xb0, 0xa8);

/// Instruction kind, classifying an event title for colour-coding on the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Flow, // halt/handoff/consult/return/on
    Data, // book/free/move/copy/…
    Out,  // print
    In,   // brief
    Noop, // event with no visible action
    Busy, // occupied day bit without bytecode
    Bad,  // unrecognized keyword
}

impl Kind {
    pub fn color(self) -> Color {
        match self {
            Kind::Flow => RED,
            Kind::Data => NAVY,
            Kind::Out => GREEN,
            Kind::In => YELLOW,
            Kind::Noop | Kind::Busy => FG_SOFT,
            Kind::Bad => RED,
        }
    }
}

/// Classify an event title by leading instruction keyword.
pub fn kind_of(title: &str) -> Kind {
    let trimmed = title.trim_start();
    if trimmed.eq_ignore_ascii_case("busy") {
        return Kind::Busy;
    }
    if trimmed.is_empty() {
        return Kind::Bad;
    }
    let word: String = trimmed
        .chars()
        .take_while(|c| c.is_ascii_alphabetic() || *c == '-')
        .collect::<String>()
        .to_ascii_lowercase();
    match word.as_str() {
        "halt" | "jump" | "handoff" | "consult" | "return" | "on" => Kind::Flow,
        "print" => Kind::Out,
        "brief" => Kind::In,
        "book" | "date" | "overbook" | "underbook" | "compare" | "free" | "move" | "copy"
        | "shift" | "swap" | "combine" | "set" | "shelve" | "unshelve" => Kind::Data,
        _ => Kind::Bad,
    }
}
