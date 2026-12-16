use repopack::cli::Format;
use repopack::render::{self, Content, FileRec, OmitItem, Reason};
use repopack::scan::{self, RawFile};
use roxmltree::Document;
use std::fs;
use tempfile::tempdir;

const GOLDEN_MD: &str = r#"# repopack
## Tree
- `src/main.rs`
## Files
### `src/main.rs`
```
fn main() { println!("a < b & c"); }
```
## Omitted (total=2 shown=2)
- `asset.bin` binary 4
- `large.txt` too_large 2000000
"#;

const GOLDEN_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<repopack>
<tree>
<path>src/main.rs</path>
</tree>
<files>
<file path="src/main.rs">fn main() { println!("a &lt; b &amp; c"); }
</file>
</files>
<omitted total="2" shown="2">
<item path="asset.bin" reason="binary" bytes="4"/>
<item path="large.txt" reason="too_large" bytes="2000000"/>
</omitted>
</repopack>
"#;

const EMPTY_MD: &str = "# repopack\n## Tree\n## Files\n## Omitted (total=0 shown=0)\n";

const EMPTY_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<repopack>\n",
    "<tree>\n",
    "</tree>\n",
    "<files>\n",
    "</files>\n",
    "<omitted total=\"0\" shown=\"0\">\n",
    "</omitted>\n",
    "</repopack>\n",
);

fn text(rel: &str, body: &str) -> FileRec {
    FileRec {
        rel: rel.to_owned(),
        size: body.len() as u64,
        content: Content::Text(body.to_owned()),
    }
}

fn omitted(rel: &str, reason: Reason, bytes: u64) -> FileRec {
    FileRec {
        rel: rel.to_owned(),
        size: bytes,
        content: Content::Omitted(reason),
    }
}

fn omit_item(rel: &str, reason: Reason, bytes: u64) -> OmitItem {
    OmitItem {
        rel_path: rel.to_owned(),
        reason,
        original_bytes: bytes,
    }
}

fn parse_markdown_files(document: &str) -> Vec<(String, String)> {
    let mut rest = document.split_once("## Files\n").unwrap().1;
    let mut files = Vec::new();
    while !rest.starts_with("## Omitted (") {
        let heading = rest.strip_prefix("### `").unwrap();
        let (path, after_path) = heading.split_once("`\n").unwrap();
        let fence_end = after_path.find('\n').unwrap();
        let fence = &after_path[..fence_end];
        assert!(fence.len() >= 3);
        assert!(fence.bytes().all(|byte| byte == b'`'));
        let body = &after_path[fence_end + 1..];
        let closing = format!("{fence}\n");
        let close_at = body.find(&closing).unwrap();
        files.push((path.to_owned(), body[..close_at].to_owned()));
        rest = &body[close_at + closing.len()..];
    }
    files
}

fn parse_xml_files(document: &str) -> Vec<(String, String)> {
    let parsed = Document::parse(document).unwrap();
    assert_eq!(parsed.root_element().tag_name().name(), "repopack");
    parsed
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "file")
        .map(|node| {
            (
                node.attribute("path").unwrap().to_owned(),
                node.text().unwrap_or("").to_owned(),
            )
        })
        .collect()
}

#[test]
fn golden_examples() {
    let source = "fn main() { println!(\"a < b & c\"); }\n";
    let files = vec![
        text("src/main.rs", source),
        omitted("asset.bin", Reason::Binary, 4),
        omitted("large.txt", Reason::TooLarge, 2_000_000),
    ];
    let omitted = vec![
        omit_item("asset.bin", Reason::Binary, 4),
        omit_item("large.txt", Reason::TooLarge, 2_000_000),
    ];

    let markdown = render::render(Format::Markdown, &files, &[0], &omitted, 2, 2);
    assert_eq!(markdown, GOLDEN_MD);

    let xml = render::render(Format::Xml, &files, &[0], &omitted, 2, 2);
    assert_eq!(xml, GOLDEN_XML);
}

