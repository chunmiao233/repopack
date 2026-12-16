use clap::{Parser, ValueEnum};
use std::path::PathBuf;

const HELP: &str = "\
Examples:
  repopack . --budget 32k --entry src/main.rs

Budget: ASCII decimal N with an optional single k or K suffix (multiplier 1000).
Expanded budget range: 1..2147483647. Default max file size: 1048576 bytes.
Defaults: ROOT=., FORMAT=markdown, MAX_FILE_BYTES=1048576, OUTPUT=- (stdout).
The document is written to stdout or --output FILE. On success the complete TSV
manifest is written separately to stderr. Token counts use cl100k_base and count
only the delivered document; reserve extra room for system prompts, questions,
and model replies.
Exit codes: 0 success/help/version, 2 CLI or entry error, 3 root/scan/read/output
error, 4 minimum document exceeds budget, 5 tokenizer or internal consistency error.
";

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Markdown,
    Xml,
}

#[derive(Debug, Parser)]
#[command(
    name = "repopack",
    version,
    about = "Pack repository text under an exact cl100k_base token budget",
    after_help = HELP,
    color = clap::ColorChoice::Never
)]
pub struct Cli {
    #[arg(value_name = "ROOT", default_value = ".")]
    pub root: PathBuf,

    #[arg(
        short = 'b',
        long = "budget",
        value_name = "N[k]",
        value_parser = parse_budget
    )]
    pub budget: u64,

    #[arg(
        short = 'e',
        long = "entry",
        value_name = "PATH",
        action = clap::ArgAction::Append
    )]
    pub entry: Vec<String>,

    #[arg(
        short = 'f',
        long = "format",
        value_name = "FORMAT",
        value_enum,
        default_value = "markdown"
    )]
    pub format: Format,

    #[arg(
        long = "max-file-bytes",
        value_name = "N",
        default_value = "1048576",
        value_parser = parse_max_file_bytes
    )]
    pub max_file_bytes: u64,

    #[arg(
        short = 'o',
        long = "output",
        value_name = "FILE",
        default_value = "-"
    )]
    pub output: PathBuf,
}

fn parse_decimal(value: &str) -> Result<u64, String> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("expected ASCII decimal digits without sign or separators".to_string());
    }
    value
        .parse::<u64>()
        .map_err(|_| "number is out of range".to_string())
}

fn parse_budget(value: &str) -> Result<u64, String> {
    let (digits, multiplier) = if matches!(value.as_bytes().last(), Some(b'k') | Some(b'K')) {
        (&value[..value.len() - 1], 1000_u64)
    } else {
        (value, 1_u64)
    };
    let number = parse_decimal(digits)?;
    let expanded = number
        .checked_mul(multiplier)
        .ok_or_else(|| "budget overflow".to_string())?;
    if !(1..=2_147_483_647).contains(&expanded) {
        return Err("budget must be between 1 and 2147483647".to_string());
    }
    Ok(expanded)
}

fn parse_max_file_bytes(value: &str) -> Result<u64, String> {
    let parsed = parse_decimal(value)?;
    if !(1..=16_777_216).contains(&parsed) {
        return Err("max-file-bytes must be between 1 and 16777216".to_string());
    }
    Ok(parsed)
}
