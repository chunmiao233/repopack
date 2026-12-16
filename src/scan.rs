use crate::render::{Content, FileRec, Reason};
use ignore::WalkBuilder;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub struct RawFile {
    pub rel: String,
    pub abs: PathBuf,
    pub size: u64,
}

pub fn resolve_root(path: &Path) -> Result<PathBuf, String> {
    let resolved =
        fs::canonicalize(path).map_err(|error| format!("root {}: {error}", path.display()))?;
    let metadata = fs::metadata(&resolved)
        .map_err(|error| format!("root {}: {error}", resolved.display()))?;
    if !metadata.is_dir() {
        return Err(format!("root {} is not a directory", resolved.display()));
    }
    Ok(resolved)
}

pub fn normalize_entries(entries: &[String]) -> Result<Vec<String>, String> {
    let mut seen = HashSet::new();
    let mut normalized_entries = Vec::with_capacity(entries.len());

    for entry in entries {
        let normalized = normalize_entry(entry)
            .map_err(|reason| format!("entry {entry:?}: {reason}"))?;
        if seen.insert(normalized.clone()) {
            normalized_entries.push(normalized);
        }
    }

    Ok(normalized_entries)
}

fn normalize_entry(input: &str) -> Result<String, String> {
    if input.is_empty() {
        return Err("empty path".to_string());
    }

    #[cfg(windows)]
    let owned = input.replace('\\', "/");
    #[cfg(not(windows))]
    let owned = input.to_owned();
    let value = owned.as_str();

    if value.starts_with('/') {
        return Err("absolute path or UNC path is not allowed".to_string());
    }
    #[cfg(windows)]
    if value.as_bytes().get(1) == Some(&b':') {
        return Err("drive-qualified path is not allowed".to_string());
    }
    if value.ends_with('/') {
        return Err("trailing separator is not allowed".to_string());
    }

    let mut parts = Vec::new();
    for part in value.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err("parent component '..' is not allowed".to_string());
        }
        parts.push(part);
    }
    if parts.is_empty() {
        return Err("path does not name a file".to_string());
    }
    Ok(parts.join("/"))
}

pub fn collect(root: &Path) -> Result<Vec<RawFile>, String> {
    let mut builder = WalkBuilder::new(root);
    builder
        .git_ignore(true)
        .require_git(false)
        .parents(false)
        .git_global(false)
        .git_exclude(false)
        .ignore(false)
        .hidden(false)
        .follow_links(false)
        .ignore_case_insensitive(false);
    builder.filter_entry(|entry| {
        if entry.path().file_name() == Some(OsStr::new(".git")) {
            return false;
        }
        if entry
            .file_type()
            .is_some_and(|file_type| file_type.is_symlink())
        {
            return false;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if fs::symlink_metadata(entry.path())
                .is_ok_and(|metadata| metadata.file_attributes() & 0x400 != 0)
            {
                return false;
            }
        }
        true
    });

    let mut files = Vec::new();
    for item in builder.build() {
        let entry = item.map_err(|error| format!("walk {}: {error}", root.display()))?;
        if let Some(error) = entry.error() {
            return Err(format!(
                "ignore rules at {}: {error}",
                entry.path().display()
            ));
        }
        let Some(file_type) = entry.file_type() else {
            return Err(format!(
                "cannot determine file type for {}",
                entry.path().display()
            ));
        };
        if !file_type.is_file() {
            continue;
        }

        let relative = entry
            .path()
            .strip_prefix(root)
            .map_err(|error| format!("path {}: {error}", entry.path().display()))?;
        let mut components = Vec::new();
        for component in relative.components() {
            match component {
                Component::Normal(name) => {
                    let text = name.to_str().ok_or_else(|| {
                        format!("path {} is not valid UTF-8", entry.path().display())
                    })?;
                    components.push(text);
                }
                _ => {
                    return Err(format!(
                        "unexpected path component in {}",
                        entry.path().display()
                    ));
                }
            }
        }
        if components.is_empty() {
            continue;
        }
        let rel = components.join("/");

        let metadata = fs::symlink_metadata(entry.path())
            .map_err(|error| format!("metadata {}: {error}", entry.path().display()))?;
        if !metadata.file_type().is_file() {
            continue;
        }
        let abs = entry.path().to_path_buf();
        files.push(RawFile {
            rel,
            abs,
            size: metadata.len(),
        });
    }
    Ok(files)
}

pub fn classify_all(raw: Vec<RawFile>, max_file_bytes: u64) -> Result<Vec<FileRec>, String> {
    raw.into_iter()
        .map(|file| classify(file, max_file_bytes))
        .collect()
}

fn classify(raw: RawFile, max_file_bytes: u64) -> Result<FileRec, String> {
    let RawFile { rel, abs, size } = raw;
    if size > max_file_bytes {
        return Ok(FileRec {
            rel,
            size,
            content: Content::Omitted(Reason::TooLarge),
        });
    }

    let file = File::open(&abs).map_err(|error| format!("read {}: {error}", abs.display()))?;
    let mut limited = file.take(max_file_bytes + 1);
    let mut bytes = Vec::with_capacity(size as usize);
    limited
        .read_to_end(&mut bytes)
        .map_err(|error| format!("read {}: {error}", abs.display()))?;
    if bytes.len() as u64 != size {
        return Err(format!("file {} changed while reading", abs.display()));
    }

    if bytes.contains(&0) {
        return Ok(FileRec {
            rel,
            size,
            content: Content::Omitted(Reason::Binary),
        });
    }
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        Err(_) => {
            return Ok(FileRec {
                rel,
                size,
                content: Content::Omitted(Reason::Binary),
            });
        }
    };
    if has_xml_forbidden(text) {
        return Ok(FileRec {
            rel,
            size,
            content: Content::Omitted(Reason::Binary),
        });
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
    let text = String::from_utf8(normalized)
        .map_err(|_| format!("internal UTF-8 conversion for {}", abs.display()))?;

    Ok(FileRec {
        rel,
        size,
        content: Content::Text(text),
    })
}

fn has_xml_forbidden(text: &str) -> bool {
    text.chars().any(|character| {
        let value = character as u32;
        (value <= 0x1f && !matches!(value, 0x9 | 0xa | 0xd))
            || value == 0xfffe
            || value == 0xffff
    })
}
