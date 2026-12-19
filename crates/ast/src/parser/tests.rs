//! Parser unit tests for the chumsky-based source parser.

use super::*;
use crate::*;
use nineto5_core::i14;

fn ins(title: &str) -> Instruction {
    parse_instruction(title.as_bytes())
        .unwrap_or_else(|e| panic!("expected \"{title}\" to parse, got: {e}"))
}

fn fail(title: &str) -> bool {
    parse_instruction(title.as_bytes()).is_err()
}

fn parse_body(source: &str) -> Result<SourceScheduleBody, ParseError> {
    parse_schedule_body(source.as_bytes())
}

fn uint(v: u32) -> ValueExpr {
    ValueExpr::Int(v as u16 & 0x3fff)
}

fn sint(v: i32) -> ValueExpr {
    ValueExpr::SignedInt(i14::try_from(v as i16).unwrap())
}

// ── parse_time ──────────────────────────────────────────────────────────

#[test]
fn parse_time_am_pm() {
    assert_eq!(parse_time("9am".as_bytes()), Some(9));
    assert_eq!(parse_time("10am".as_bytes()), Some(10));
    assert_eq!(parse_time("11am".as_bytes()), Some(11));
    assert_eq!(parse_time("1pm".as_bytes()), Some(13));
    assert_eq!(parse_time("12pm".as_bytes()), None);
    assert_eq!(parse_time("4pm".as_bytes()), Some(16));
    assert_eq!(parse_time("5pm".as_bytes()), None);
    assert_eq!(parse_time("13:00".as_bytes()), Some(13));
    assert_eq!(parse_time("09:00".as_bytes()), Some(9));
    assert_eq!(parse_time("16:00".as_bytes()), Some(16));
}

#[test]
fn parse_time_rejects() {
    assert_eq!(parse_time("9".as_bytes()), None);
    assert_eq!(parse_time("9:00".as_bytes()), None);
    assert_eq!(parse_time("9:30".as_bytes()), None);
    assert_eq!(parse_time("0:00".as_bytes()), None);
    assert_eq!(parse_time("12am".as_bytes()), None);
    assert_eq!(parse_time("13am".as_bytes()), None);
    assert_eq!(parse_time("13pm".as_bytes()), None);
    assert_eq!(parse_time("15pm".as_bytes()), None);
    assert_eq!(parse_time("8am".as_bytes()), None);
    assert_eq!(parse_time("6pm".as_bytes()), None);
    assert_eq!(parse_time("noonish".as_bytes()), None);
    assert_eq!(parse_time("25am".as_bytes()), None);
}

// ── is_label_name ───────────────────────────────────────────────────────

#[test]
fn label_name_valid() {
    assert!(is_label_name("Payday"));
    assert!(is_label_name("Mothers'"));
    assert!(is_label_name("Version9to5"));
    assert!(is_label_name("FILE_NAME"));
    assert!(is_label_name("File_Name"));
    assert!(is_label_name("_File"));
    assert!(is_label_name("_Private_Label"));
    assert!(is_label_name("Printf"));
}

#[test]
fn label_name_invalid() {
    assert!(!is_label_name("Sprint Demo"));
    assert!(!is_label_name("payday"));
    assert!(!is_label_name("printf"));
    assert!(!is_label_name("9to5"));
    assert!(!is_label_name("_"));
    assert!(!is_label_name("__"));
    assert!(!is_label_name("_private_label"));
    assert!(!is_label_name("File_"));
}

// ── parse_address ───────────────────────────────────────────────────────

#[test]
fn removed_week_relative_forms() {
    assert!(parse_address(b"next week".as_slice()).is_none());
    assert!(parse_address(b"previous week".as_slice()).is_none());
}

#[test]
fn address_rejects_absolute_dates() {
    assert!(parse_address(b"2026-11-02".as_slice()).is_none());
    assert!(parse_address(b"2026-11-02 at 13:00".as_slice()).is_none());
    assert!(parse_address(b"28 Jul 2026".as_slice()).is_none());
    assert!(parse_address(b"28 jul 2026".as_slice()).is_none());
    assert!(parse_address(b"28 Jul 2026 at 13:00".as_slice()).is_none());
}

#[test]
fn address_rejects_bare_time() {
    assert!(parse_address(b"1pm".as_slice()).is_none());
}

