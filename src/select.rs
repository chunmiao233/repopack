use crate::cli::Format;
use crate::error::{Error, Result};
use crate::render::{self, Content, FileRec, OmitItem, Reason};

pub struct Selection {
    pub kept: Vec<usize>,
    pub omitted: Vec<OmitItem>,
    pub shown: usize,
    pub total: u64,
    pub body: String,
}

pub fn select_repository(
    format: Format,
    files: &[FileRec],
    order: &[usize],
    budget: u64,
    count: &dyn Fn(&str) -> Result<u64>,
) -> Result<Selection> {
    let universe = files.len();
    let skeleton = render::render(format, files, &[], &[], universe, 0);
    let required = count(&skeleton)?;
    if required > budget {
        return Err(Error::budget(budget, required));
    }

    let fixed = fixed_count(format, count)?;
    let initial_title = count(&render::title_line(format, universe, 0))?;
    let initial = add(fixed, initial_title)?;
    if initial == required {
        if let Some(selection) = select_cached(format, files, order, budget, count, fixed)? {
            return Ok(selection);
        }
    }
    select_naive(format, files, order, budget, count)
}

fn select_cached(
    format: Format,
    files: &[FileRec],
    order: &[usize],
    budget: u64,
    count: &dyn Fn(&str) -> Result<u64>,
    fixed: u64,
) -> Result<Option<Selection>> {
    let mut base = fixed;
    let mut kept = Vec::new();
    let mut remaining = files.len();

    for &index in order {
        let file = &files[index];
        let Content::Text(text) = &file.content else {
            continue;
        };
        let next_remaining = remaining
            .checked_sub(1)
            .ok_or_else(|| Error::internal("remaining omitted count underflow"))?;
        let tree = count(&render::tree_line(format, &file.rel))?;
        let block = count(&render::file_block(format, &file.rel, text))?;
        let next_base = add(add(base, tree)?, block)?;
        let title = count(&render::title_line(format, next_remaining, 0))?;
        if add(next_base, title)? <= budget {
            base = next_base;
            remaining = next_remaining;
            kept.push(index);
        }
    }

    let omitted = build_omitted(files, &kept);
    if omitted.len() != remaining {
        return Err(Error::internal(
            "omitted count does not match universe minus kept",
        ));
    }

    let mut detail_sum = 0_u64;
    let mut shown = 0_usize;
    for (item_index, item) in omitted.iter().enumerate() {
        let next_shown = item_index + 1;
        let title = count(&render::title_line(format, omitted.len(), next_shown))?;
        let line = count(&render::item_line(format, item))?;
        let trial = add(add(add(base, title)?, detail_sum)?, line)?;
        if trial <= budget {
            detail_sum = add(detail_sum, line)?;
            shown = next_shown;
        } else {
            break;
        }
    }

    let title = count(&render::title_line(format, omitted.len(), shown))?;
    let cached = add(add(base, title)?, detail_sum)?;
    let body = render::render(format, files, &kept, &omitted, omitted.len(), shown);
    let whole = count(&body)?;
    if whole != cached {
        return Ok(None);
    }
    finalize(
        format,
        budget,
        files,
        order,
        &kept,
        &omitted,
        shown,
        &body,
        whole,
    )?;
    Ok(Some(Selection {
        kept,
        omitted,
        shown,
        total: whole,
        body,
    }))
}

fn select_naive(
    format: Format,
    files: &[FileRec],
    order: &[usize],
    budget: u64,
    count: &dyn Fn(&str) -> Result<u64>,
) -> Result<Selection> {
    let mut kept = Vec::new();
    for &index in order {
        let Content::Text(_) = &files[index].content else {
            continue;
        };
        kept.push(index);
        let remaining = files
            .len()
            .checked_sub(kept.len())
            .ok_or_else(|| Error::internal("kept count exceeds universe"))?;
        let body = render::render(format, files, &kept, &[], remaining, 0);
        if count(&body)? > budget {
            kept.pop();
        }
    }

    let remaining = files.len() - kept.len();
    let omitted = build_omitted(files, &kept);
    if omitted.len() != remaining {
        return Err(Error::internal(
            "omitted count does not match universe minus kept",
        ));
    }

    let mut shown = 0_usize;
    for item_index in 0..omitted.len() {
        let next_shown = item_index + 1;
        let body = render::render(format, files, &kept, &omitted, remaining, next_shown);
        if count(&body)? <= budget {
            shown = next_shown;
        } else {
            break;
        }
    }

    let body = render::render(format, files, &kept, &omitted, remaining, shown);
    let total = count(&body)?;
    finalize(
        format,
        budget,
        files,
        order,
        &kept,
        &omitted,
        shown,
        &body,
        total,
    )?;
    Ok(Selection {
        kept,
        omitted,
        shown,
        total,
        body,
    })
}

fn build_omitted(files: &[FileRec], kept: &[usize]) -> Vec<OmitItem> {
    let mut selected = vec![false; files.len()];
    for &index in kept {
        if let Some(slot) = selected.get_mut(index) {
            *slot = true;
        }
    }
    let mut omitted = Vec::new();
    for (index, file) in files.iter().enumerate() {
        if selected[index] {
            continue;
        }
        let reason = match &file.content {
            Content::Omitted(reason) => *reason,
            Content::Text(_) => Reason::Budget,
        };
        omitted.push(OmitItem {
            rel_path: file.rel.clone(),
            reason,
            original_bytes: file.size,
        });
    }
    omitted.sort_by(|left, right| left.rel_path.as_bytes().cmp(right.rel_path.as_bytes()));
    omitted
}

