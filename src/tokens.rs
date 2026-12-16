use std::convert::TryFrom;
use std::sync::OnceLock;

use tiktoken_rs::{cl100k_base, CoreBPE};

use crate::error::{Error, Result};

static TOKENIZER: OnceLock<std::result::Result<CoreBPE, String>> = OnceLock::new();

fn tokenizer() -> Result<&'static CoreBPE> {
    match TOKENIZER.get_or_init(|| cl100k_base().map_err(|error| error.to_string())) {
        Ok(bpe) => Ok(bpe),
        Err(reason) => Err(Error::tokenizer(reason.clone())),
    }
}

pub fn count_tokens(text: &str) -> Result<u64> {
    let bpe = tokenizer()?;
    let token_count = bpe.encode_ordinary(text).len();
    u64::try_from(token_count)
        .map_err(|_| Error::tokenizer("token count exceeds u64 range"))
}

pub fn checked_add_tokens(left: u64, right: u64) -> Result<u64> {
    left.checked_add(right)
        .ok_or_else(|| Error::internal("token count arithmetic overflow"))
}
