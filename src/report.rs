use crate::render::{self, FileRec, OmitItem};

pub fn manifest(
    budget: u64,
    total: u64,
    files: &[FileRec],
    kept: &[usize],
    omitted: &[OmitItem],
    shown: usize,
) -> String {
    let universe = files.len();
    let kept_count = kept.len();
    let omitted_count = omitted.len();
    let mut out = format!(
        "summary\tcl100k_base\t{budget}\t{total}\t{universe}\t{kept_count}\t{omitted_count}\t{shown}\n"
    );

    for &index in kept {
        let file = &files[index];
        out.push_str("kept\t");
        out.push_str(&render::encode_path(&file.rel));
        out.push('\t');
        out.push_str(&file.size.to_string());
        out.push('\n');
    }

    for item in omitted {
        out.push_str("omitted\t");
        out.push_str(&render::encode_path(&item.rel_path));
        out.push('\t');
        out.push_str(item.reason.as_str());
        out.push('\t');
        out.push_str(&item.original_bytes.to_string());
        out.push('\n');
    }
    out
}
