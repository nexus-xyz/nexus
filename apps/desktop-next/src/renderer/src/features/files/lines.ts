import { diff } from '@codemirror/merge'

/** The runs of lines in which two texts differ, each from 0 and without its end. */
export function differing(was: readonly string[], now: readonly string[]) {
  const codes = new Map<string, string>()
  // Each line as one character, so the text diff is a line diff. Past the surrogates, so every line is one unit.
  const code = (line: string) => codes.get(line) ?? (codes.set(line, String.fromCharCode(codes.size < 0xd800 ? codes.size : codes.size + 0x800)), codes.get(line)!)
  return diff(was.map(code).join(''), now.map(code).join(''), { scanLimit: 5_000 })
}
