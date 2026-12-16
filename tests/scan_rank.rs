mod support;

use std::fs;
use std::path::Path;
use support::{run, text};
use tempfile::tempdir;

fn write(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

fn kept_paths(stderr: &str) -> Vec<&str> {
    stderr
        .lines()
        .filter_map(|line| line.strip_prefix("kept\t"))
        .map(|rest| rest.split('\t').next().unwrap())
        .collect()
}

fn position(kept: &[&str], name: &str) -> usize {
    kept.iter().position(|path| *path == name).unwrap()
}

#[test]
fn scan_rules_and_order() {
    let directory = tempdir().unwrap();
    let root = directory.path().join("repo");
    fs::create_dir_all(&root).unwrap();

    write(&root.join(".gitignore"), b"*.tmp\n!keep.tmp\n");
    write(&root.join("src/.gitignore"), b"local.rs\n");
    write(&root.join(".git/config"), b"");
    write(&root.join("drop.tmp"), b"");
    write(&root.join("src/local.rs"), b"ignored\n");
    write(&root.join("keep.tmp"), b"");
    write(&root.join("src/a.rs"), b"abc\n");
    write(&root.join("src/b.rs"), b"xyz\n");
    write(&root.join("blob"), &[0, b'a', b'b', b'c']);
    write(&root.join("huge"), &vec![0_u8; 65]);
    #[cfg(unix)]
    std::os::unix::fs::symlink("..", root.join("src/loop")).unwrap();

    let output = directory.path().join("scan.md");
    let result = run(
        &root,
        &[
            "-b",
            "32k",
            "--max-file-bytes",
            "64",
            "-e",
            "src/b.rs",
            "-e",
            "./src/b.rs",
            "-o",
            output.to_str().unwrap(),
        ],
    );
    assert_eq!(result.status.code(), Some(0));
    assert!(result.stdout.is_empty());

    let stderr = text(&result.stderr);
    let lines: Vec<&str> = stderr.lines().collect();
    let summary: Vec<&str> = lines[0].split('\t').collect();
    assert_eq!(summary[0], "summary");
    assert_eq!(summary[1], "cl100k_base");
    assert_eq!(summary[2], "32000");
    assert_eq!(summary[4], "7");
    assert_eq!(summary[5], "5");
    assert_eq!(summary[6], "2");
    assert_eq!(summary[7], "2");

    let kept: Vec<&str> = lines[1..6]
        .iter()
        .map(|line| line.split('\t').nth(1).unwrap())
        .collect();
    assert_eq!(
        kept,
        vec![
            "src/b.rs",
            "src/a.rs",
            "src/.gitignore",
            "keep.tmp",
            ".gitignore"
        ]
    );
    assert_eq!(lines[6], "omitted\tblob\tbinary\t4");
    assert_eq!(lines[7], "omitted\thuge\ttoo_large\t65");
    assert!(!stderr.contains(".git/config"));
    assert!(!stderr.contains("drop.tmp"));
    assert!(!stderr.contains("src/loop"));

    let ignored_entry = run(&root, &["-b", "32k", "-e", "src/local.rs"]);
    assert_eq!(ignored_entry.status.code(), Some(2));
    assert!(ignored_entry.stdout.is_empty());
    assert!(text(&ignored_entry.stderr).contains("src/local.rs"));
}

#[test]
fn invalid_gitignore_is_runtime_error() {
    let directory = tempdir().unwrap();
    write(&directory.path().join(".gitignore"), b"[z-a]\n");
    let result = run(directory.path(), &["-b", "32k"]);
    assert_eq!(result.status.code(), Some(3));
    assert!(result.stdout.is_empty());
    assert!(!text(&result.stderr).is_empty());
}

#[test]
fn content_edges() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    write(&root.join("empty"), b"");
    write(&root.join("dot.env"), b"x\n");
    write(&root.join("bad"), &[0xff]);
    write(&root.join("nul"), &[0, 1]);
    write(&root.join("exact"), &vec![b'a'; 64]);
    write(&root.join("big"), &vec![b'a'; 65]);
    write(&root.join("crlf"), b"a\r\nb\rc");

    let result = run(root, &["-b", "64k", "--max-file-bytes", "64"]);
    assert_eq!(result.status.code(), Some(0));
    let stderr = text(&result.stderr);
    let summary: Vec<&str> = stderr.lines().next().unwrap().split('\t').collect();
    assert_eq!(summary[4], "7");
    assert_eq!(summary[5], "4");
    assert_eq!(summary[6], "3");

    let kept = kept_paths(stderr);
    assert_eq!(kept, vec!["empty", "dot.env", "crlf", "exact"]);
    assert!(stderr.contains("omitted\tbad\tbinary\t1"));
    assert!(stderr.contains("omitted\tbig\ttoo_large\t65"));
    assert!(stderr.contains("omitted\tnul\tbinary\t2"));
}