fn finalize(
    format: Format,
    budget: u64,
    files: &[FileRec],
    order: &[usize],
    kept: &[usize],
    omitted: &[OmitItem],
    shown: usize,
    body: &str,
    total: u64,
) -> Result<()> {
    if total > budget {
        return Err(Error::internal("selected document exceeds the token budget"));
    }
    if shown > omitted.len() {
        return Err(Error::internal("shown omission count exceeds total"));
    }

    let mut flags = vec![false; files.len()];
    let mut cursor = 0_usize;
    for &index in kept {
        if index >= files.len()
            || flags[index]
            || !matches!(&files[index].content, Content::Text(_))
        {
            return Err(Error::internal("invalid or duplicate kept file"));
        }
        let Some(offset) = order
            .get(cursor..)
            .and_then(|rest| rest.iter().position(|&item| item == index))
        else {
            return Err(Error::internal(
                "kept order is not a subsequence of priority order",
            ));
        };
        cursor += offset + 1;
        flags[index] = true;
    }

    let expected = build_omitted(files, kept);
    if expected.len() != omitted.len()
        || expected.iter().zip(omitted).any(|(left, right)| left != right)
    {
        return Err(Error::internal(
            "kept and omitted files do not partition the scanned universe",
        ));
    }

    let mut pos = 0_usize;
    if !take(body, &mut pos, render::prefix(format)) {
        return Err(Error::internal("document prefix mismatch"));
    }
    for &index in kept {
        let line = render::tree_line(format, &files[index].rel);
        if !take(body, &mut pos, &line) {
            return Err(Error::internal("tree entry mismatch"));
        }
    }
    if !take(body, &mut pos, render::middle(format)) {
        return Err(Error::internal("files section mismatch"));
    }
    for &index in kept {
        let Content::Text(text) = &files[index].content else {
            return Err(Error::internal("kept file is not text"));
        };
        let block = render::file_block(format, &files[index].rel, text);
        if !take(body, &mut pos, &block) {
            return Err(Error::internal("file block mismatch"));
        }
    }
    if !take(body, &mut pos, render::after_files(format)) {
        return Err(Error::internal("files closing mismatch"));
    }
    let title = render::title_line(format, omitted.len(), shown);
    if !take(body, &mut pos, &title) {
        return Err(Error::internal("omitted heading mismatch"));
    }
    for item in omitted.iter().take(shown) {
        let line = render::item_line(format, item);
        if !take(body, &mut pos, &line) {
            return Err(Error::internal("omitted item mismatch"));
        }
    }
    if !take(body, &mut pos, render::suffix(format)) || pos != body.len() {
        return Err(Error::internal("document suffix mismatch"));
    }
    Ok(())
}

fn take(body: &str, pos: &mut usize, expected: &str) -> bool {
    if body
        .get(*pos..)
        .is_some_and(|rest| rest.starts_with(expected))
    {
        *pos += expected.len();
        true
    } else {
        false
    }
}

fn fixed_count(format: Format, count: &dyn Fn(&str) -> Result<u64>) -> Result<u64> {
    let mut total = 0_u64;
    for part in [
        render::prefix(format),
        render::middle(format),
        render::after_files(format),
        render::suffix(format),
    ] {
        if !part.is_empty() {
            total = add(total, count(part)?)?;
        }
    }
    Ok(total)
}

fn add(left: u64, right: u64) -> Result<u64> {
    left.checked_add(right)
        .ok_or_else(|| Error::internal("token count overflow"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_failure_rejects_inconsistent_selection() {
        let files = vec![
            FileRec { rel: "a.rs".into(), size: 2, content: Content::Text("a\n".into()) },
            FileRec { rel: "b.bin".into(), size: 1, content: Content::Omitted(Reason::Binary) },
        ];
        let order = vec![0];
        let count = |text: &str| Ok(text.len() as u64);
        let selection =
            select_repository(Format::Markdown, &files, &order, 4096, &count).unwrap();
        let verify = |kept: &[usize], omitted: &[OmitItem], body: &str| {
            finalize(
                Format::Markdown,
                4096,
                &files,
                &order,
                kept,
                omitted,
                1,
                body,
                selection.total,
            )
        };

        assert!(verify(&selection.kept, &selection.omitted, &selection.body).is_ok());

        let tree = selection.body.replacen("- `a.rs`", "- `x.rs`", 1);
        let error = verify(&selection.kept, &selection.omitted, &tree).unwrap_err();
        assert_eq!(error.exit_code(), 5);

        let block = selection
            .body
            .replacen("### `a.rs`", "### `x.rs`", 1);
        let error = verify(&selection.kept, &selection.omitted, &block).unwrap_err();
        assert_eq!(error.exit_code(), 5);

        let detail = selection
            .body
            .replacen("- `b.bin` binary 1", "- `x.bin` binary 1", 1);
        let error = verify(&selection.kept, &selection.omitted, &detail).unwrap_err();
        assert_eq!(error.exit_code(), 5);

        let mut bad = selection.omitted.clone();
        bad[0].rel_path = "z.bin".into();
        let error = verify(&selection.kept, &bad, &selection.body).unwrap_err();
        assert_eq!(error.exit_code(), 5);
    }
}