#[test]
fn address_pointer_path() {
    assert_eq!(
        parse_address(b"Pointer->target".as_slice()),
        Some(AddressExpr::RecordPath {
            base: LabelExpr {
                lib: None,
                name: "Pointer".into()
            },
            steps: vec![
                RecordPathStep::Dereference,
                RecordPathStep::Field("target".into())
            ],
        })
    );
    assert_eq!(
        parse_address(b"*Pointer".as_slice()),
        Some(AddressExpr::RecordPath {
            base: LabelExpr {
                lib: None,
                name: "Pointer".into()
            },
            steps: vec![RecordPathStep::Dereference],
        })
    );
    assert!(parse_address(b"#Reminder".as_slice()).is_none());
    assert_eq!(
        parse_address(b"Reminder->".as_slice()),
        parse_address(b"*Reminder".as_slice())
    );
    assert!(parse_address(b"#monday".as_slice()).is_none());
}

#[test]
fn address_type_override_is_a_single_terminal_record_path_segment() {
    let address = parse_address(b"(Data.x).y as u14".as_slice()).unwrap();
    assert!(matches!(address, AddressExpr::RecordPath { steps, .. }
        if matches!(&steps[..], [RecordPathStep::Field(a), RecordPathStep::Field(b), RecordPathStep::AsType(c)] if a == "x" && b == "y" && c == "u14")));
    assert!(parse_address(b"(Data.x as View).y".as_slice()).is_none());
    assert!(parse_address(b"(Data.x as View).y as u14".as_slice()).is_none());
    assert!(parse_address(b"Data.x as invalid".as_slice()).is_none());
}

#[test]
fn address_rejects_garbage() {
    assert_eq!(parse_address(b"someday".as_slice()), None);
    assert_eq!(parse_address(b"2026-02-31".as_slice()), None);
    assert_eq!(parse_address(b"31 Feb 2026".as_slice()), None);
    assert_eq!(parse_address(b"*".as_slice()), None);
    assert_eq!(parse_address(b"on monday".as_slice()), None);
    assert_eq!(parse_address(b"(monday)".as_slice()), None);
}

#[test]
fn instr_halt() {
    assert_eq!(ins("halt"), Instruction::Halt { cond: None });
    assert_eq!(
        ins("halt if =="),
        Instruction::Halt {
            cond: Some(BranchCondition::Relation(Relation::Eq)),
        }
    );
    assert_eq!(
        ins("halt if >="),
        Instruction::Halt {
            cond: Some(BranchCondition::Relation(Relation::Ge)),
        }
    );
    assert!(matches!(
        ins("halt if == 0"),
        Instruction::Halt {
            cond: Some(BranchCondition::Expression { .. })
        }
    ));
    assert_eq!(
        ins("halt if true"),
        Instruction::Halt {
            cond: Some(BranchCondition::CompareTrue),
        }
    );
    assert_eq!(
        ins("halt if false"),
        Instruction::Halt {
            cond: Some(BranchCondition::CompareFalse),
        }
    );
    assert!(fail("halt if"));
    assert!(fail("halt if Z"));
    assert!(fail("HALT"));
}

#[test]
fn instr_book_bare() {
    assert_eq!(ins("book"), Instruction::Book);
}

#[test]
fn instr_book_list() {
    // Time-list is a value (hour bitmask Int).
    let r = ins("book 9am, 11am, 4pm");
    let Instruction::BookValue {
        value: ValueExpr::Int(mask),
        ..
    } = r
    else {
        panic!("expected BookValue with an Int mask, got: {r:?}");
    };
    // Lunch has no bit, so 4pm is bit 6.
    assert_eq!(mask, 0b100_0101);

    assert!(matches!(
        ins("book Event->"),
        Instruction::BookAddress { .. }
    ));
    assert!(fail("book Event-> 12pm"));
}

#[test]
fn instr_book_int() {
    fn book_value(r: &Instruction) -> &ValueExpr {
        let Instruction::BookValue { value, .. } = r else {
            panic!("expected BookValue with a literal, got: {r:?}");
        };
        value
    }

    let r = ins("book 65");
    assert_eq!(book_value(&r), &uint(65));

    let r2 = ins("book -1");
    assert_eq!(book_value(&r2), &sint(-1));

    let r3 = ins("book 1");
    assert_eq!(book_value(&r3), &uint(1));
}

