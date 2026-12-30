// Character classes as Rust's `char` methods define them, so text reads the same in TypeScript and in Rust.

// Rust's `char::is_whitespace`: Unicode White_Space. Not JavaScript's `trim`, which also takes U+FEFF and not U+0085.
const WHITE = /[\t\n\v\f\r \u0085\u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}]/u;
const CONTROL = /\p{Cc}/u;
const FORMAT = /\p{Cf}/u;

export const isWhite = (c: string): boolean => WHITE.test(c);
/** Rust's `char::is_control`: general category Cc (C0, delete, C1). */
export const isControl = (c: string): boolean => CONTROL.test(c);
/** General category Cf (format: bidi controls, zero-width characters, the byte order mark), as the Rust crate reads it. */
export const isFormat = (c: string): boolean => FORMAT.test(c);

/** Rust's `str::trim`. Every White_Space character is in the BMP, so one UTF-16 unit is one character here. */
export function trim(text: string): string {
  let start = 0;
  let end = text.length;
  while (start < end && isWhite(text[start]!)) start++;
  while (end > start && isWhite(text[end - 1]!)) end--;
  return text.slice(start, end);
}

/** Characters, as Rust's `chars()` counts them. */
export const chars = (text: string): string[] => [...text];

/** ASCII letters lower-cased, nothing else (Rust's `to_ascii_lowercase`). */
export const asciiLower = (text: string): string => text.replace(/[A-Z]/g, (c) => c.toLowerCase());

export const isAsciiDigits = (text: string): boolean => /^[0-9]*$/.test(text);
export const isAsciiHex = (text: string): boolean => /^[0-9a-fA-F]*$/.test(text);
