//! Instruction forms as chumsky keyword / address combinators.

use nineto5_core::std::format;
use nineto5_core::std::string::String;
use nineto5_core::std::vec::Vec;

use chumsky::input::{Input, InputRef, ValueInput};
use chumsky::prelude::*;

use crate::parser::error::{ParseError, ParseResult};
use crate::*;

use super::address::address_parser;
use super::util::{keyword, keyword_ws, parse_rewind, rich_to_parse_error, ws, ws_opt, PErr};
use super::value::value_parser;

/// Top-level instruction words and modifiers offered by editor completions.
///
/// Keep this list alongside the parser's instruction grammar so language
/// clients do not need to maintain a separate keyword catalog.
pub const INSTRUCTION_COMPLETION_KEYWORDS: &[&str] = &[
    "on",
    "book",
    "overbook",
    "underbook",
    "recur",
    "settle",
    "inc",
    "dec",
    "compare",
    "dispatch",
    "free",
    "merge",
    "shift",
    "halt",
    "return",
    "handoff",
    "consult",
    "swap",
    "shelve",
    "unshelve",
    "discard",
    "not",
    "flip",
    "only-or",
    "only-and",
    "roll",
    "by",
    "if",
    "as",
    "record",
];

/// Expected argument forms for an instruction keyword.
///
/// Returns `None` for words that are not standalone instructions or modifiers.
pub fn instruction_expected_args(keyword: &str) -> Option<&'static str> {
    Some(match keyword {
        "on" => "an address or signed day offset",
        "book" => "nothing, not or flip with an optional value/address, a value, or an address",
        "overbook" | "underbook" | "free" => "nothing, a value, or an address",
        "recur" => "a value or address",
        "settle" => "an optional address",
        "inc" => "an address",
        "dec" => "an address",
        "compare" => "a value or address",
        "dispatch" => "a syscall name, a syscall call, or an address",
        "merge" => "an optional only-or/only-and modifier and a value or address",
        "shift" => "nothing, roll, or by <value|address>",
        "halt" | "return" => "nothing, or if <relation> [value|address], true, or false",
        "handoff" | "consult" => {
            "an address, optionally followed by if <relation> [value|address], true, or false"
        }
        "swap" => "an address",
        "shelve" => "nothing, a value, or an address",
        "unshelve" => "nothing, discard, an address, or as <value|address|record-field-type>",
        _ => return None,
    })
}

/// Build a semantic arg error for a known instruction keyword.
pub(crate) fn bad_instruction_arg_error<'src, S>(
    keyword: &str,
    token: &str,
    span: S,
) -> Rich<'src, u8, S> {
    let blurb = instruction_expected_args(keyword).unwrap_or("valid arguments");
    let msg = if token.is_empty() {
        format!("invalid arguments for instruction `{keyword}`: expected {blurb}")
    } else {
        format!("invalid {keyword} argument `{token}`: expected {blurb}")
    };
    Rich::custom(span, msg)
}

fn rich_msg_is_semantic(e: &Rich<'_, u8, SimpleSpan>) -> bool {
    match e.reason() {
        chumsky::error::RichReason::Custom(msg) => {
            let msg: &str = msg.as_ref();
            !msg.starts_with("expected `") && !msg.is_empty()
        }
        _ => false,
    }
}

/// Skip horizontal spaces, read one non-whitespace token, rewind to before the
/// skip. Returns `(token, span)` of the token (empty token if at EOL).
pub(crate) fn peek_first_arg_token<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> (String, SimpleSpan)
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    let before = inp.save();
    let _ = parse_rewind(inp, spaces_ht_local());
    let start = I::cursor_location(inp.cursor().inner());
    let mut bytes = Vec::new();
    loop {
        let t = inp.save();
        match inp.next() {
            Some(c) => {
                let c: u8 = c;
                // Stop at whitespace or list separators so tokens stay tidy.
                if c.is_ascii_whitespace() || c == b',' {
                    inp.rewind(t);
                    break;
                }
                bytes.push(c);
            }
            None => break,
        }
    }
    let end = I::cursor_location(inp.cursor().inner());
    inp.rewind(before);
    let token = String::from_utf8_lossy(&bytes).into_owned();
    let span = if end > start {
        SimpleSpan::from(start..end)
    } else {
        SimpleSpan::from(start..start.saturating_add(1))
    };
    (token, span)
}

