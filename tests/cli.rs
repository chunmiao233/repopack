mod support;

use std::fs;
use support::{run, run_args, text};
use tempfile::tempdir;

#[test]
fn cli_surface_and_errors() {
    let help = run_args(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    let help_text = text(&help.stdout);
    assert!(help_text.contains("repopack . --budget 32k --entry src/main.rs"));
    assert!(help_text.contains("cl100k_base"));
    assert!(help_text.contains("Exit codes"));

    let version = run_args(&["--version"]);
    assert_eq!(version.status.code(), Some(0));
    assert_eq!(
        text(&version.stdout),
        format!("repopack {}\n", env!("CARGO_PKG_VERSION"))
    );

    let directory = tempdir().unwrap();
    let root = directory.path();

    let missing_budget = run(root, &[]);
    assert_eq!(missing_budget.status.code(), Some(2));
    assert!(missing_budget.stdout.is_empty());

    let zero_budget = run(root, &["-b", "0"]);
    assert_eq!(zero_budget.status.code(), Some(2));

    let bad_entry = run(root, &["-b", "32k", "-e", "../x"]);
    assert_eq!(bad_entry.status.code(), Some(2));
    assert!(bad_entry.stdout.is_empty());

    let missing_root = run_args(&[
        directory.path().join("missing").to_str().unwrap(),
        "-b",
        "32k",
    ]);
    assert_eq!(missing_root.status.code(), Some(3));

    let fail_output = root.join("fail.md");
    let tiny = run(
        root,
        &["-b", "1", "-o", fail_output.to_str().unwrap()],
    );
    assert_eq!(tiny.status.code(), Some(4));
    assert!(tiny.stdout.is_empty());
    assert!(!fail_output.exists());
    assert!(text(&tiny.stderr).starts_with("budget=1 required="));

    for (suffix, expanded) in [("64k", 64_000_u64), ("128K", 128_000_u64)] {
        let result = run(root, &["-b", suffix]);
        assert_eq!(result.status.code(), Some(0));
        let summary = text(&result.stderr).lines().next().unwrap().to_string();
        let fields: Vec<&str> = summary.split('\t').collect();
        let expected = expanded.to_string();
        assert_eq!(fields[0], "summary");
        assert_eq!(fields[1], "cl100k_base");
        assert_eq!(fields[2], expected);
        assert_eq!(fields[4], "0");
        assert_eq!(fields[5], "0");
        assert_eq!(fields[6], "0");
        assert_eq!(fields[7], "0");
    }

    let duplicate = run(root, &["-b", "1k", "-b", "2k"]);
    assert_eq!(duplicate.status.code(), Some(2));

    let overflow = run(root, &["-b", "2147484k"]);
    assert_eq!(overflow.status.code(), Some(2));

    let bad_format = run(root, &["-b", "32k", "-f", "XML"]);
    assert_eq!(bad_format.status.code(), Some(2));

    let bad_max = run(root, &["-b", "32k", "--max-file-bytes", "0"]);
    assert_eq!(bad_max.status.code(), Some(2));

    let existing = root.join("existing.md");
    fs::write(&existing, b"KEEP").unwrap();
    let collision = run(
        root,
        &["-b", "32k", "-o", existing.to_str().unwrap()],
    );
    assert_eq!(collision.status.code(), Some(3));
    assert!(collision.stdout.is_empty());
    assert_eq!(fs::read(&existing).unwrap(), b"KEEP");

    let bad_output = root.join("missing-parent").join("out.md");
    let write_failure = run(
        root,
        &["-b", "32k", "-o", bad_output.to_str().unwrap()],
    );
    assert_eq!(write_failure.status.code(), Some(3));
    assert!(!bad_output.exists());
}
