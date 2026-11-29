//! Time-of-day parsing (`9am`, `1pm`, `13:00`, …).

use chumsky::input::{Input, ValueInput};
use chumsky::prelude::*;

use crate::TimeOfDay;

use super::util::{ws_opt, PErr};

/// Parse a time in the strict working-day forms:
/// `09:00`–`11:00` or `13:00`–`16:00`; noon is not addressable.
/// Am/pm forms are `9|10|11am` or `1|2|3|4pm`.
/// Bare numbers like `9` are rejected — am/pm suffix or colon form required.
/// See [`crate::TimeOfDay`] for the grammar.
pub fn parse_time<'src, I>(input: I) -> Option<TimeOfDay>
where
    I: Input<'src, Token = u8> + ValueInput<'src>,
{
    time_parser().parse(input).into_output()
}

fn am_suffix<'src, I>() -> impl Parser<'src, I, (), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    just(b'a')
        .or(just(b'A'))
        .then(just(b'm').or(just(b'M')))
        .ignored()
}

fn pm_suffix<'src, I>() -> impl Parser<'src, I, (), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    just(b'p')
        .or(just(b'P'))
        .then(just(b'm').or(just(b'M')))
        .ignored()
}

pub(crate) fn time_parser<'src, I>() -> impl Parser<'src, I, TimeOfDay, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    // 09:00–11:00 and 13:00–16:00; noon is not addressable.
    let colon = choice((
        just(b"09").to(9u32),
        just(b"10").to(10),
        just(b"11").to(11),
        just(b"13").to(13),
        just(b"14").to(14),
        just(b"15").to(15),
        just(b"16").to(16),
    ))
    .then_ignore(just(b":00"));

    // (9|10|11)am — longer spellings before `9`
    let am = choice((just(b"10").to(10u32), just(b"11").to(11), just(b"9").to(9)))
        .then_ignore(ws_opt())
        .then_ignore(am_suffix());

    // 1pm–4pm; noon and 5pm are outside the working hours.
    let pm = choice((
        just(b"1").to(13),
        just(b"2").to(14),
        just(b"3").to(15),
        just(b"4").to(16),
    ))
    .then_ignore(ws_opt())
    .then_ignore(pm_suffix());

    choice((colon, am, pm)).labelled("time")
}
