use crate::cli::Format;
use std::fmt::Write as _;

const HEX: &[u8; 16] = b"0123456789ABCDEF";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    TooLarge,
    Binary,
    Budget,
}

impl Reason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::Binary => "binary",
            Self::Budget => "budget",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text(String),
    Omitted(Reason),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRec {
    pub rel: String,
    pub size: u64,
    pub content: Content,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmitItem {
    pub rel_path: String,
    pub reason: Reason,
    pub original_bytes: u64,
}

pub fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for ch in path.chars() {
        if ch.is_ascii() {
            if ch.is_ascii_alphanumeric() || matches!(ch, '/' | '.' | '_' | '-') {
                out.push(ch);
            } else {
                push_percent(&mut out, ch as u8);
            }
        } else if ch.is_control() || ch == '\u{2028}' || ch == '\u{2029}' {
            let mut buffer = [0_u8; 4];
            for &byte in ch.encode_utf8(&mut buffer).as_bytes() {
                push_percent(&mut out, byte);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn push_percent(out: &mut String, byte: u8) {
    out.push('%');
    out.push(HEX[(byte >> 4) as usize] as char);
    out.push(HEX[(byte & 0x0f) as usize] as char);
}

fn push_xml_escaped(out: &mut String, value: &str, attribute: bool) {
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
}

fn fence_len(text: &str) -> usize {
    let (mut longest, mut run) = (0_usize, 0_usize);
    for byte in text.bytes() {
        if byte == b'`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    (longest + 1).max(3)
}

fn push_tree(out: &mut String, format: Format, rel: &str) {
    let path = encode_path(rel);
    match format {
        Format::Markdown => {
            out.push_str("- `");
            out.push_str(&path);
            out.push_str("`\n");
        }
        Format::Xml => {
            out.push_str("<path>");
            push_xml_escaped(out, &path, false);
            out.push_str("</path>\n");
        }
    }
}

fn push_file(out: &mut String, format: Format, rel: &str, text: &str) {
    let path = encode_path(rel);
    match format {
        Format::Markdown => {
            out.push_str("### `");
            out.push_str(&path);
            out.push_str("`\n");
            let fence = "`".repeat(fence_len(text));
            out.push_str(&fence);
            out.push('\n');
            out.push_str(text);
            out.push_str(&fence);
            out.push('\n');
        }
        Format::Xml => {
            out.push_str("<file path=\"");
            push_xml_escaped(out, &path, true);
            out.push_str("\">");
            push_xml_escaped(out, text, false);
            out.push_str("</file>\n");
        }
    }
}

fn push_title(out: &mut String, format: Format, total: usize, shown: usize) {
    match format {
        Format::Markdown => {
            write!(out, "## Omitted (total={total} shown={shown})\n").unwrap();
        }
        Format::Xml => {
            write!(out, "<omitted total=\"{total}\" shown=\"{shown}\">\n").unwrap();
        }
    }
}

fn push_item(out: &mut String, format: Format, item: &OmitItem) {
    let path = encode_path(&item.rel_path);
    let reason = item.reason.as_str();
    let bytes = item.original_bytes;
    match format {
        Format::Markdown => {
            writeln!(out, "- `{path}` {reason} {bytes}").unwrap();
        }
        Format::Xml => {
            out.push_str("<item path=\"");
            push_xml_escaped(out, &path, true);
            out.push_str("\" reason=\"");
            out.push_str(reason);
            out.push_str("\" bytes=\"");
            out.push_str(&bytes.to_string());
            out.push_str("\"/>\n");
        }
    }
}

pub fn prefix(format: Format) -> &'static str {
    match format {
        Format::Markdown => "# repopack\n## Tree\n",
        Format::Xml => "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<repopack>\n<tree>\n",
    }
}

pub fn middle(format: Format) -> &'static str {
    match format {
        Format::Markdown => "## Files\n",
        Format::Xml => "</tree>\n<files>\n",
    }
}

pub fn after_files(format: Format) -> &'static str {
    match format {
        Format::Markdown => "",
        Format::Xml => "</files>\n",
    }
}

pub fn suffix(format: Format) -> &'static str {
    match format {
        Format::Markdown => "",
        Format::Xml => "</omitted>\n</repopack>\n",
    }
}

pub fn tree_line(format: Format, rel: &str) -> String {
    let mut out = String::new();
    push_tree(&mut out, format, rel);
    out
}

pub fn file_block(format: Format, rel: &str, text: &str) -> String {
    let mut out = String::new();
    push_file(&mut out, format, rel, text);
    out
}

pub fn title_line(format: Format, total: usize, shown: usize) -> String {
    let mut out = String::new();
    push_title(&mut out, format, total, shown);
    out
}

pub fn item_line(format: Format, item: &OmitItem) -> String {
    let mut out = String::new();
    push_item(&mut out, format, item);
    out
}

pub fn render(
    format: Format,
    files: &[FileRec],
    kept: &[usize],
    omitted: &[OmitItem],
    total: usize,
    shown: usize,
) -> String {
    let mut out = String::new();
    out.push_str(prefix(format));
    for &index in kept {
        push_tree(&mut out, format, &files[index].rel);
    }
    out.push_str(middle(format));
    for &index in kept {
        let text = match &files[index].content {
            Content::Text(text) => text.as_str(),
            Content::Omitted(_) => "",
        };
        push_file(&mut out, format, &files[index].rel, text);
    }
    out.push_str(after_files(format));
    push_title(&mut out, format, total, shown);
    for item in omitted.iter().take(shown) {
        push_item(&mut out, format, item);
    }
    out.push_str(suffix(format));
    out
}
