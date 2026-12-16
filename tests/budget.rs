mod support;

use std::fs;
use std::process::Output;
use support::{run, text};
use tempfile::tempdir;

fn fields(output: &Output) -> Vec<String> {
    text(&output.stderr)
        .lines()
        .next()
        .unwrap()
        .split('\t')
        .map(str::to_string)
        .collect()
}

fn token_count(value: &str) -> u64 {
    tiktoken_rs::cl100k_base()
        .unwrap()
        .encode_ordinary(value)
        .len() as u64
}

#[test]
fn fit_and_budget_omission() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    let large = "large entry must not be truncated\n".repeat(500);
    fs::write(root.join("first.rs"), large).unwrap();
    fs::write(root.join("next.rs"), b"ok\n").unwrap();

    let result = run(root, &["-b", "256", "-e", "first.rs"]);
    assert_eq!(result.status.code(), Some(0));
    let body = text(&result.stdout);
    assert!(!body.contains("large entry must not be truncated"));
    let summary = fields(&result);
    assert_eq!(summary[4], "2");
    assert_eq!(summary[5], "1");
    assert_eq!(summary[6], "1");
    let measured = token_count(body);
    assert_eq!(summary[3], measured.to_string());
    assert!(measured <= 256);
    let stderr = text(&result.stderr);
    assert!(stderr.contains("kept\tnext.rs\t"));
    assert!(stderr.contains("omitted\tfirst.rs\tbudget\t"));
}

#[test]
fn exact_and_one_below_for_both_formats() {
    for format in [None, Some("xml")] {
        let directory = tempdir().unwrap();
        let root = directory.path();
        fs::write(root.join("a.rs"), b"fn x() {} <|endoftext|>\n").unwrap();

        let mut big_args = vec!["-b", "100000"];
        if let Some(format) = format {
            big_args.extend(["-f", format]);
        }
        let big = run(root, &big_args);
        assert_eq!(big.status.code(), Some(0));
        let total = token_count(text(&big.stdout));
        let total_text = total.to_string();

        let mut exact_args = vec!["-b", total_text.as_str()];
        if let Some(format) = format {
            exact_args.extend(["-f", format]);
        }
        let exact = run(root, &exact_args);
        assert_eq!(exact.status.code(), Some(0));
        assert!(text(&exact.stderr).contains("kept\ta.rs\t"));

        let low_text = (total - 1).to_string();
        let mut low_args = vec!["-b", low_text.as_str()];
        if let Some(format) = format {
            low_args.extend(["-f", format]);
        }
        let low = run(root, &low_args);
        assert_eq!(low.status.code(), Some(0));
        let stderr = text(&low.stderr);
        assert!(!stderr.contains("kept\ta.rs\t"));
        assert!(stderr.contains("omitted\ta.rs\tbudget\t"));
    }
}

#[test]
fn empty_skeleton_boundary() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    let big = run(root, &["-b", "100000"]);
    assert_eq!(big.status.code(), Some(0));
    let required = token_count(text(&big.stdout));
    let required_text = required.to_string();

    let exact = run(root, &["-b", required_text.as_str()]);
    assert_eq!(exact.status.code(), Some(0));

    let low_text = (required - 1).to_string();
    let low = run(root, &["-b", low_text.as_str()]);
    assert_eq!(low.status.code(), Some(4));
    assert!(low.stdout.is_empty());
    assert_eq!(
        text(&low.stderr),
        format!("budget={} required={required}\n", required - 1)
    );
}

#[test]
fn many_omissions_keep_manifest_complete() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    for index in 0..120 {
        fs::write(root.join(format!("f{index:03}.txt")), b"").unwrap();
    }

    let result = run(root, &["-b", "200"]);
    assert_eq!(result.status.code(), Some(0));
    let summary = fields(&result);
    assert_eq!(summary[4], "120");
    let omitted = summary[6].parse::<usize>().unwrap();
    let shown = summary[7].parse::<usize>().unwrap();
    assert!(omitted > 0);
    assert!(shown < omitted);

    let stderr = text(&result.stderr);
    let listed = stderr
        .lines()
        .filter(|line| line.starts_with("omitted\t"))
        .count();
    assert_eq!(listed, omitted);
    assert!(text(&result.stdout).contains(&format!(
        "## Omitted (total={omitted} shown={shown})"
    )));
}