/// Prefer a semantic [`Rich::custom`] when chumsky returns several errors
/// (choice noise / trailing-input expected-found often sorts first).
fn prefer_semantic_rich<'src>(
    errs: impl IntoIterator<Item = Rich<'src, u8, SimpleSpan>>,
) -> Option<Rich<'src, u8, SimpleSpan>> {
    let mut first = None;
    for e in errs {
        if rich_msg_is_semantic(&e) {
            return Some(e);
        }
        if first.is_none() {
            first = Some(e);
        }
    }
    first
}

/// Parse an event title into an [`Instruction`]. See [`crate::Instruction`]
/// for the grammar.
pub fn parse_instruction<'src, I>(input: I) -> ParseResult
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    instruction_parser()
        .parse(input)
        .into_result()
        .map_err(|errs| {
            prefer_semantic_rich(errs)
                .map(rich_to_parse_error)
                .unwrap_or(ParseError::Internal)
        })
}

fn instruction_choice<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    choice((
        halt_parser(),
        return_parser(),
        on_parser(),
        book_parser(),
        choice((
            overbook_parser(),
            underbook_parser(),
            recur_parser(),
            settle_parser(),
        )),
        inc_parser(),
        dec_parser(),
        compare_parser(),
        dispatch_parser(),
        free_parser(),
        merge_parser(),
        shift_parser(),
        handoff_consult_parser(),
        swap_parser(),
        shelve_parser(),
        unshelve_parser(),
        // Unknown lowercase words are syscall names. Keep this fallback last
        // so it cannot capture built-in instructions such as `shelve` first.
        syscall_instruction_parser(),
    ))
}

fn syscall_arguments_parser<'src, I>(
) -> impl Parser<'src, I, Vec<SyscallArgument>, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let argument = choice((
        keyword("unshelve").to(SyscallArgument::Unshelve),
        keyword("on").to(SyscallArgument::On),
        value_parser().map(SyscallArgument::Value),
        address_parser().map(SyscallArgument::Address),
    ));
    just(b'(')
        .ignore_then(ws_opt())
        .ignore_then(
            argument
                .separated_by(super::util::comma())
                .at_most(127)
                .collect(),
        )
        .then_ignore(ws_opt())
        .then_ignore(just(b')'))
}

fn syscall_instruction_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    super::value::syscall_parser()
        .then(syscall_arguments_parser().or_not())
        .filter(|(name, _)| instruction_expected_args(name).is_none())
        .map(|(syscall, args)| match args {
            Some(args) => Instruction::DispatchCall { syscall, args },
            None => Instruction::Dispatch {
                syscall: Some(syscall),
                at: None,
            },
        })
}

fn inc_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    keyword_ws("inc")
        .ignore_then(address_parser())
        .then_ignore(spaces_ht_local())
        .then_ignore(at_eol_or_eof())
        .map(|at| Instruction::Inc { at })
        .labelled("inc")
}

fn dec_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    keyword_ws("dec")
        .ignore_then(address_parser())
        .then_ignore(spaces_ht_local())
        .then_ignore(at_eol_or_eof())
        .map(|at| Instruction::Dec { at })
        .labelled("dec")
}

fn dispatch_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let with_syscall = keyword_ws("dispatch")
        .ignore_then(super::value::syscall_parser().then(syscall_arguments_parser().or_not()))
        .then_ignore(spaces_ht_local())
        .then_ignore(at_eol_or_eof())
        .map(|(syscall, args)| match args {
            Some(args) => Instruction::DispatchCall { syscall, args },
            None => Instruction::Dispatch {
                syscall: Some(syscall),
                at: None,
            },
        });
    let with_address = keyword_ws("dispatch")
        .ignore_then(address_parser())
        .then_ignore(spaces_ht_local())
        .then_ignore(at_eol_or_eof())
        .map(|at| Instruction::Dispatch {
            syscall: None,
            at: Some(at),
        });
    choice((with_syscall, with_address)).labelled("dispatch")
}

