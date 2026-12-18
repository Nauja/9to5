use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rstest::rstest;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PublicExampleTest {
    max_steps: u64,
    #[serde(default)]
    stdin: Option<String>,
    #[serde(default)]
    stdin_file: Option<PathBuf>,
    stdout: String,
    stderr: String,
    exit_code: i32,
}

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

#[rstest]
fn runs_public_example(#[files("../../public/examples/*.test.yml")] test_path: PathBuf) {
    let test: PublicExampleTest = serde_norway::from_str(
        &std::fs::read_to_string(&test_path).expect("read public example test"),
    )
    .unwrap_or_else(|error| panic!("{}: {error}", test_path.display()));
    let file_name = test_path
        .file_name()
        .and_then(|name| name.to_str())
        .expect("UTF-8 test filename");
    let slug = file_name
        .strip_suffix(".test.yml")
        .expect("public example test filename ends in .test.yml");
    assert!(
        test.stdin.is_none() || test.stdin_file.is_none(),
        "{} must use either stdin or stdin_file, not both",
        test_path.display()
    );
    let stdin = test.stdin.map(String::into_bytes).or_else(|| {
        test.stdin_file.map(|path| {
            let path = test_path
                .parent()
                .expect("test file has a parent")
                .join(path);
            std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        })
    });
    let program = PathBuf::from("public/examples").join(slug);
    let root = workspace_root();
    let mut command = Command::new(env!("CARGO_BIN_EXE_9to5"));
    command
        .current_dir(&root)
        .env("NINETO5_HOME", &root)
        .arg("run")
        .arg(&program)
        .args(["--max-steps", &test.max_steps.to_string()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    command.stdin(if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    let mut child = command.spawn().expect("start public example");
    if let Some(stdin) = stdin {
        child
            .stdin
            .take()
            .expect("piped stdin")
            .write_all(&stdin)
            .expect("write public example stdin");
    }
    let output = child
        .wait_with_output()
        .expect("collect public example output");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let diagnostic = format!(
        "{} ({}):\nstdout: {stdout:?}\nstderr: {stderr:?}",
        program.display(),
        output.status
    );

    assert_eq!(output.status.code(), Some(test.exit_code), "{diagnostic}");
    assert_eq!(stdout, test.stdout, "{diagnostic}");
    assert_eq!(stderr, test.stderr, "{diagnostic}");
}

#[test]
fn every_top_level_public_program_has_a_test_file() {
    let examples = workspace_root().join("public/examples");
    for entry in std::fs::read_dir(&examples).expect("read public examples") {
        let path = entry.expect("read public example entry").path();
        let extension = path.extension().and_then(|extension| extension.to_str());
        if matches!(extension, Some("9t5" | "bf" | "ook"))
            && !(extension == Some("9t5")
                && matches!(
                    path.file_name().and_then(|name| name.to_str()),
                    Some("blink.9t5" | "pico-time.9t5" | "time.9t5")
                ))
        {
            let file_name = path.file_name().and_then(|name| name.to_str()).unwrap();
            let companion = path.with_file_name(format!("{file_name}.test.yml"));
            assert!(
                companion.is_file(),
                "{} is missing its companion test file {}",
                path.display(),
                companion.display()
            );
        }
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("resolve workspace root")
}