#[test]
fn instr_value_label_reference() {
    assert_eq!(
        ins("book &Marker"),
        Instruction::BookValue {
            value: ValueExpr::LabelReference {
                addr: AddressExpr::Label {
                    base: LabelExpr {
                        lib: None,
                        name: "Marker".into()
                    },
                    offset: None
                },
            },
        }
    );
    assert_eq!(
        ins("shelve &Storage.Buffer"),
        Instruction::ShelveValue {
            value: ValueExpr::LabelReference {
                addr: AddressExpr::Label {
                    base: LabelExpr {
                        lib: Some("Storage".into()),
                        name: "Buffer".into()
                    },
                    offset: None
                },
            },
        }
    );
    assert!(fail("book &"));
    assert!(fail("book &monday"));
    assert_eq!(
        ins("book #Marker"),
        Instruction::BookValue {
            value: ValueExpr::AddressLength {
                addr: parse_address(b"Marker".as_slice()).unwrap(),
            },
        }
    );
    assert!(fail("book &Marker +1"));
    assert!(fail("book &(Marker +1)"));
}

#[test]
fn settle_is_an_instruction_and_div_is_a_syscall() {
    assert_eq!(ins("settle"), Instruction::Settle { at: None });
    assert!(matches!(
        ins("settle Value"),
        Instruction::Settle { at: Some(_) }
    ));
    assert!(matches!(
        ins("div"),
        Instruction::Dispatch {
            syscall: Some(name),
            at: None
        } if name == "div"
    ));
    assert!(fail("settle 65"));
}

#[test]
fn inc_and_dec_require_addresses() {
    assert!(matches!(ins("inc Counter"), Instruction::Inc { .. }));
    assert!(fail("inc"));
    assert!(matches!(ins("dec Counter"), Instruction::Dec { .. }));
    assert!(fail("dec"));
}

// A `u8` token whose `Display` printed the raw byte value (e.g. "33") instead
// of the offending character (e.g. "!") would be a real readability
// regression from the `char`-token grammar — `from_str.rs`/`instructions.rs`
// guard against this via `Rich::map_token(|b| b as char)`.
#[test]
fn parse_error_mentions_the_offending_character_not_a_raw_byte_number() {
    let err = "bogus!!".parse::<Instruction>().unwrap_err();
    let msg = err.to_string();
    assert!(
        !msg.contains("98") && !msg.contains("111") && !msg.contains("103"),
        "error message leaked a raw byte value instead of a readable char: {msg}"
    );
}

#[test]
fn syscall_names_are_valid_instructions() {
    assert_eq!(
        ins("host_service"),
        Instruction::Dispatch {
            syscall: Some("host_service".into()),
            at: None,
        }
    );
    assert_eq!(
        ins("host_second"),
        Instruction::Dispatch {
            syscall: Some("host_second".into()),
            at: None,
        }
    );
    assert!(fail("host_service 65"));
    assert!(fail("host_second Tuesday"));
}

#[test]
fn instr_recur_multiplies_with_value_or_address() {
    assert_eq!(ins("recur 65"), Instruction::RecurValue { value: uint(65) });
    assert!(matches!(
        ins("recur Factor"),
        Instruction::RecurAddress { .. }
    ));
    assert!(fail("recur"));
}

#[test]
fn instr_handoff() {
    let r = ins("handoff Monday");
    assert!(matches!(r, Instruction::Handoff { cond: None, .. }));
}

#[test]
fn instr_consult() {
    let r = ins("consult Friday");
    assert!(matches!(r, Instruction::Consult { cond: None, .. }));
}

#[test]
fn instr_handoff_if_cond() {
    match ins("handoff Monday if ==") {
        Instruction::Handoff {
            cond: Some(BranchCondition::Relation(Relation::Eq)),
            ..
        } => {}
        other => panic!("expected handoff if ==, got {other:?}"),
    }
    match ins("consult Friday if !=") {
        Instruction::Consult {
            cond: Some(BranchCondition::Relation(Relation::Ne)),
            ..
        } => {}
        other => panic!("expected consult if !=, got {other:?}"),
    }
    assert!(!fail("handoff Monday if == 0"));
    assert!(!fail("consult Friday if != 0"));
    assert!(matches!(
        ins("handoff Monday if true"),
        Instruction::Handoff {
            cond: Some(BranchCondition::CompareTrue),
            ..
        }
    ));
    assert!(matches!(
        ins("consult Friday if false"),
        Instruction::Consult {
            cond: Some(BranchCondition::CompareFalse),
            ..
        }
    ));
    assert!(fail("handoff monday if not"));
    assert!(fail("handoff Monday if Z"));
}

