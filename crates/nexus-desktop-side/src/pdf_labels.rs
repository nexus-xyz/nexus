//! A printed page label is an address a reader can type. Links, layout and saved positions
//! always use the physical page, counted from one.

use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::dict::keys::{KIDS, NUMS, P, PAGE_LABELS, S, ST};
use hayro::hayro_syntax::object::{Array, Dict, Name, String as PdfString};

#[path = "pdf_labels_infer.rs"]
mod infer;

// Bound optional metadata independently of the render cache. A tiny range can repeat a long prefix on every page.
const LABEL_BYTES: usize = 4 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct PageLabels(Vec<String>);

impl PageLabels {
    /// Read optional metadata once, off the UI thread. A bad number tree must not prevent opening the PDF.
    pub fn read(pdf: &Pdf) -> Self {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            Self::from_catalog(pdf).or_else(|| infer::infer(pdf).map(Self))
        }))
        .ok()
        .flatten()
        .unwrap_or_default()
    }

    fn from_catalog(pdf: &Pdf) -> Option<Self> {
        let xref = pdf.xref();
        let catalog = xref.get::<Dict<'_>>(xref.root_id())?;
        let root = catalog.get::<Dict<'_>>(PAGE_LABELS)?;
        let pages = pdf.pages().len();
        let mut budget = LABEL_BYTES.checked_sub(pages.checked_mul(size_of::<String>())?)?;
        let mut tree = NumberTree {
            pages,
            // A leaf can specify every page. Also allow interior nodes and short, sparse trees.
            remaining: pages * 4 + 32,
            range_bytes: LABEL_BYTES,
            ranges: Vec::new(),
        };
        tree.visit(root, 0)?;
        if tree.ranges.first()?.0 != 0 {
            return None;
        }
        let mut labels = Vec::with_capacity(pages);
        let mut ranges = tree.ranges.into_iter().peekable();
        while let Some((first, range)) = ranges.next() {
            let end = ranges.peek().map_or(pages, |&(start, _)| start);
            for index in first..end {
                let label = range.label(index - first).unwrap_or_default();
                budget = budget.checked_sub(label.len())?;
                labels.push(label);
            }
        }
        (labels.len() == pages).then_some(Self(labels))
    }

    pub fn printed(&self, page: usize) -> Option<&str> {
        let label = self.0.get(page.checked_sub(1)?)?;
        (!label.is_empty()).then_some(label)
    }

    /// Prefer exact spelling, then allow e.g. IV for iv. Repeated labels go to their first occurrence.
    /// A # before a page number selects the physical page even if that number is also a printed label.
    pub fn resolve(&self, input: &str) -> Option<usize> {
        let typed = input.trim();
        if typed.is_empty() {
            return None;
        }
        if let Some(page) = typed.strip_prefix('#').and_then(|number| number.parse().ok()) {
            return Some(page);
        }
        self.0
            .iter()
            .position(|label| label == typed)
            .or_else(|| self.0.iter().position(|label| label.eq_ignore_ascii_case(typed)))
            .map(|index| index + 1)
            .or_else(|| typed.parse().ok())
    }
}

struct NumberTree {
    pages: usize,
    range_bytes: usize,
    ranges: Vec<(usize, LabelRange)>,
    remaining: usize,
}

impl NumberTree {
    fn visit(&mut self, node: Dict<'_>, depth: u8) -> Option<()> {
        self.remaining = self.remaining.checked_sub(1)?;
        if depth > 32 {
            return None;
        }
        if let Some(nums) = node.get::<Array<'_>>(NUMS) {
            let mut pairs = nums.flex_iter();
            while let Some(start) = pairs.next::<i32>() {
                self.remaining = self.remaining.checked_sub(1)?;
                let range = pairs.next::<Dict<'_>>()?;
                let start = usize::try_from(start).ok()?;
                if start >= self.pages || self.ranges.last().is_some_and(|(last, _)| start <= *last) {
                    return None;
                }
                let range = LabelRange::read(range)?;
                self.range_bytes = self
                    .range_bytes
                    .checked_sub(size_of::<(usize, LabelRange)>() + range.prefix.len())?;
                self.ranges.push((start, range));
            }
        } else {
            for kid in node.get::<Array<'_>>(KIDS)?.iter::<Dict<'_>>() {
                self.visit(kid, depth + 1)?;
            }
        }
        Some(())
    }
}

struct LabelRange {
    prefix: String,
    style: Option<u8>,
    start: usize,
}

impl LabelRange {
    fn read(dict: Dict<'_>) -> Option<Self> {
        let prefix = match dict.get::<PdfString<'_>>(P) {
            Some(raw) => prefix_text(raw.as_bytes())?,
            None => String::new(),
        };
        let style = match dict.get::<Name<'_>>(S).as_deref() {
            Some([style @ (b'D' | b'r' | b'R' | b'a' | b'A')]) => Some(*style),
            None => None,
            _ => return None,
        };
        let start = usize::try_from(dict.get::<i32>(ST).unwrap_or(1)).ok()?;
        (start > 0).then_some(Self { prefix, style, start })
    }

    fn label(&self, offset: usize) -> Option<String> {
        let n = self.start.checked_add(offset)?;
        let mut suffix = match self.style {
            None => String::new(),
            Some(b'D') => n.to_string(),
            Some(b'R' | b'r') if n < 40_000 => roman(n),
            // PDF uses A … Z, AA … ZZ, AAA …, unlike spreadsheet columns.
            Some(b'A' | b'a') if n <= 26 * 48 => {
                let letter = char::from(b'A' + ((n - 1) % 26) as u8);
                letter.to_string().repeat(n.div_ceil(26))
            }
            _ => return None,
        };
        if matches!(self.style, Some(b'r' | b'a')) {
            suffix.make_ascii_lowercase();
        }
        Some(format!("{}{suffix}", self.prefix).trim().to_owned())
    }
}

fn roman(mut n: usize) -> String {
    let mut out = String::new();
    for (value, digits) in [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ] {
        while n >= value {
            out.push_str(digits);
            n -= value;
        }
    }
    out
}

/// A label's prefix: a short text string without control characters.
fn prefix_text(bytes: &[u8]) -> Option<String> {
    text_string(bytes, 256).filter(|text| !text.contains(char::is_control))
}

/// A PDF text string of at most `limit` bytes: UTF-16BE or UTF-8 with a byte-order mark, otherwise PDFDocEncoding.
pub(crate) fn text_string(bytes: &[u8], limit: usize) -> Option<String> {
    if bytes.len() > limit {
        return None;
    }
    let text = if let Some(data) = bytes.strip_prefix(&[0xfe, 0xff]) {
        let (pairs, tail) = data.as_chunks::<2>();
        if !tail.is_empty() {
            return None;
        }
        String::from_utf16(&pairs.iter().copied().map(u16::from_be_bytes).collect::<Vec<_>>()).ok()?
    } else if let Some(data) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        std::str::from_utf8(data).ok()?.to_owned()
    } else {
        bytes
            .iter()
            .map(|&b| match b {
                0x18..=0x1f => "˘ˇˆ˙˝˛˚˜".chars().nth((b - 0x18) as usize).unwrap_or('�'),
                0x80..=0x9e => "•†‡…—–ƒ⁄‹›−‰„“”‘’‚™ﬁﬂŁŒŠŸŽıłœšž"
                    .chars()
                    .nth((b - 0x80) as usize)
                    .unwrap_or('�'),
                0xa0 => '€',
                _ => char::from(b),
            })
            .collect()
    };
    Some(text)
}

#[cfg(test)]
#[path = "pdf_labels_tests.rs"]
mod tests;
