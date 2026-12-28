//! Page records for the on-disk find index. Each record consumes exactly one page.
use super::{Held, PageIndex};

fn put_number(out: &mut Vec<u8>, mut value: u64) {
    while value >= 128 {
        out.push(value as u8 | 128);
        value >>= 7;
    }
    out.push(value as u8);
}

fn number(input: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let byte = input.split_off_first()?;
        if shift == 63 && *byte > 1 {
            return None;
        }
        value |= u64::from(byte & 127) << shift;
        if *byte < 128 {
            return Some(value);
        }
    }
    None
}

fn put_string(out: &mut Vec<u8>, text: &str) {
    put_number(out, text.len() as u64);
    out.extend_from_slice(text.as_bytes());
}

fn string(input: &mut &[u8]) -> Option<String> {
    let len = usize::try_from(number(input)?).ok()?;
    Some(str::from_utf8(input.split_off(..len)?).ok()?.to_owned())
}

impl PageIndex {
    pub(crate) fn to_bytes(&self, out: &mut Vec<u8>) -> Option<()> {
        put_string(out, &self.text);
        put_string(out, &self.folded);
        match &self.lead {
            Held::Nothing => out.push(0),
            Held::New => out.push(1),
            Held::Word(word, first) => {
                out.push(2 + u8::from(*first));
                put_string(out, word);
            }
        }
        put_number(out, self.starts.len() as u64);
        let mut previous = (0, 0);
        for &(folded, text) in &self.starts {
            let a = folded.checked_sub(previous.0)?;
            let b = text.checked_sub(previous.1)?;
            // The two deltas usually agree. One low bit flags a separate original offset.
            put_number(out, u64::from(a) * 2 + u64::from(a != b));
            if a != b {
                put_number(out, u64::from(b));
            }
            previous = (folded, text);
        }
        // The reading order: empty when the page reads in draw order, else the glyph at each reading position.
        let order = self.order.order();
        put_number(out, order.len() as u64);
        for &glyph in order {
            put_number(out, u64::from(glyph));
        }
        Some(())
    }

    pub(crate) fn from_bytes(input: &mut &[u8]) -> Option<Self> {
        let text = string(input)?;
        let folded = string(input)?;
        let lead = match *input.split_off_first()? {
            0 => Held::Nothing,
            1 => Held::New,
            tag @ (2 | 3) => Held::Word(string(input)?, tag == 3),
            _ => return None,
        };
        let count = usize::try_from(number(input)?).ok()?;
        if count > input.len() {
            return None;
        }
        let mut starts = Vec::with_capacity(count);
        let (mut a, mut b) = (0u32, 0u32);
        for _ in 0..count {
            let pair = number(input)?;
            let da = u32::try_from(pair >> 1).ok()?;
            let db = if pair & 1 == 0 {
                da
            } else {
                u32::try_from(number(input)?).ok()?
            };
            a = a.checked_add(da)?;
            b = b.checked_add(db)?;
            if !folded.is_char_boundary(a as usize) || !text.is_char_boundary(b as usize) {
                return None;
            }
            starts.push((a, b));
        }
        let ordered = usize::try_from(number(input)?).ok()?;
        if (ordered != 0 && ordered != count) || ordered > input.len() {
            return None;
        }
        let glyphs = (0..ordered)
            .map(|_| u32::try_from(number(input)?).ok())
            .collect::<Option<Vec<u32>>>()?;
        Some(Self {
            text,
            folded,
            order: super::order::ReadingOrder::from_order(glyphs)?,
            starts,
            lead,
        })
    }
}
