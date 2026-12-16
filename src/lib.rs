#![forbid(unsafe_code)]

pub mod cli;
pub mod error;
pub mod output;
pub mod rank;
pub mod render;
pub mod report;
pub mod scan;
pub mod select;
pub mod tokens;

use clap::Parser;
use crate::cli::Cli;
use crate::error::{Error, Result};
use std::collections::HashSet;
use std::ffi::OsString;

struct Package {
    document: String,
    report: String,
}

pub fn run() -> i32 {
    run_from(std::env::args_os())
}

pub fn run_from<I, T>(args: I) -> i32
where
    I: IntoIterator<Item = T>,
    T: Into<OsString>,
{
    let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(error) => return clap_status(error),
    };
    let counter: fn(&str) -> Result<u64> = tokens::count_tokens;
    match execute_config(&cli, &counter) {
        Ok(()) => 0,
        Err(error) => {
            error.emit_stderr();
            error.exit_code()
        }
    }
}

fn clap_status(error: clap::Error) -> i32 {
    let code = error.exit_code();
    if let Err(problem) = error.print() {
        Error::runtime(format!("write output failed: {problem}")).emit_stderr();
        return 3;
    }
    code
}

fn execute_config(cli: &Cli, count: &dyn Fn(&str) -> Result<u64>) -> Result<()> {
    let package = generate_package(cli, count)?;
    output::deliver(cli, package.document.as_bytes())?;
    output::emit_report(package.report.as_bytes())
}

fn generate_package(cli: &Cli, count: &dyn Fn(&str) -> Result<u64>) -> Result<Package> {
    let entries = scan::normalize_entries(&cli.entry).map_err(Error::usage)?;
    let root = scan::resolve_root(&cli.root).map_err(Error::runtime)?;
    let raw = scan::collect(&root).map_err(Error::runtime)?;
    {
        let universe: HashSet<&str> = raw.iter().map(|file| file.rel.as_str()).collect();
        for entry in &entries {
            if !universe.contains(entry.as_str()) {
                return Err(Error::usage(format!(
                    "entry {entry:?}: missing, ignored, or not a regular file"
                )));
            }
        }
    }
    let files = scan::classify_all(raw, cli.max_file_bytes).map_err(Error::runtime)?;
    let order = rank::order(&files, &entries);
    let chosen = select::select_repository(cli.format, &files, &order, cli.budget, count)?;
    let report = report::manifest(
        cli.budget,
        chosen.total,
        &files,
        &chosen.kept,
        &chosen.omitted,
        chosen.shown,
    );
    Ok(Package {
        document: chosen.body,
        report,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Format;

    #[test]
    fn internal_failure() {
        let base = std::env::temp_dir().join(format!(
            "repopack-internal-failure-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let root = base.join("repo");
        std::fs::create_dir(&root).unwrap();
        let output = base.join("out.md");

        let cli = Cli {
            root,
            budget: 32_000,
            entry: Vec::new(),
            format: Format::Markdown,
            max_file_bytes: 1_048_576,
            output: output.clone(),
        };
        let failing = |_: &str| Err(Error::internal("injected token counting failure"));

        let error = execute_config(&cli, &failing).unwrap_err();
        assert_eq!(error.exit_code(), 5);
        assert!(!output.exists());

        let _ = std::fs::remove_dir_all(&base);
    }
}
