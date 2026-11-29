#![cfg(all(feature = "parser", feature = "yaml"))]

use std::fs;
use std::path::PathBuf;

use nineto5_ast::{dump::format_schedule, parser::parse_schedule};
use rstest::rstest;

#[rstest]
fn public_example_formatting_preserves_the_schedule(
    #[files("../../public/examples/**/*.9t5")] path: PathBuf,
) {
    let source =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let original = parse_schedule(source.as_bytes())
        .unwrap_or_else(|error| panic!("{}: could not parse original: {error}", path.display()));

    let formatted = format_schedule(&source)
        .unwrap_or_else(|error| panic!("{}: could not format: {error}", path.display()));
    let roundtrip = parse_schedule(formatted.as_bytes()).unwrap_or_else(|error| {
        panic!(
            "{}: could not parse formatted source: {error}",
            path.display()
        )
    });

    assert_eq!(
        roundtrip,
        original,
        "formatting changed the parsed schedule in {}",
        path.display()
    );
    assert_eq!(
        format_schedule(&formatted).expect("formatted source should format again"),
        formatted,
        "formatter output is not stable for {}",
        path.display()
    );
}
