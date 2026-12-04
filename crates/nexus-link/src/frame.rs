//! The plaintext of each transport message: one flag byte (`0x00` last chunk, `0x01` more follows), then a chunk of a
//! UTF-8 JSON document. Chunks join into one JSON object of at most [`MAX_OBJECT`] bytes.

use crate::noise::{MAX_MESSAGE, TAG};

/// The largest JSON object a link carries.
pub const MAX_OBJECT: usize = 16 * 1024 * 1024;
/// The most JSON bytes one transport message holds: a whole Noise message, less its tag and the flag byte.
pub const CHUNK: usize = MAX_MESSAGE - TAG - 1;

const LAST: u8 = 0;
const MORE: u8 = 1;

/// Why a document could not be framed or joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    TooLarge,
    BadFlag,
    Empty,
}

/// `json` as the plaintexts of its transport messages, in order.
pub fn split(json: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
    if json.len() > MAX_OBJECT {
        return Err(Error::TooLarge);
    }
    if json.is_empty() {
        return Err(Error::Empty);
    }
    let chunks: Vec<&[u8]> = json.chunks(CHUNK).collect();
    let last = chunks.len() - 1;
    Ok(chunks
        .into_iter()
        .enumerate()
        .map(|(index, chunk)| {
            let mut plain = Vec::with_capacity(chunk.len() + 1);
            plain.push(if index == last { LAST } else { MORE });
            plain.extend_from_slice(chunk);
            plain
        })
        .collect())
}

/// Joins chunks into documents of at most its limit: [`MAX_OBJECT`] by default.
pub struct Joiner {
    buffer: Vec<u8>,
    limit: usize,
}

impl Default for Joiner {
    fn default() -> Joiner {
        Joiner::with_limit(MAX_OBJECT)
    }
}

impl Joiner {
    /// A joiner that refuses a document over `limit` bytes (and never over [`MAX_OBJECT`]).
    pub fn with_limit(limit: usize) -> Joiner {
        Joiner {
            buffer: Vec::new(),
            limit: limit.min(MAX_OBJECT),
        }
    }

    /// Takes one transport message's plaintext. Returns the document it completes.
    pub fn push(&mut self, plain: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        let (&flag, chunk) = plain.split_first().ok_or(Error::Empty)?;
        if self.buffer.len() + chunk.len() > self.limit {
            self.buffer.clear();
            return Err(Error::TooLarge);
        }
        self.buffer.extend_from_slice(chunk);
        match flag {
            LAST => Ok(Some(std::mem::take(&mut self.buffer))),
            MORE => Ok(None),
            _ => Err(Error::BadFlag),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_document_is_one_last_chunk() {
        let plains = split(br#"{"type":"ping","t":1}"#).expect("split");
        assert_eq!(plains.len(), 1);
        assert_eq!(plains[0][0], 0);
        let mut joiner = Joiner::default();
        assert_eq!(
            joiner.push(&plains[0]).expect("join").as_deref(),
            Some(&br#"{"type":"ping","t":1}"#[..])
        );
    }

    #[test]
    fn a_large_document_splits_and_joins_back() {
        let big = vec![b'a'; CHUNK * 2 + 5];
        let plains = split(&big).expect("split");
        assert_eq!(plains.len(), 3);
        assert!(plains.iter().all(|plain| plain.len() + TAG <= MAX_MESSAGE));
        assert_eq!((plains[0][0], plains[1][0], plains[2][0]), (1, 1, 0));
        let mut joiner = Joiner::default();
        assert_eq!(joiner.push(&plains[0]), Ok(None));
        assert_eq!(joiner.push(&plains[1]), Ok(None));
        assert_eq!(joiner.push(&plains[2]).expect("join"), Some(big));
    }

    #[test]
    fn limits_and_flags_are_kept() {
        assert_eq!(split(&vec![0; MAX_OBJECT + 1]), Err(Error::TooLarge));
        assert_eq!(split(&[]), Err(Error::Empty));
        let mut joiner = Joiner::default();
        assert_eq!(joiner.push(&[2, b'x']), Err(Error::BadFlag));
        assert_eq!(joiner.push(&[]), Err(Error::Empty));
        let mut small = Joiner::with_limit(4);
        assert_eq!(small.push(&[1, b'a', b'b', b'c']), Ok(None));
        assert_eq!(
            small.push(&[0, b'd', b'e']),
            Err(Error::TooLarge),
            "a limit holds across chunks"
        );
    }
}
