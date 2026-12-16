use crate::render::{Content, FileRec};
use std::cmp::Ordering;
use std::collections::HashMap;

const AUTO_ENTRIES: &[&str] = &[
    "src/main.rs",
    "src/lib.rs",
    "main.go",
    "main.py",
    "app.py",
    "index.js",
    "index.ts",
    "src/index.js",
    "src/index.ts",
    "src/main.js",
    "src/main.ts",
    "src/main.tsx",
];

const ROOT_CONFIGS: &[&str] = &[
    "Cargo.toml",
    "package.json",
    "pyproject.toml",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "Makefile",
    "CMakeLists.txt",
];

const GENERATED_DIRS: &[&str] = &[
    "vendor",
    "node_modules",
    "target",
    "dist",
    "build",
    "generated",
];

const GENERATED_SUFFIXES: &[&str] = &[
    ".lock",
    ".min.js",
    ".min.css",
    ".map",
    ".generated.rs",
    ".pb.go",
];

const GENERATED_NAMES: &[&str] = &["package-lock.json", "pnpm-lock.yaml", "go.sum"];

const TEST_DIRS: &[&str] = &[
    "test",
    "tests",
    "__tests__",
    "spec",
    "examples",
    "benches",
];

const SOURCE_EXTENSIONS: &[&str] = &[
    "rs", "go", "py", "js", "jsx", "ts", "tsx", "mjs", "cjs", "java", "kt",
    "kts", "c", "h", "cc", "cpp", "hpp", "cs", "swift", "rb", "php", "scala",
    "sh", "bash", "sql", "lua", "dart", "vue", "svelte", "html", "css", "scss",
    "zig", "ex", "exs",
];

struct Row {
    index: usize,
    group: u8,
    explicit: usize,
    distance: usize,
    size: u64,
}

pub fn order(files: &[FileRec], explicit: &[String]) -> Vec<usize> {
    let mut explicit_pos: HashMap<&str, usize> = HashMap::new();
    for (index, path) in explicit.iter().enumerate() {
        explicit_pos.entry(path.as_str()).or_insert(index);
    }

    let files_by_rel: HashMap<&str, &FileRec> = files
        .iter()
        .map(|file| (file.rel.as_str(), file))
        .collect();

    let mut anchors: Vec<&str> = Vec::new();
    for path in explicit {
        if let Some(file) = files_by_rel.get(path.as_str()).copied() {
            if is_text(file) {
                anchors.push(parent(&file.rel));
            }
        }
    }
    if anchors.is_empty() {
        for file in files {
            if is_text(file) && is_auto(&file.rel) {
                anchors.push(parent(&file.rel));
            }
        }
    }
    if anchors.is_empty() {
        anchors.push("");
    }

    let mut rows = Vec::new();
    for (index, file) in files.iter().enumerate() {
        if !is_text(file) {
            continue;
        }
        let explicit_index = explicit_pos.get(file.rel.as_str()).copied();
        rows.push(Row {
            index,
            group: classify_group(file, explicit_index),
            explicit: explicit_index.unwrap_or(0),
            distance: distance(&file.rel, &anchors),
            size: file.size,
        });
    }

    rows.sort_by(|left, right| {
        let group_order = left.group.cmp(&right.group);
        if group_order != Ordering::Equal {
            return group_order;
        }
        if left.group == 0 {
            return left.explicit.cmp(&right.explicit);
        }
        left.distance
            .cmp(&right.distance)
            .then_with(|| left.size.cmp(&right.size))
            .then_with(|| {
                files[left.index]
                    .rel
                    .as_bytes()
                    .cmp(files[right.index].rel.as_bytes())
            })
    });

    rows.into_iter().map(|row| row.index).collect()
}

fn is_text(file: &FileRec) -> bool {
    matches!(&file.content, Content::Text(_))
}

fn classify_group(file: &FileRec, explicit: Option<usize>) -> u8 {
    if explicit.is_some() {
        return 0;
    }
    if is_auto(&file.rel) {
        return 1;
    }
    if is_root_config(&file.rel) {
        return 2;
    }
    if is_generated(&file.rel) {
        return 6;
    }
    if is_test(&file.rel) {
        return 4;
    }
    if is_source(&file.rel) {
        return 3;
    }
    5
}

fn is_auto(rel: &str) -> bool {
    AUTO_ENTRIES.contains(&rel)
}

fn is_root_config(rel: &str) -> bool {
    if !parent(rel).is_empty() {
        return false;
    }
    let name = file_name(rel);
    ROOT_CONFIGS
        .iter()
        .any(|config| name.eq_ignore_ascii_case(config))
}

fn is_generated(rel: &str) -> bool {
    if parent_has(rel, GENERATED_DIRS) {
        return true;
    }
    let lower = file_name(rel).to_ascii_lowercase();
    GENERATED_SUFFIXES
        .iter()
        .any(|suffix| lower.ends_with(suffix))
        || GENERATED_NAMES
            .iter()
            .any(|name| lower.as_str() == *name)
}

fn is_test(rel: &str) -> bool {
    if parent_has(rel, TEST_DIRS) {
        return true;
    }
    let lower = file_name(rel).to_ascii_lowercase();
    if lower.starts_with("test_")
        || lower.contains(".test.")
        || lower.contains(".spec.")
    {
        return true;
    }
    let stem = match lower.rfind('.') {
        Some(index) if index > 0 => &lower[..index],
        _ => lower.as_str(),
    };
    stem.ends_with("_test")
}

fn is_source(rel: &str) -> bool {
    let name = file_name(rel);
    let Some(extension) = extension(name) else {
        return false;
    };
    SOURCE_EXTENSIONS
        .iter()
        .any(|candidate| extension.eq_ignore_ascii_case(candidate))
}

fn parent_has(rel: &str, names: &[&str]) -> bool {
    let directory = parent(rel);
    !directory.is_empty() && directory.split('/').any(|part| names.contains(&part))
}

fn file_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

fn parent(rel: &str) -> &str {
    match rel.rfind('/') {
        Some(index) => &rel[..index],
        None => "",
    }
}

fn extension(name: &str) -> Option<&str> {
    let index = name.rfind('.')?;
    if index == 0 {
        None
    } else {
        Some(&name[index + 1..])
    }
}

fn distance(rel: &str, anchors: &[&str]) -> usize {
    let candidate = path_parts(parent(rel));
    anchors
        .iter()
        .map(|anchor| {
            let anchor_parts = path_parts(anchor);
            let common = candidate
                .iter()
                .zip(&anchor_parts)
                .take_while(|(left, right)| left == right)
                .count();
            candidate.len() + anchor_parts.len() - 2 * common
        })
        .min()
        .unwrap_or(0)
}

fn path_parts(path: &str) -> Vec<&str> {
    if path.is_empty() {
        Vec::new()
    } else {
        path.split('/').collect()
    }
}