fn on_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    keyword_ws("on")
        .ignore_then(address_parser().map(|at| Instruction::On { at }))
        .labelled("on")
}

fn read_word<'src, 'parse, I>(
    inp: &mut InputRef<'src, 'parse, I, PErr<'src, I>>,
) -> (String, SimpleSpan)
where
    I: Input<'src, Token = u8, Span = SimpleSpan> + ValueInput<'src>,
{
    let start = I::cursor_location(inp.cursor().inner());
    let mut bytes = Vec::new();
    loop {
        let t = inp.save();
        match inp.next() {
            Some(c) => {
                let c: u8 = c;
                if c.is_ascii_whitespace() || c == b',' {
                    inp.rewind(t);
                    break;
                }
                bytes.push(c);
            }
            None => break,
        }
    }
    let end = I::cursor_location(inp.cursor().inner());
    let token = String::from_utf8_lossy(&bytes).into_owned();
    let span = if end > start {
        SimpleSpan::from(start..end)
    } else {
        SimpleSpan::from(start..start.saturating_add(1))
    };
    (token, span)
}

/// Instruction keyword forms without surrounding whitespace. Use this when the
/// caller must not let trailing `ws_opt` consume a line ending (e.g. event lines).
///
/// Chumsky output is `Result` so semantic / unrecognized errors are not dropped
/// under the instruction `choice` (same idea as schedule-body parsing).
pub(crate) fn instruction_atom_parser<'src, I>(
) -> impl Parser<'src, I, Result<Instruction, Rich<'src, u8, SimpleSpan>>, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    custom(move |inp| match parse_rewind(inp, instruction_choice()) {
        Ok(instr) => Ok(Ok(instr)),
        Err(e) if rich_msg_is_semantic(&e) => Ok(Err(e)),
        Err(_) => {
            let (word, word_span) = read_word(inp);
            if word.is_empty() {
                return Ok(Err(Rich::custom(word_span, "expected instruction")));
            }
            if instruction_expected_args(&word).is_some() {
                let (token, span) = peek_first_arg_token(inp);
                return Ok(Err(bad_instruction_arg_error(&word, &token, span)));
            }
            Ok(Err(Rich::custom(
                word_span,
                format!("unrecognized instruction `{word}`"),
            )))
        }
    })
}

pub(crate) fn instruction_parser<'src, I>(
) -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    ws_opt()
        .ignore_then(instruction_atom_parser().try_map(|res, _| match res {
            Ok(i) => Ok(i),
            Err(e) => Err(e),
        }))
        .then_ignore(ws_opt())
}

fn book_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let value_expr = value_parser().map(|value| Instruction::BookValue { value });
    let addr_expr = address_parser().map(|at| Instruction::BookAddress { at });
    let with_args = keyword_ws("book").ignore_then(choice((value_expr, addr_expr)));
    let not_value = value_parser().map(|value| Instruction::BookNotValue { value });
    let not_addr = address_parser().map(|at| Instruction::BookNotAddress { at });
    let not_with_args = keyword_ws("book")
        .ignore_then(keyword_ws("not"))
        .ignore_then(choice((not_value, not_addr)));
    let not_bare = keyword_ws("book")
        .ignore_then(keyword("not"))
        .then_ignore(spaces_ht_local())
        .then_ignore(at_eol_or_eof())
        .to(Instruction::BookNot);
    let flip_value = value_parser().map(|value| Instruction::BookFlipValue { value });
    let flip_addr = address_parser().map(|at| Instruction::BookFlipAddress { at });
    let flip_with_args = keyword_ws("book")
        .ignore_then(keyword_ws("flip"))
        .ignore_then(choice((flip_value, flip_addr)));
    let flip_bare = keyword_ws("book")
        .ignore_then(keyword("flip"))
        .then_ignore(spaces_ht_local())
        .then_ignore(at_eol_or_eof())
        .to(Instruction::BookFlip);
    let bare = keyword("book")
        .then_ignore(spaces_ht_local())
        .then_ignore(at_eol_or_eof())
        .to(Instruction::Book);
    choice((
        flip_with_args,
        flip_bare,
        not_with_args,
        not_bare,
        with_args,
        bare,
    ))
    .labelled("book")
}

