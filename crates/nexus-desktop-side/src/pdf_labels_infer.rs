//! Infer printed numbers from headers and footers only when one offset clearly wins.

use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use hayro::hayro_interpret::TransformExt;
use hayro::hayro_syntax::Pdf;

use super::{LABEL_BYTES, roman};
use crate::pdf::{PageGlyph, text_of};
use crate::reader::{line_boxes, lines, text_between};

// Provisional header and footer depth as a fraction of page height.
const EDGE: f32 = 0.1;
// Provisional sample sizes for front matter and coverage across the document.
const FRONT: usize = 12;
const SPREAD: usize = 12;
// Provisional minimum support in pages and as a share of pages with Arabic numbers.
const MIN_PAGES: usize = 4;
const AGREE: f32 = 0.6;
const MIN_ROMAN: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Printed {
    Arabic(usize),
    Roman(usize, bool), // true for lowercase
}

pub(super) fn infer(pdf: &Pdf) -> Option<Vec<String>> {
    let pages = pdf.pages();
    let count = pages.len();
    if count < MIN_PAGES || count > LABEL_BYTES / size_of::<String>() {
        return None;
    }
    let sampled = sample(count)
        .into_iter()
        .map(|page| {
            let numbers = catch_unwind(AssertUnwindSafe(|| {
                let sheet = &pages[page - 1];
                let (_, glyphs) = text_of(sheet, sheet.initial_transform(true).to_kurbo());
                printed(&glyphs, sheet.render_dimensions().1)
            }))
            .unwrap_or_default();
            (page, numbers)
        })
        .collect::<Vec<_>>();
    labels_from(count, &sampled)
}

fn sample(count: usize) -> Vec<usize> {
    let mut pages: Vec<_> = (1..=FRONT.min(count)).collect();
    if count > FRONT {
        pages.extend(
            (0..SPREAD)
                .map(|k| 1 + k * (count - 1) / (SPREAD - 1))
                .filter(|&p| p > FRONT),
        );
    }
    pages
}

fn printed(glyphs: &[PageGlyph], height: f32) -> Vec<Printed> {
    let mut numbers = Vec::new();
    for (a, b) in lines(glyphs) {
        let [_, top, _, bottom] = line_boxes(glyphs, a, b)[0];
        let middle = (top + bottom) / 2.;
        if middle > height * EDGE && middle < height * (1. - EDGE) {
            continue;
        }
        let text = text_between(glyphs, a, b);
        let mut words = text
            .split_whitespace()
            .filter(|word| word.contains(char::is_alphanumeric));
        for word in [words.next(), words.next_back()].into_iter().flatten() {
            if let Some(number) = parse(word.trim_matches(['.', ',', ':', ';', '(', ')', '[', ']', '|'])) {
                numbers.push(number);
            }
        }
    }
    numbers
}

fn parse(word: &str) -> Option<Printed> {
    if word.len() <= 4 && word.bytes().all(|b| b.is_ascii_digit()) {
        return Some(Printed::Arabic(word.parse().ok()?));
    }
    if word.len() > 7 {
        return None;
    }
    let mut value = 0usize;
    let mut previous = 0;
    for letter in word.bytes().rev() {
        let digit = match letter.to_ascii_uppercase() {
            b'I' => 1,
            b'V' => 5,
            b'X' => 10,
            b'L' => 50,
            b'C' => 100,
            b'D' => 500,
            b'M' => 1000,
            _ => return None,
        };
        if digit < previous {
            value = value.checked_sub(digit)?;
        } else {
            value += digit;
        }
        previous = digit;
    }
    roman(value)
        .eq_ignore_ascii_case(word)
        .then(|| Printed::Roman(value, word.as_bytes()[0].is_ascii_lowercase()))
}

type Sample = (usize, Vec<Printed>);

/// Count each offset once per page. The sample is in physical page order.
fn labels_from(count: usize, sampled: &[Sample]) -> Option<Vec<String>> {
    let mut votes = HashMap::new();
    let mut numbered = Vec::new();
    for (page, numbers) in sampled {
        let offsets: HashSet<_> = numbers
            .iter()
            .filter_map(|number| match number {
                Printed::Arabic(n) if *n > 0 => Some(*page as isize - *n as isize),
                _ => None,
            })
            .collect();
        if !offsets.is_empty() {
            for &offset in &offsets {
                *votes.entry(offset).or_insert(0usize) += 1;
            }
            numbered.push((*page, offsets));
        }
    }
    let (&offset, &support) = votes.iter().max_by_key(|(_, n)| **n)?;
    if offset == 0
        || support < MIN_PAGES
        || support as f32 / (numbered.len() as f32) < AGREE
        || votes.iter().any(|(&other, &n)| other != offset && n * 2 >= support)
    {
        return None;
    }

    let mut first = offset.max(0) as usize + 1;
    let mut last = count;
    let mut seen = 0;
    for (page, offsets) in numbered {
        if offsets.contains(&offset) {
            seen += 1;
        } else if seen == 0 {
            first = first.max(page + 1);
        } else if seen == support {
            last = page - 1;
            break;
        } else {
            return None;
        }
    }

    let budget = LABEL_BYTES.checked_sub(count.checked_mul(size_of::<String>())?)?;
    let mut labels = vec![String::new(); count];
    for page in first..=last {
        let label = (page as isize - offset).to_string();
        labels[page - 1] = label;
    }
    roman_front(&mut labels[..first - 1], sampled);
    (labels.iter().map(String::len).sum::<usize>() <= budget).then_some(labels)
}

/// Require a unique offset and case shared by all pages with Roman candidates.
/// Leave blank separators beyond the last confirmed Roman number alone.
fn roman_front(front: &mut [String], sampled: &[Sample]) {
    let mut common: Option<HashSet<_>> = None;
    let mut pages = Vec::new();
    for (page, numbers) in sampled.iter().take_while(|(p, _)| *p <= front.len()) {
        let offsets: HashSet<_> = numbers
            .iter()
            .filter_map(|number| match number {
                Printed::Roman(n, lower) => Some((*page as isize - *n as isize, *lower)),
                _ => None,
            })
            .collect();
        if offsets.is_empty() {
            continue;
        }
        pages.push(*page);
        match &mut common {
            None => common = Some(offsets),
            Some(set) => set.retain(|key| offsets.contains(key)),
        }
    }
    let Some(common) = common else { return };
    if pages.len() < MIN_ROMAN || common.len() != 1 {
        return;
    }
    let (offset, lower) = common.into_iter().next().unwrap();
    for page in pages[0]..=*pages.last().unwrap() {
        let mut label = roman((page as isize - offset) as usize);
        if lower {
            label.make_ascii_lowercase();
        }
        front[page - 1] = label;
    }
}

#[cfg(test)]
#[path = "pdf_labels_infer_tests.rs"]
mod tests;
