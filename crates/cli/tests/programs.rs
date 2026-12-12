use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use rstest::rstest;

#[rstest]
fn runs_language_fixture(#[files("../../tests/**/*.9t5")] path: PathBuf) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_9to5"));
    command
        .arg("run")
        .arg(&path)
        .args(["--max-steps", "10000"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let syscalls = path.ends_with("instructions/syscalls.9t5");
    command.stdin(if syscalls {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    let mut child = command.spawn().expect("start 9to5 run");
    if syscalls {
        child.stdin.take().unwrap().write_all(b"hello\n").unwrap();
    }
    let output = child.wait_with_output().expect("collect 9to5 output");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let diagnostic = format!(
        "{}: {}\nstdout: {stdout:?}\nstderr: {stderr}",
        path.display(),
        output.status
    );

    if path.parent().is_some_and(|dir| dir.ends_with("faults")) {
        let expected = match path.file_stem().and_then(|name| name.to_str()) {
            Some("on-code-label") => "on cannot target a label with instructions",
            Some("record-index-out-of-range") => "array index is out of range",
            Some("stack-underflow") => "needs another Any input, but the stack is empty",
            _ => panic!("missing expected diagnostic for {}", path.display()),
        };
        assert_eq!(output.status.code(), Some(1), "{diagnostic}");
        assert!(stderr.contains(expected), "{diagnostic}");
    } else {
        assert!(output.status.success(), "{diagnostic}");
        assert!(stderr.is_empty(), "{diagnostic}");
        assert!(
            stdout.lines().any(|line| line.starts_with("PASS: ")),
            "{diagnostic}"
        );
        assert!(!stdout.contains("FAIL:"), "{diagnostic}");
        if syscalls {
            assert_eq!(stdout, "hello\nPASS: dispatch\n", "{diagnostic}");
        }
    }
}