#[test]
fn ranking_and_deep_ignore() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    write(&root.join(".gitignore"), b"*.log\n");
    write(&root.join("src/.gitignore"), b"!keep.log\n");
    write(&root.join("src/keep.log"), b"x\n");
    write(&root.join("drop.log"), b"x\n");
    write(&root.join("Cargo.toml"), b"x\n");
    write(&root.join("src/a/main.rs"), b"x\n");
    write(&root.join("src/a/z.rs"), &vec![b'z'; 20]);
    write(&root.join("src/b/x.rs"), b"x\n");
    write(&root.join("src/a/a.rs"), b"x\n");
    write(&root.join("src/a/b.rs"), b"x\n");
    write(&root.join("src/c.ts"), b"x\n");
    write(&root.join("tests/y.rs"), b"x\n");
    write(&root.join("README.md"), b"x\n");
    write(&root.join("vendor/tests/x.rs"), b"x\n");

    let result = run(root, &["-b", "64k", "-e", "src/a/main.rs"]);
    assert_eq!(result.status.code(), Some(0));
    let kept = kept_paths(text(&result.stderr));
    assert!(!kept.contains(&"drop.log"));
    assert!(kept.contains(&"src/keep.log"));

    let a = position(&kept, "src/a/a.rs");
    let b = position(&kept, "src/a/b.rs");
    let z = position(&kept, "src/a/z.rs");
    let c = position(&kept, "src/c.ts");
    let x = position(&kept, "src/b/x.rs");
    assert!(a < b && b < z && z < c && c < x);
    assert_eq!(kept[0], "src/a/main.rs");
    assert!(position(&kept, "Cargo.toml") < a);
    assert!(position(&kept, "tests/y.rs") > x);
    assert!(position(&kept, "README.md") > position(&kept, "tests/y.rs"));
    assert!(
        position(&kept, "vendor/tests/x.rs")
            > position(&kept, "README.md")
    );
}

#[cfg(unix)]
#[test]
fn unix_paths() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let directory = tempdir().unwrap();
    let root = directory.path();
    let bad_name = OsString::from_vec(b"bad\xff".to_vec());
    fs::write(root.join(bad_name), b"x\n").unwrap();
    let invalid = run(root, &["-b", "32k"]);
    assert_eq!(invalid.status.code(), Some(3));
    assert!(invalid.stdout.is_empty());

    let second = tempdir().unwrap();
    let root2 = second.path();
    fs::write(root2.join("a\\b.rs"), b"x\n").unwrap();
    let literal = run(root2, &["-b", "32k", "-e", r"a\b.rs"]);
    assert_eq!(literal.status.code(), Some(0));
    assert!(text(&literal.stdout).contains("a%5Cb.rs"));
}

#[cfg(windows)]
#[test]
fn windows_entries() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    write(&root.join("src/main.rs"), b"x\n");
    let backslash = run(root, &["-b", "32k", "-e", r"src\main.rs"]);
    assert_eq!(backslash.status.code(), Some(0));
    let drive = run(root, &["-b", "32k", "-e", r"C:\x"]);
    assert_eq!(drive.status.code(), Some(2));
    let unc = run(root, &["-b", "32k", "-e", r"\\server\share"]);
    assert_eq!(unc.status.code(), Some(2));
}
