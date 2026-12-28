//! What a PDF's last cross-reference section says, read by its syntax and not by scanning text: where the last
//! `startxref` points, that section (a table and its trailer, or a cross-reference stream's dictionary), the sections
//! its `/Prev` and a hybrid file's `/XRefStm` chain to, and from them the object count to number new objects past, the
//! catalog, the file identifier, and whether the file is encrypted. The writer of a copy (`pdf_export.rs`) needs these
//! to add an incremental update after the old bytes (ISO 32000-2 §7.5.6, §7.5.8).

use std::collections::HashSet;
use std::fmt::Write as _;

/// A section further back than this many `/Prev` links is taken for a loop.
const MAX_SECTIONS: usize = 4096;
/// How far from the end `startxref` is looked for (the standard says the last 1024 bytes).
const TAIL: usize = 2048;
/// A direct object nested deeper than this is refused.
const MAX_DEPTH: usize = 48;

/// A direct PDF object, as a trailer holds them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Real(f64),
    Name(Vec<u8>),
    Str(Vec<u8>),
    Array(Vec<Value>),
    Dict(Vec<(Vec<u8>, Value)>),
    Ref(u32, u16),
}

impl Value {
    pub(crate) fn get(&self, key: &[u8]) -> Option<&Value> {
        match self {
            Value::Dict(entries) => entries.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    fn offset(&self) -> Option<usize> {
        match self {
            Value::Int(n) => usize::try_from(*n).ok(),
            Value::Real(n) if *n >= 0. && n.fract() == 0. => Some(*n as usize),
            _ => None,
        }
    }

    fn count(&self) -> Option<u32> {
        match self {
            Value::Int(n) => u32::try_from(*n).ok(),
            _ => None,
        }
    }

    /// The object as it is written in a file.
    pub(crate) fn write(&self, out: &mut String) {
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Int(n) => {
                let _ = write!(out, "{n}");
            }
            Value::Real(n) => {
                let _ = write!(out, "{n}");
            }
            Value::Name(name) => {
                out.push('/');
                for &b in name {
                    if b.is_ascii_graphic() && !is_delimiter(b) && b != b'#' {
                        out.push(b as char);
                    } else {
                        let _ = write!(out, "#{b:02X}");
                    }
                }
            }
            Value::Str(bytes) => {
                out.push('<');
                for b in bytes {
                    let _ = write!(out, "{b:02X}");
                }
                out.push('>');
            }
            Value::Array(items) => {
                out.push('[');
                for (n, item) in items.iter().enumerate() {
                    if n > 0 {
                        out.push(' ');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Value::Dict(entries) => {
                out.push_str("<<");
                for (key, value) in entries {
                    out.push(' ');
                    Value::Name(key.clone()).write(out);
                    out.push(' ');
                    value.write(out);
                }
                out.push_str(" >>");
            }
            Value::Ref(number, generation) => {
                let _ = write!(out, "{number} {generation} R");
            }
        }
    }
}

fn is_white(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_delimiter(b: u8) -> bool {
    matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

/// A reader of PDF tokens and direct objects over `data`, from `at`.
struct Lexer<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Lexer<'a> {
    fn new(data: &'a [u8], at: usize) -> Self {
        Self { data, at }
    }

    fn peek(&self) -> Option<u8> {
        self.data.get(self.at).copied()
    }

    /// Past white space and comments.
    fn skip(&mut self) {
        while let Some(b) = self.peek() {
            if is_white(b) {
                self.at += 1;
            } else if b == b'%' {
                while self.peek().is_some_and(|b| b != b'\n' && b != b'\r') {
                    self.at += 1;
                }
            } else {
                break;
            }
        }
    }

    /// A run of regular characters.
    fn token(&mut self) -> &'a [u8] {
        self.skip();
        let start = self.at;
        while self.peek().is_some_and(|b| !is_white(b) && !is_delimiter(b)) {
            self.at += 1;
        }
        &self.data[start..self.at]
    }

    fn keyword(&mut self, word: &[u8]) -> bool {
        let before = self.at;
        if self.token() == word {
            true
        } else {
            self.at = before;
            false
        }
    }

    fn unsigned(&mut self) -> Option<u64> {
        let token = self.token();
        if token.is_empty() || !token.iter().all(u8::is_ascii_digit) {
            return None;
        }
        std::str::from_utf8(token).ok()?.parse().ok()
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.skip();
        match self.peek()? {
            b'/' => {
                self.at += 1;
                let start = self.at;
                while self.peek().is_some_and(|b| !is_white(b) && !is_delimiter(b)) {
                    self.at += 1;
                }
                Some(Value::Name(unescape_name(&self.data[start..self.at])))
            }
            b'(' => self.literal(),
            b'<' if self.data.get(self.at + 1) == Some(&b'<') => {
                self.at += 2;
                let mut entries = Vec::new();
                loop {
                    self.skip();
                    if self.data[self.at..].starts_with(b">>") {
                        self.at += 2;
                        return Some(Value::Dict(entries));
                    }
                    let Value::Name(key) = self.value(depth + 1)? else {
                        return None;
                    };
                    let value = self.value(depth + 1)?;
                    entries.push((key, value));
                }
            }
            b'<' => {
                self.at += 1;
                let mut digits = Vec::new();
                loop {
                    let b = self.peek()?;
                    self.at += 1;
                    match b {
                        b'>' => break,
                        b if is_white(b) => {}
                        b if b.is_ascii_hexdigit() => digits.push((b as char).to_digit(16)? as u8),
                        _ => return None,
                    }
                }
                let bytes = digits
                    .chunks(2)
                    .map(|pair| pair[0] << 4 | pair.get(1).copied().unwrap_or(0))
                    .collect();
                Some(Value::Str(bytes))
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.skip();
                    if self.peek()? == b']' {
                        self.at += 1;
                        return Some(Value::Array(items));
                    }
                    items.push(self.value(depth + 1)?);
                }
            }
            _ => self.plain(),
        }
    }

    /// A number, a reference or a keyword.
    fn plain(&mut self) -> Option<Value> {
        let token = self.token();
        match token {
            b"true" => return Some(Value::Bool(true)),
            b"false" => return Some(Value::Bool(false)),
            b"null" => return Some(Value::Null),
            _ => {}
        }
        let text = std::str::from_utf8(token).ok()?;
        if let Ok(number) = text.parse::<i64>() {
            // `n g R`: a reference.
            if token.iter().all(u8::is_ascii_digit) {
                let before = self.at;
                if let Some(generation) = self.unsigned() {
                    if self.keyword(b"R") {
                        return Some(Value::Ref(u32::try_from(number).ok()?, u16::try_from(generation).ok()?));
                    }
                }
                self.at = before;
            }
            return Some(Value::Int(number));
        }
        text.parse::<f64>().ok().filter(|n| n.is_finite()).map(Value::Real)
    }

    fn literal(&mut self) -> Option<Value> {
        self.at += 1;
        let mut depth = 1;
        let mut bytes = Vec::new();
        loop {
            let b = self.peek()?;
            self.at += 1;
            match b {
                b'(' => {
                    depth += 1;
                    bytes.push(b);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(Value::Str(bytes));
                    }
                    bytes.push(b);
                }
                b'\\' => {
                    let escaped = self.peek()?;
                    self.at += 1;
                    match escaped {
                        b'n' => bytes.push(b'\n'),
                        b'r' => bytes.push(b'\r'),
                        b't' => bytes.push(b'\t'),
                        b'b' => bytes.push(8),
                        b'f' => bytes.push(12),
                        b'\r' => {
                            if self.peek() == Some(b'\n') {
                                self.at += 1;
                            }
                        }
                        b'\n' => {}
                        b'0'..=b'7' => {
                            let mut code = u32::from(escaped - b'0');
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(digit @ b'0'..=b'7') => {
                                        code = code * 8 + u32::from(digit - b'0');
                                        self.at += 1;
                                    }
                                    _ => break,
                                }
                            }
                            bytes.push(code as u8);
                        }
                        other => bytes.push(other),
                    }
                }
                other => bytes.push(other),
            }
        }
    }
}