#[test]
fn markdown_fences_and_special_content_round_trip() {
    let tricky = "## Files\n### `fake`\n````\n</file> & 猫\n";
    let files = vec![
        text("src/odd.rs", tricky),
        text("empty.txt", ""),
        text("a b/猫&狗.rs", "line\n"),
    ];
    let document = render::render(Format::Markdown, &files, &[0, 1, 2], &[], 0, 0);
    assert!(document.contains("### `src/odd.rs`\n`````\n"));
    assert!(document.contains("### `empty.txt`\n```\n```\n"));

    let expected = vec![
        ("src/odd.rs".to_owned(), tricky.to_owned()),
        ("empty.txt".to_owned(), String::new()),
        ("a%20b/猫%26狗.rs".to_owned(), "line\n".to_owned()),
    ];
    assert_eq!(parse_markdown_files(&document), expected);
}

#[test]
fn xml_escaping_and_special_content_round_trip() {
    let tricky = "<file path=\"x\"> & ]]> </file> \"q\" 's' 猫\n";
    let files = vec![
        text("src/odd.rs", tricky),
        text("empty.txt", ""),
        text("a b/猫&狗.rs", "line <&> \"\n"),
    ];
    let document = render::render(Format::Xml, &files, &[0, 1, 2], &[], 0, 0);
    assert!(
        document.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<repopack>\n")
    );
    assert!(document.ends_with("</repopack>\n"));
    assert!(document.contains("&lt;file path=\"x\"&gt; &amp; ]]&gt; &lt;/file&gt;"));
    assert!(document.contains("<file path=\"empty.txt\"></file>"));
    assert!(document.contains("<file path=\"a%20b/猫%26狗.rs\">"));

    let expected = vec![
        ("src/odd.rs".to_owned(), tricky.to_owned()),
        ("empty.txt".to_owned(), String::new()),
        ("a%20b/猫%26狗.rs".to_owned(), "line <&> \"\n".to_owned()),
    ];
    assert_eq!(parse_xml_files(&document), expected);
}

#[test]
fn empty_containers_are_rendered() {
    let markdown = render::render(Format::Markdown, &[], &[], &[], 0, 0);
    assert_eq!(markdown, EMPTY_MD);

    let xml = render::render(Format::Xml, &[], &[], &[], 0, 0);
    assert_eq!(xml, EMPTY_XML);
}

#[test]
fn display_paths_are_encoded() {
    assert_eq!(render::encode_path("a b/猫&狗.rs"), "a%20b/猫%26狗.rs");
    assert_eq!(render::encode_path("a/b\tc\n"), "a/b%09c%0A");
    assert_eq!(render::encode_path("x%y"), "x%25y");
    assert_eq!(render::encode_path("x\u{2028}y"), "x%E2%80%A8y");
}

#[test]
fn bom_and_newlines_normalize_before_rendering() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("mixed.txt");
    let bytes = b"\xEF\xBB\xBFline1\r\nline2\rmulti \xE7\x8C\xAB";
    fs::write(&path, bytes).unwrap();

    let raw = vec![RawFile {
        rel: "mixed.txt".to_owned(),
        abs: path,
        size: bytes.len() as u64,
    }];
    let files = scan::classify_all(raw, 1024).unwrap();
    let expected = "line1\nline2\nmulti 猫\n";

    let expected_file = FileRec {
        rel: "mixed.txt".to_owned(),
        size: bytes.len() as u64,
        content: Content::Text(expected.to_owned()),
    };
    assert_eq!(files, vec![expected_file]);

    let markdown = render::render(Format::Markdown, &files, &[0], &[], 0, 0);
    let xml = render::render(Format::Xml, &files, &[0], &[], 0, 0);
    let expected_files = vec![("mixed.txt".to_owned(), expected.to_owned())];
    assert_eq!(parse_markdown_files(&markdown), expected_files);
    assert_eq!(parse_xml_files(&xml), expected_files);
}