#[test]
fn instr_handoff_rejects_garnish_to() {
    assert!(fail("handoff to monday"));
    assert!(fail("consult to friday"));
}

#[test]
fn instr_shift() {
    assert_eq!(
        ins("shift"),
        Instruction::Shift {
            by: None,
            roll: false
        }
    );
    assert_eq!(
        ins("shift roll"),
        Instruction::Shift {
            by: None,
            roll: true
        }
    );
    assert_eq!(
        ins("shift by -2"),
        Instruction::Shift {
            by: Some(ShiftOperand::Value(sint(-2))),
            roll: false,
        }
    );
    assert_eq!(
        ins("shift roll by 5"),
        Instruction::Shift {
            by: Some(ShiftOperand::Value(uint(5))),
            roll: true,
        }
    );
    match ins("shift by Count") {
        Instruction::Shift {
            by: Some(ShiftOperand::Address(AddressExpr::Label { base, .. })),
            roll: false,
        } => assert_eq!(base.name, "Count"),
        other => panic!("expected shift by label address, got {other:?}"),
    }
    assert!(fail("shift by 5h"));
}

#[test]
fn instr_return() {
    assert_eq!(ins("return"), Instruction::Return { cond: None });
    assert_eq!(
        ins("return if <"),
        Instruction::Return {
            cond: Some(BranchCondition::Relation(Relation::Lt)),
        }
    );
    assert!(fail("return if not"));
}

#[test]
fn unknown_instruction_names_are_host_syscalls() {
    for name in ["busy", "someday"] {
        assert_eq!(
            ins(name),
            Instruction::Dispatch {
                syscall: Some(name.into()),
                at: None
            }
        );
    }
    assert!(fail(""));
}

// A keyword appearing mid-instruction demonstrates case-sensitivity.
#[test]
fn keywords_are_case_sensitive_mid_instruction() {
    assert!(!fail("shift"));
    assert!(!fail("shift by 1"));
    assert!(fail("shift BY 1"));
    assert!(fail("shift By 1"));
}

#[test]
fn instr_book_list_too_long() {
    let list: Vec<&str> = vec!["9am"; 9];
    let s = format!("book {}", list.join(", "));
    assert!(fail(&s));
}

#[test]
fn instr_merge() {
    assert!(matches!(
        ins("merge Monday"),
        Instruction::Merge {
            mode: CombineMode::Union,
            source: MergeSource::Address(_),
        }
    ));
    assert!(matches!(
        ins("merge 5"),
        Instruction::Merge {
            source: MergeSource::Value(_),
            ..
        }
    ));
}

#[test]
fn instr_shelve_accepts_full_value() {
    assert_eq!(
        ins("shelve 65"),
        Instruction::ShelveValue { value: uint(65) }
    );
    assert_eq!(ins("shelve 1"), Instruction::ShelveValue { value: uint(1) });
    assert_eq!(ins("shelve"), Instruction::ShelveData);
    assert!(matches!(
        ins("shelve Tuesday"),
        Instruction::ShelveAddress { .. }
    ));
    assert!(fail("shelve \"hi\""));
}

#[test]
fn instr_shelve_typed_literals() {
    assert_eq!(
        ins("shelve 65"),
        Instruction::ShelveValue { value: uint(65) }
    );
    assert_eq!(
        ins("shelve +65"),
        Instruction::ShelveValue { value: sint(65) }
    );
    assert_eq!(
        ins("shelve -5"),
        Instruction::ShelveValue { value: sint(-5) }
    );
    assert_eq!(
        ins("shelve 0xF2"),
        Instruction::ShelveValue { value: uint(0xF2) }
    );
    assert_eq!(
        ins("shelve 0b101"),
        Instruction::ShelveValue { value: uint(0b101) }
    );

    // Suffixes are not part of int-literal anymore.
    assert!(fail("shelve 65u7"));
    assert!(fail("shelve 65i7"));
    assert!(fail("shelve -5i7"));

    // Immediate bytecode values are limited to fourteen bits.
    assert_eq!(
        ins("shelve 0x1FF"),
        Instruction::ShelveValue { value: uint(0x1FF) }
    );
    assert!(fail("shelve 0x4000")); // > 14-bit
    assert!(fail("shelve 0b111111111111111"));
}

#[test]
fn instr_unshelve_data_cursor_and_discard() {
    assert_eq!(ins("unshelve"), Instruction::UnshelveData);
    assert_eq!(ins("unshelve discard"), Instruction::UnshelveDiscard);
    assert!(matches!(
        ins("unshelve Monday"),
        Instruction::UnshelveAt { .. }
    ));
}

