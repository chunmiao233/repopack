#![allow(dead_code)]
use std::path::Path;
use std::process::{Command, Output};

pub fn run_args(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_repopack"))
        .args(args)
        .output()
        .unwrap()
}

pub fn run(root: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_repopack"));
    command.arg(root).args(args);
    command.output().unwrap()
}

pub fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}