fn overbook_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    over_under_parser("overbook", true)
}

fn underbook_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    over_under_parser("underbook", false)
}

/// `compare` — required `value` or `address` (CMP vs data pointer).
fn compare_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let value_expr = value_parser().map(|value| Instruction::CompareValue { value });
    let addr_expr = address_parser().map(|at| Instruction::CompareAddress { at });
    keyword_ws("compare")
        .ignore_then(choice((value_expr, addr_expr)))
        .labelled("compare")
}

/// `overbook` / `underbook` — optional `value` or `address`.
fn over_under_parser<'src, I>(
    keyword_name: &'static str,
    is_over: bool,
) -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let value_expr = value_parser().map(move |value| {
        if is_over {
            Instruction::OverbookValue { value }
        } else {
            Instruction::UnderbookValue { value }
        }
    });
    let addr_expr = address_parser().map(move |at| {
        if is_over {
            Instruction::OverbookAddress { at }
        } else {
            Instruction::UnderbookAddress { at }
        }
    });

    let with_args = keyword_ws(keyword_name).ignore_then(choice((value_expr, addr_expr)));

    let bare = keyword(keyword_name)
        .then_ignore(spaces_ht_local())
        .then_ignore(at_eol_or_eof())
        .to(if is_over {
            Instruction::Overbook
        } else {
            Instruction::Underbook
        });

    choice((with_args, bare)).labelled(keyword_name)
}

/// `recur` — multiply the data pointer by a required value or address.
fn recur_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let value_expr = value_parser().map(|value| Instruction::RecurValue { value });
    let addr_expr = address_parser().map(|at| Instruction::RecurAddress { at });
    keyword_ws("recur")
        .ignore_then(choice((value_expr, addr_expr)))
        .labelled("recur")
}

/// Bare `settle` replaces the signed value at DP with its absolute value;
/// `settle <address>` reads there and stores its absolute value at DP.
fn settle_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    keyword("settle")
        .ignore_then(spaces_ht_local())
        .ignore_then(address_parser().or_not())
        .then_ignore(at_eol_or_eof())
        .map(|at| Instruction::Settle { at })
        .labelled("settle")
}

/// `free` — optional `value` or `address`.
fn free_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let value_expr = value_parser().map(|value| Instruction::FreeValue { value });
    let addr_expr = address_parser().map(|at| Instruction::FreeAddress { at });
    let with_args = keyword_ws("free").ignore_then(choice((value_expr, addr_expr)));
    let bare = keyword("free")
        .then_ignore(spaces_ht_local())
        .then_ignore(at_eol_or_eof())
        .to(Instruction::Free);
    choice((with_args, bare)).labelled("free")
}

/// Parse a standalone combine mode.
pub(crate) fn combine_mode_parser<'src, I>(
) -> impl Parser<'src, I, CombineMode, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    choice((
        keyword("both").to(CombineMode::Union),
        keyword("only-or").to(CombineMode::Xor),
        keyword("only-and").to(CombineMode::Intersect),
    ))
    .then_ignore(spaces_ht_local())
}

fn merge_modifier_parser<'src, I>() -> impl Parser<'src, I, CombineMode, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    choice((
        keyword("only-or").to(CombineMode::Xor),
        keyword("only-and").to(CombineMode::Intersect),
    ))
    .then_ignore(spaces_ht_local())
}

/// Parse a [`CombineMode`] standalone (see [`combine_mode_parser`]).
pub fn parse_combine_mode<'src, I>(input: I) -> Option<CombineMode>
where
    I: Input<'src, Token = u8> + ValueInput<'src>,
{
    combine_mode_parser().parse(input).into_output()
}

fn merge_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let source = choice((
        address_parser().map(crate::MergeSource::Address),
        value_parser().map(crate::MergeSource::Value),
    ));
    keyword_ws("merge")
        .ignore_then(merge_modifier_parser().or_not())
        .then(source)
        .map(|(mode, source)| Instruction::Merge {
            mode: mode.unwrap_or(CombineMode::Union),
            source,
        })
        .labelled("merge")
}

