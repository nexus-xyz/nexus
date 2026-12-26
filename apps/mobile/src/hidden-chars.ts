/**
 * Characters that show nothing. In what a person approves they make the text read differently from what runs, so an
 * approval writes them out, as in `⟨U+202E⟩`. The desktop's copy is `crates/nexus-session-types/src/hidden_chars.rs`;
 * `fixtures/hidden_chars.json` there holds both.
 */

/** Characters that show nothing or change the order the others show in, and controls other than the tab and the line break. */
const INVISIBLE = /[\u0000-\u0008\u000B-\u001F\u007F-\u009F\u00AD\u034F\u061C\u115F\u1160\u17B4\u17B5\u180B-\u180F\u200B-\u200F\u2028-\u202E\u2060-\u206F\u3164\uFE00-\uFE0F\uFEFF\uFFA0\uFFF0-\uFFFB\u{1D173}-\u{1D17A}\uE000-\uF8FF\u{E0000}-\u{E0FFF}\u{F0000}-\u{10FFFF}]/u;

/** Roughly `\p{Extended_Pictographic}`: enough to keep a joined emoji whole. */
const PICTOGRAPH = /^[\u2190-\u2BFF\u{1F000}-\u{1FAFF}\u00A9\u00AE\u203C\u2049]$/u;
const pictograph = (char: string | undefined) => char !== undefined && PICTOGRAPH.test(char);

/** `text` with each hidden character written out. An emoji's joints and a Windows line break's return stay. */
export function showHidden(text: string): string {
  if (!INVISIBLE.test(text)) return text;
  const chars = [...text];
  return chars.map((char, at) => {
    const before = chars[at - 1];
    const after = chars[at + 1];
    const shows = char === "\r" ? after === "\n"
      : char === "\uFE0F" ? pictograph(before)
      : char === "\u200D" ? (pictograph(before) || before === "\uFE0F") && pictograph(after)
      : false;
    if (shows || !INVISIBLE.test(char)) return char;
    return `⟨U+${char.codePointAt(0)!.toString(16).toUpperCase().padStart(4, "0")}⟩`;
  }).join("");
}
