use roxmltree::Document;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug)]
enum Kind {
    Text(String, u64),
    TooLarge(u64),
    Binary(u64),
}

struct Product {
    tree: Vec<String>,
    files: Vec<(String, String)>,
    omitted: Vec<(String, String, u64)>,
}

struct Report {
    summary: Vec<String>,
    kept: Vec<(String, u64)>,
    omitted: Vec<(String, String, u64)>,
}

const HEX: &[u8; 16] = b"0123456789ABCDEF";

fn encode_path(path: &str) -> String {
    let mut out = String::new();
    for character in path.chars() {
        if character.is_ascii() {
            if character.is_ascii_alphanumeric()
                || matches!(character, '/' | '.' | '_' | '-')
            {
                out.push(character);
            } else {
                escape_byte(&mut out, character as u8);
            }
        } else if character.is_control()
            || character == '\u{2028}'
            || character == '\u{2029}'
        {
            let mut buffer = [0_u8; 4];
            for &byte in character.encode_utf8(&mut buffer).as_bytes() {
                escape_byte(&mut out, byte);
            }
        } else {
            out.push(character);
        }
    }
    out
}

fn escape_byte(out: &mut String, byte: u8) {
    out.push('%');
    out.push(HEX[((byte >> 4) & 0x0f) as usize] as char);
    out.push(HEX[(byte & 0x0f) as usize] as char);
}

fn xml_forbidden(text: &str) -> bool {
    text.chars().any(|character| {
        let value = character as u32;
        (value <= 0x1f && !matches!(value, 0x9 | 0xa | 0xd))
            || value == 0xfffe
            || value == 0xffff
    })
}

fn classify(path: &Path, size: u64) -> Kind {
    if size > 1_048_576 {
        return Kind::TooLarge(size);
    }
    let bytes = fs::read(path).unwrap();
    assert_eq!(bytes.len() as u64, size);
    if bytes.contains(&0) {
        return Kind::Binary(size);
    }
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        Err(_) => return Kind::Binary(size),
    };
    if xml_forbidden(text) {
        return Kind::Binary(size);
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let source = text.as_bytes();
    let mut normalized = Vec::with_capacity(source.len() + 1);
    let mut index = 0;
    while index < source.len() {
        if source[index] == b'\r' {
            normalized.push(b'\n');
            if index + 1 < source.len() && source[index + 1] == b'\n' {
                index += 2;
            } else {
                index += 1;
            }
        } else {
            normalized.push(source[index]);
            index += 1;
        }
    }
    if !normalized.is_empty() && normalized.last() != Some(&b'\n') {
        normalized.push(b'\n');
    }
    Kind::Text(String::from_utf8(normalized).unwrap(), size)
}

fn parse_md(markdown: &str) -> Product {
    let mut rest = markdown
        .strip_prefix("# repack\n\n## Tree\n")
        .unwrap();
    let _ = rest;
    let mut tree = Vec::new();
    let mut rest = markdown
        .strip_prefix("# repack\n## Tree\n")
        .unwrap_or_else(|| markdown.strip_prefix("# repack\n## Tree\n").unwrap());
    while !rest.starts_with("## Files\n") {
        let (line, next) = rest.split_once('\n').unwrap();
        let path = line
            .strip_prefix("- `")
            .and_then(|value| value.strip_suffix('`'))
            .unwrap();
        tree.push(path.to_string());
        rest = next;
    }
    rest = rest.strip_prefix("## Files\n").unwrap();

    let mut files = Vec::new();
    while !rest.starts_with("## Omitted (total=") {
        let value = rest.strip_prefix("### `").unwrap();
        let (path, value) = value.split_once("`\n").unwrap();
        let (fence, body) = value.split_once('\n').unwrap();
        let length = fence.len();
        let close = format!("{}\n", "`".repeat(length));
        let position = body.find(&close).unwrap();
        let (content, after) = body.split_at(position);
        files.push((path.to_string(), content.to_string()));
        rest = &after[close.len()..];
    }
    let (_, mut rest) = rest.split_once('\n').unwrap();
    let mut omitted = Vec::new();
    while !rest.is_empty() {
        let (line, next) = rest.split_once('\n').unwrap();
        let value = line.strip_prefix("- `").unwrap();
        let (path, value) = value.split_once("` ").unwrap();
        let (reason, bytes) = value.split_once(' ').unwrap();
        omitted.push((
            path.to_string(),
            reason.to_string(),
            bytes.parse::<u64>().unwrap(),
        ));
        rest = next;
    }
    Product {
        tree,
        files,
        omitted,
    }
}

fn parse_xml(xml: &str) -> Product {
    let document = Document::parse(xml).unwrap();
    let tree = document
        .descendants()
        .filter(|node| node.has_tag_name("path"))
        .map(|node| node.text().unwrap().to_string())
        .collect();
    let files = document
        .descendants()
        .filter(|node| node.has_tag_name("file"))
        .map(|node| {
            (
                node.attribute("path").unwrap().to_string(),
                node.text().unwrap_or("").to_string(),
            )
        })
        .collect();
    let omitted = document
        .descendants()
        .filter(|node| node.has_tag_name("item"))
        .map(|node| {
            (
                node.attribute("path").unwrap().to_string(),
                node.attribute("reason").unwrap().to_string(),
                node.attribute("bytes").unwrap().parse::<u64>().unwrap(),
            )
        })
        .collect();
    Product {
        tree,
        files,
        omitted,
    }
}