fn shift_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let operand = choice((
        value_parser().map(ShiftOperand::Value),
        address_parser().map(ShiftOperand::Address),
    ));
    keyword("shift")
        .then(spaces_ht_local().ignore_then(keyword("roll")).or_not())
        .then(
            spaces_ht_local()
                .ignore_then(keyword_ws("by").ignore_then(operand))
                .or_not(),
        )
        .then_ignore(spaces_ht_local())
        .then_ignore(at_eol_or_eof())
        .map(|((_, roll), by)| Instruction::Shift {
            by,
            roll: roll.is_some(),
        })
        .labelled("shift")
}

fn relation_parser<'src, I>() -> impl Parser<'src, I, Relation, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    choice((
        just(b"==").to(Relation::Eq),
        just(b"!=").to(Relation::Ne),
        just(b"<=").to(Relation::Le),
        just(b">=").to(Relation::Ge),
        just(b"<").to(Relation::Lt),
        just(b">").to(Relation::Gt),
    ))
}

/// Conditional control-flow instructions may compare against the saved
/// register or compare the data pointer value directly with a value or address.
fn saved_compare_condition_parser<'src, I>(
) -> impl Parser<'src, I, BranchCondition, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let expression_value = choice((
        address_parser().map(|addr| ValueExpr::AddrValue { addr }),
        value_parser(),
    ));
    let relation_condition = relation_parser()
        .then(spaces_ht_local().ignore_then(expression_value).or_not())
        .map(|(relation, value)| match value {
            Some(value) => BranchCondition::Expression { relation, value },
            None => BranchCondition::Relation(relation),
        });
    keyword_ws("if")
        .ignore_then(
            relation_condition
                .or(keyword("true").to(BranchCondition::CompareTrue))
                .or(keyword("false").to(BranchCondition::CompareFalse)),
        )
        .labelled("condition")
}

/// `halt` — optional condition, including an inline expression.
fn halt_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let with_cond = keyword_ws("halt")
        .ignore_then(saved_compare_condition_parser())
        .map(|cond| Instruction::Halt { cond: Some(cond) });
    let bare = keyword("halt")
        .then_ignore(spaces_ht_local())
        .then_ignore(at_eol_or_eof())
        .to(Instruction::Halt { cond: None });
    choice((with_cond, bare)).labelled("halt")
}

/// `return` — optional condition, including an inline expression.
fn return_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let with_cond = keyword_ws("return")
        .ignore_then(saved_compare_condition_parser())
        .map(|cond| Instruction::Return { cond: Some(cond) });
    let bare = keyword("return")
        .then_ignore(spaces_ht_local())
        .then_ignore(at_eol_or_eof())
        .to(Instruction::Return { cond: None });
    choice((with_cond, bare)).labelled("return")
}

fn handoff_consult_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let body = address_parser().then(ws().ignore_then(saved_compare_condition_parser()).or_not());

    choice((
        keyword_ws("handoff").ignore_then(
            body.clone()
                .map(|(to, cond)| Instruction::Handoff { to, cond }),
        ),
        keyword_ws("consult").ignore_then(body.map(|(to, cond)| Instruction::Consult { to, cond })),
    ))
    .labelled("handoff-consult")
}

fn swap_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let addr = address_parser();
    let plain = addr.map(|first| Instruction::Swap { first });
    keyword_ws("swap").ignore_then(plain).labelled("swap")
}

/// Succeed only at EOL/EOF, without consuming the newline (event lines still
/// need it for `line_end`). Peek-only: a following day after this line must
/// not make `#`-terminated forms fail.
fn at_eol_or_eof<'src, I>() -> impl Parser<'src, I, (), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    custom(|inp| {
        let before = inp.save();
        let ok = match inp.next() {
            None => true,
            Some(b'\n') => true,
            Some(b'\r') => matches!(inp.next(), None | Some(b'\n')),
            Some(_) => false,
        };
        inp.rewind(before);
        if ok {
            Ok(())
        } else {
            let span = SimpleSpan::from({
                let start = I::cursor_location(inp.cursor().inner());
                start..start.saturating_add(1)
            });
            // Must look like a chumsky "expected `…`" so it is not treated as a
            // semantic instruction error (which would shadow its argument hint).
            Err(Rich::custom(span, "expected `end of line`"))
        }
    })
}