fn unescape_name(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    let mut at = 0;
    while at < raw.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if raw[at] == b'#' && at + 2 < raw.len() {
            if let (Some(high), Some(low)) = (hex(raw[at + 1]), hex(raw[at + 2])) {
                out.push((high * 16 + low) as u8);
                at += 3;
                continue;
            }
        }
        out.push(raw[at]);
        at += 1;
    }
    out
}

/// Why a PDF's cross-reference sections could not be read for an update.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LayoutError {
    Encrypted,
    Unsupported(&'static str),
}

/// What an incremental update needs to know of the file it follows.
#[derive(Clone, Debug)]
pub(crate) struct Layout {
    /// Where the last cross-reference section starts: the new section's `/Prev`.
    pub(crate) last: usize,
    /// Whether that section is a cross-reference stream (the update then writes one, else a table).
    pub(crate) stream: bool,
    /// One past the highest object number any section names: new objects number from here.
    pub(crate) size: u32,
    pub(crate) root: Value,
    pub(crate) info: Option<Value>,
    pub(crate) id: Option<Value>,
}

/// One section, read.
struct Section {
    dict: Value,
    stream: bool,
    /// The highest object number the section's table names, plus one.
    reach: u32,
}

/// The section starting at `at`: a table with its trailer, or a cross-reference stream's object.
fn section(data: &[u8], at: usize) -> Result<Section, LayoutError> {
    const BAD: LayoutError = LayoutError::Unsupported("a cross-reference section is not where the file says");
    if at >= data.len() {
        return Err(BAD);
    }
    let mut lexer = Lexer::new(data, at);
    if lexer.keyword(b"xref") {
        let mut reach = 0u32;
        loop {
            lexer.skip();
            if lexer.keyword(b"trailer") {
                break;
            }
            let (Some(first), Some(count)) = (lexer.unsigned(), lexer.unsigned()) else {
                return Err(BAD);
            };
            // An entry is 20 bytes: a table that claims more than the file holds is not one.
            if count > (data.len() / 18) as u64 || first > u64::from(u32::MAX) {
                return Err(BAD);
            }
            for _ in 0..count {
                let (Some(_), Some(_)) = (lexer.unsigned(), lexer.unsigned()) else {
                    return Err(BAD);
                };
                let kind = lexer.token();
                if kind != b"n" && kind != b"f" {
                    return Err(BAD);
                }
            }
            reach = reach.max(u32::try_from(first + count).map_err(|_| BAD)?);
        }
        let dict = lexer.value(0).ok_or(BAD)?;
        if !matches!(dict, Value::Dict(_)) {
            return Err(BAD);
        }
        return Ok(Section {
            dict,
            stream: false,
            reach,
        });
    }
    // `N G obj << /Type /XRef ... >> stream`.
    let (Some(_), Some(_)) = (lexer.unsigned(), lexer.unsigned()) else {
        return Err(BAD);
    };
    if !lexer.keyword(b"obj") {
        return Err(BAD);
    }
    let dict = lexer.value(0).ok_or(BAD)?;
    if dict.get(b"Type") != Some(&Value::Name(b"XRef".to_vec())) || !lexer.keyword(b"stream") {
        return Err(BAD);
    }
    Ok(Section {
        dict,
        stream: true,
        reach: 0,
    })
}