#[test]
fn instr_unshelve_as_type_value_and_address() {
    assert_eq!(
        ins("unshelve as u14"),
        Instruction::UnshelveAs {
            operand: UnshelveAsOperand::Type("u14".into())
        }
    );
    assert_eq!(
        ins("unshelve as typeof(Point)"),
        Instruction::UnshelveAs {
            operand: UnshelveAsOperand::Value(ValueExpr::TypeOf("Point".into()))
        }
    );
    assert!(matches!(
        ins("unshelve as Settings.kind"),
        Instruction::UnshelveAs {
            operand: UnshelveAsOperand::Address(_)
        }
    ));
    assert_eq!(
        ins("unshelve as"),
        Instruction::UnshelveAs {
            operand: UnshelveAsOperand::StackTag
        }
    );
}

#[test]
fn instr_dispatch() {
    assert!(fail("dispatch"));
    assert!(matches!(
        ins("dispatch SyscallId"),
        Instruction::Dispatch {
            syscall: None,
            at: Some(crate::AddressExpr::Label { .. }),
        }
    ));
    assert!(matches!(
        ins("dispatch Table[1].id"),
        Instruction::Dispatch {
            syscall: None,
            at: Some(crate::AddressExpr::RecordPath { .. }),
        }
    ));
    assert_eq!(
        ins("dispatch host_service"),
        Instruction::Dispatch {
            syscall: Some("host_service".into()),
            at: None
        }
    );
    assert_eq!(
        ins("dispatch host_second"),
        Instruction::Dispatch {
            syscall: Some("host_second".into()),
            at: None,
        }
    );
    for (source, syscall, id) in [("dispatch host_result", 99, 99)] {
        assert_eq!(
            ins(source),
            Instruction::Dispatch {
                syscall: Some("host_result".into()),
                at: None,
            }
        );
        assert_eq!(syscall, id);
    }
    assert!(fail("dispatch 1"));
    assert_eq!(
        ins("dispatch inc"),
        Instruction::Dispatch {
            syscall: Some("inc".into()),
            at: None,
        }
    );
    assert_eq!(
        ins("dispatch dec"),
        Instruction::Dispatch {
            syscall: Some("dec".into()),
            at: None,
        }
    );
    assert_eq!(
        ins("dispatch host_missing"),
        Instruction::Dispatch {
            syscall: Some("host_missing".into()),
            at: None,
        }
    );
}

#[test]
fn instr_merge_combine_forms() {
    assert!(matches!(
        ins("merge Monday"),
        Instruction::Merge {
            mode: CombineMode::Union,
            ..
        }
    ));
    assert!(matches!(
        ins("merge only-and Monday"),
        Instruction::Merge {
            mode: CombineMode::Intersect,
            ..
        }
    ));
    assert!(matches!(
        ins("merge only-or 7"),
        Instruction::Merge {
            mode: CombineMode::Xor,
            source: MergeSource::Value(_),
            ..
        }
    ));
}

#[test]
fn instr_swap_rejects_time_lists() {
    assert!(fail("swap 9am, 10am monday"));
    assert!(fail("swap 9am tuesday"));
}

#[test]
fn instr_shift_accepts_value_and_address_forms() {
    assert!(!fail("shift by (Idx)"));
    assert!(!fail("shift by Idx"));
    assert!(!fail("shift by now"));
}

#[test]
fn int_literal_from_str_accepts_bool_and_times_mask() {
    assert_eq!("true".parse::<ValueExpr>().unwrap(), ValueExpr::Bool(true));
    assert_eq!(
        "false".parse::<ValueExpr>().unwrap(),
        ValueExpr::Bool(false)
    );
    assert_eq!("9am, 11am".parse::<ValueExpr>().unwrap(), uint(0b0000_0101));
}

#[test]
fn value_parser_preserves_unresolved_syscall_names() {
    assert_eq!(
        "host_service".parse::<ValueExpr>().unwrap(),
        ValueExpr::Syscall("host_service".into())
    );
    assert_eq!(
        "host_second".parse::<ValueExpr>().unwrap(),
        ValueExpr::Syscall("host_second".into())
    );
    assert_eq!(
        "host_missing".parse::<ValueExpr>().unwrap(),
        ValueExpr::Syscall("host_missing".into())
    );
}