/// Horizontal spaces only — local copy so instruction parsers do not depend on
/// `body::spaces_ht`.
fn spaces_ht_local<'src, I>() -> impl Parser<'src, I, (), PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8>,
{
    any()
        .filter(|c: &u8| *c == b' ' || *c == b'\t')
        .repeated()
        .ignored()
}

fn lower_shelve_value(value: ValueExpr) -> Instruction {
    Instruction::ShelveValue { value }
}

fn shelve_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let value = value_parser().map(lower_shelve_value);
    let address = address_parser().map(|at| Instruction::ShelveAddress { at });
    // Try values first: the address parser tentatively consumes digit tokens
    // before rejecting them as non-labels, which otherwise blocks literals
    // such as `shelve 1` from reaching the value parser.
    let with_args = keyword_ws("shelve").ignore_then(choice((value, address)));

    let bare = keyword("shelve")
        .then_ignore(spaces_ht_local())
        .then_ignore(at_eol_or_eof())
        .to(Instruction::ShelveData);

    choice((with_args, bare)).labelled("shelve")
}

fn unshelve_parser<'src, I>() -> impl Parser<'src, I, Instruction, PErr<'src, I>> + Clone
where
    I: ValueInput<'src, Token = u8, Span = SimpleSpan>,
{
    let type_name = any()
        .filter(|c: &u8| c.is_ascii_alphanumeric() || *c == b'_')
        .repeated()
        .at_least(1)
        .collect::<Vec<u8>>()
        .map(|bytes| String::from_utf8(bytes).expect("type names are ASCII"));
    let array_suffix = just(b'[')
        .ignore_then(
            any()
                .filter(|c: &u8| c.is_ascii_digit())
                .repeated()
                .collect::<Vec<u8>>(),
        )
        .then_ignore(just(b']'))
        .map(|digits| format!("[{}]", String::from_utf8(digits).expect("digits are ASCII")))
        .or_not();
    let pointer_suffix = just(b'*')
        .repeated()
        .collect::<Vec<u8>>()
        .map(|bytes| String::from_utf8(bytes).expect("pointer suffix is ASCII"));
    let record_field_type = type_name
        .then(array_suffix)
        .then(pointer_suffix)
        .try_map(|((name, array), pointers), span| {
            let base = name.as_str();
            if !matches!(
                base,
                "bool" | "char" | "label" | "type" | "u7" | "i7" | "u14" | "i14" | "f14"
            ) && !super::util::is_label_name(base)
            {
                return Err(Rich::custom(span, "expected a record-field-type"));
            }
            let mut kind = name;
            if let Some(array) = array {
                kind.push_str(&array);
            }
            kind.push_str(&pointers);
            Ok(kind)
        })
        .map(UnshelveAsOperand::Type)
        .then_ignore(at_eol_or_eof());
    let value = value_parser()
        .map(UnshelveAsOperand::Value)
        .then_ignore(at_eol_or_eof());
    let address = address_parser()
        .map(UnshelveAsOperand::Address)
        .then_ignore(at_eol_or_eof());
    let as_type = keyword_ws("unshelve")
        .ignore_then(keyword("as"))
        .then_ignore(spaces_ht_local())
        .ignore_then(choice((
            at_eol_or_eof().to(UnshelveAsOperand::StackTag),
            record_field_type,
            value,
            address,
        )))
        .map(|operand| Instruction::UnshelveAs { operand });

    let discard = keyword_ws("unshelve")
        .ignore_then(keyword("discard"))
        .then_ignore(at_eol_or_eof())
        .to(Instruction::UnshelveDiscard);

    let address = keyword_ws("unshelve")
        .ignore_then(address_parser())
        .map(|at| Instruction::UnshelveAt { at });

    let bare = keyword("unshelve")
        .then_ignore(spaces_ht_local())
        .then_ignore(at_eol_or_eof())
        .to(Instruction::UnshelveData);

    choice((discard, as_type, address, bare)).labelled("unshelve")
}