fn parse_report(report: &str) -> Report {
    let mut lines = report.lines();
    let summary: Vec<String> = lines
        .next()
        .unwrap()
        .split('\t')
        .map(str::to_string)
        .collect();
    let mut kept = Vec::new();
    let mut omitted = Vec::new();
    let mut in_omitted = false;
    for line in lines {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields[0] {
            "kept" => {
                assert!(!in_omitted);
                assert_eq!(fields.len(), 3);
                kept.push((fields[1].to_string(), fields[2].parse::<u64>().unwrap()));
            }
            "omitted" => {
                in_omitted = true;
                assert_eq!(fields.len(), 4);
                omitted.push((
                    fields[1].to_string(),
                    fields[2].to_string(),
                    fields[3].parse::<u64>().unwrap(),
                ));
            }
            other => panic!("unexpected report row: {other}"),
        }
    }
    Report {
        summary,
        kept,
        omitted,
    }
}

fn check(
    product: &Product,
    report: &Report,
    disk: &BTreeMap<String, Kind>,
    path_to_raw: &BTreeMap<String, String>,
) {
    let summary = &report.summary;
    assert_eq!(summary.len(), 8);
    assert_eq!(summary[0], "summary");
    assert_eq!(summary[1], "cl100k_base");
    assert_eq!(summary[2], "32000");
    let total = summary[3].parse::<u64>().unwrap();
    assert!(total > 0 && total <= 32_000);
    assert_eq!(summary[4], disk.len().to_string());
    assert_eq!(summary[5], report.kept.len().to_string());
    assert_eq!(summary[6], report.omitted.len().to_string());
    let shown = summary[7].parse::<usize>().unwrap();

    let kept_paths: Vec<String> = report.kept.iter().map(|item| item.0.clone()).collect();
    assert_eq!(product.tree, kept_paths);
    assert_eq!(
        product
            .files
            .iter()
            .map(|item| item.0.clone())
            .collect::<Vec<_>>(),
        kept_paths
    );
    assert_eq!(product.files.len(), report.kept.len());
    assert_eq!(product.omitted.len(), shown);
    assert_eq!(product.omitted.as_slice(), &report.omitted[..shown]);

    let mut covered = BTreeSet::new();
    for ((path, content), (report_path, report_size)) in
        product.files.iter().zip(&report.kept)
    {
        assert_eq!(path, report_path);
        let raw = path_to_raw.get(path).unwrap();
        assert!(covered.insert(raw.clone()));
        match disk.get(raw).unwrap() {
            Kind::Text(expected, size) => {
                assert_eq!(content, expected);
                assert_eq!(report_size, size);
            }
            _ => panic!("kept non-text file {raw}"),
        }
    }

    for item in &report.omitted {
        let raw = path_to_raw.get(&item.0).unwrap();
        assert!(covered.insert(raw.clone()));
        let (reason, size) = match disk.get(raw).unwrap() {
            Kind::Text(_, size) => ("budget", *size),
            Kind::TooLarge(size) => ("too_large", *size),
            Kind::Binary(size) => ("binary", *size),
        };
        assert_eq!(item.1, reason);
        assert_eq!(item.2, size);
    }
    let universe: BTreeSet<String> = disk.keys().cloned().collect();
    assert_eq!(covered, universe);

    for pair in report.omitted.windows(2) {
        let left = path_to_raw.get(&pair[0].0).unwrap();
        let right = path_to_raw.get(&pair[1].0).unwrap();
        assert!(left.as_bytes() < right.as_bytes());
    }

    assert!(!report.kept.is_empty());
    assert!(report.omitted.iter().any(|item| item.1 == "budget"));
}

#[test]
#[ignore]
fn real_repo() {
    let case = PathBuf::from(env::var("REPOPACK_CASE").expect("REPOPACK_CASE is required"));
    let repository = case.join("rg");
    let universe = fs::read(case.join("universe.z")).expect("universe.z is required");

    let mut disk = BTreeMap::new();
    for raw in universe.split(|byte| *byte == 0).filter(|item| !item.is_empty()) {
        let rel = std::str::from_utf8(raw).unwrap().to_string();
        if rel.split('/').any(|part| part == ".git") {
            continue;
        }
        let path = repository.join(&rel);
        let metadata = fs::symlink_metadata(&path).unwrap();
        if !metadata.file_type().is_file() {
            continue;
        }
        let kind = classify(&path, metadata.len());
        disk.insert(rel, kind);
    }

    let mut path_to_raw = BTreeMap::new();
    for raw in disk.keys() {
        path_to_raw.insert(encode_path(raw), raw.clone());
    }

    let markdown = fs::read_to_string(case.join("rg.md")).expect("rg.md is required");
    let xml = fs::read_to_string(case.join("rg.xml")).expect("rg.xml is required");
    let markdown_report =
        fs::read_to_string(case.join("rg-md.tsv")).expect("rg-md.tsv is required");
    let xml_report =
        fs::read_to_string(case.join("rg-xml.tsv")).expect("rg-xml.tsv is required");

    check(
        &parse_md(&markdown),
        &parse_report(&markdown_report),
        &disk,
        &path_to_raw,
    );
    check(
        &parse_xml(&xml),
        &parse_report(&xml_report),
        &disk,
        &path_to_raw,
    );
}