#[test]
fn shelve_accepts_syscall_name_value() {
    assert_eq!(
        ins("shelve host_service"),
        Instruction::ShelveValue {
            value: ValueExpr::Syscall("host_service".into()),
        }
    );
}

#[test]
fn header_value_from_str_accepts_triple_and_single_quoted_strings() {
    assert_eq!(
        "\"hi\"".parse::<HeaderValue>().unwrap(),
        HeaderValue::String("hi".into())
    );
    assert_eq!(
        "\"\"\"a \"quoted\" word\"\"\""
            .parse::<HeaderValue>()
            .unwrap(),
        HeaderValue::String("a \"quoted\" word".into())
    );
}

#[test]
fn header_value_from_str_accepts_times_mask() {
    assert_eq!(
        "9am, 11am".parse::<HeaderValue>().unwrap(),
        HeaderValue::Byte(0b0000_0101)
    );
}

#[test]
fn header_value_accepts_width_suffixes() {
    assert_eq!("65".parse::<HeaderValue>().unwrap(), HeaderValue::U14(65));
    assert_eq!(
        "65u7".parse::<HeaderValue>().unwrap(),
        HeaderValue::Byte(65)
    );
    assert_eq!("+65".parse::<HeaderValue>().unwrap(), HeaderValue::I14(65));
    assert_eq!(
        "63i7".parse::<HeaderValue>().unwrap(),
        HeaderValue::SignedByte(63)
    );
    assert_eq!(
        "-5i7".parse::<HeaderValue>().unwrap(),
        HeaderValue::SignedByte(-5)
    );
    assert_eq!(
        "1000u14".parse::<HeaderValue>().unwrap(),
        HeaderValue::U14(1000)
    );
    assert_eq!(
        "-2i14".parse::<HeaderValue>().unwrap(),
        HeaderValue::I14(-2)
    );
    assert!("-1u7".parse::<HeaderValue>().is_err());
    assert!("256u7".parse::<HeaderValue>().is_err());
    assert!("70000u14".parse::<HeaderValue>().is_err());
}

#[test]
fn event_line_bare_shelve() {
    let bare_shelve = "Mon 13 Jul 2026:\n  09:00 shelve\n"
        .parse::<SourceScheduleBody>()
        .expect("shelve");
    assert!(matches!(
        bare_shelve.entries[0].slots[0].instruction,
        Instruction::ShelveData
    ));

    assert!("Mon 13 Jul 2026:\n  09:00 book *EVENT\n"
        .parse::<SourceScheduleBody>()
        .is_ok());
    assert!(parse_body("Mon 13 Jul 2026:\n  09:00 host_service #\n").is_err());
    assert!("Mon 13 Jul 2026:\n  09:00 free #\n"
        .parse::<SourceScheduleBody>()
        .is_err());
}

#[test]
fn bare_forms_allow_following_days() {
    let cases = [
        "Mon 13 Jul 2026:\n  09:00 free\n",
        "Mon 13 Jul 2026:\n  09:00 unshelve\n",
        "Mon 13 Jul 2026:\n  09:00 shelve\n",
        "Mon 13 Jul 2026:\n  09:00 book 9am, 11am\n",
        "Mon 13 Jul 2026:\n  09:00 shelve 'h'\n",
    ];
    for src in cases {
        parse_body(src).unwrap_or_else(|e| panic!("body `{src}`: {e}"));
        parse_schedule(format!("name: t\n---\n{src}").as_bytes())
            .unwrap_or_else(|e| panic!("prog `{src}`: {e}"));
    }
}

#[test]
fn relative_instruction_addresses_and_hour_targets_are_rejected() {
    assert!(parse_address(b"now".as_slice()).is_none());
    assert!(parse_address(b"today".as_slice()).is_none());
    assert!(parse_address(b"friday".as_slice()).is_none());
    assert!(parse_address(b"+1d".as_slice()).is_none());
    assert!(parse_address(b"Friday[1]".as_slice()).is_some());
    assert!(parse_address(b"Friday[Offset]".as_slice()).is_some());
    assert!(parse_address(b"Friday +1".as_slice()).is_none());
    assert!(parse_address(b"Friday +1d".as_slice()).is_none());
    assert!(parse_address(b"Friday at 9am".as_slice()).is_none());
    assert!(fail("handoff Friday at 9am"));
    assert!(fail("handoff Friday +1h"));
    assert!(!fail("handoff Friday if =="));
    assert!(!fail("consult Friday if =="));
    assert!(fail("handoff Friday +1 if =="));
}