/// Read the layout of `data`'s cross-reference sections, back through every `/Prev` and `/XRefStm`.
pub(crate) fn read_layout(data: &[u8]) -> Result<Layout, LayoutError> {
    let tail = &data[data.len().saturating_sub(TAIL)..];
    let found = tail
        .windows(9)
        .rposition(|word| word == b"startxref")
        .ok_or(LayoutError::Unsupported("it has no startxref"))?;
    let last = Lexer::new(tail, found + 9)
        .unsigned()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or(LayoutError::Unsupported("its startxref is not an offset"))?;

    let mut layout: Option<Layout> = None;
    let mut size = 0u32;
    let mut seen = HashSet::new();
    let mut next = Some(last);
    // A /Prev that points nowhere is an error here, where hayro would repair the file by scanning for objects.
    while let Some(at) = next {
        if !seen.insert(at) || seen.len() > MAX_SECTIONS {
            return Err(LayoutError::Unsupported("its cross-reference sections loop"));
        }
        let current = section(data, at)?;
        if current.dict.get(b"Encrypt").is_some() {
            return Err(LayoutError::Encrypted);
        }
        size = size.max(current.reach);
        if let Some(n) = current.dict.get(b"Size").and_then(Value::count) {
            size = size.max(n);
        }
        // A hybrid file's table has a stream of the objects only newer readers see.
        if let Some(stm) = current.dict.get(b"XRefStm").and_then(Value::offset) {
            let stream = section(data, stm)?;
            if !stream.stream || stream.dict.get(b"Encrypt").is_some() {
                return Err(LayoutError::Unsupported("a hybrid file's stream section is odd"));
            }
            if let Some(n) = stream.dict.get(b"Size").and_then(Value::count) {
                size = size.max(n);
            }
        }
        let layout = layout.get_or_insert(Layout {
            last,
            stream: current.stream,
            size: 0,
            root: Value::Null,
            info: None,
            id: None,
        });
        if layout.root == Value::Null {
            if let Some(root @ Value::Ref(..)) = current.dict.get(b"Root") {
                layout.root = root.clone();
            }
        }
        if layout.info.is_none() {
            layout.info = current
                .dict
                .get(b"Info")
                .filter(|v| matches!(v, Value::Ref(..)))
                .cloned();
        }
        if layout.id.is_none() {
            layout.id = current
                .dict
                .get(b"ID")
                .filter(|v| matches!(v, Value::Array(_)))
                .cloned();
        }
        next = match current.dict.get(b"Prev") {
            None => None,
            Some(prev) => Some(
                prev.offset()
                    .ok_or(LayoutError::Unsupported("a /Prev is not an offset"))?,
            ),
        };
    }
    let mut layout = layout.ok_or(LayoutError::Unsupported("it has no cross-reference section"))?;
    if layout.root == Value::Null {
        return Err(LayoutError::Unsupported("its trailer has no /Root"));
    }
    if size == 0 {
        return Err(LayoutError::Unsupported("its trailer has no /Size"));
    }
    layout.size = size;
    Ok(layout)
}
