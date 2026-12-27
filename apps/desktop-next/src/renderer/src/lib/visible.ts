// Each of these is hidden on its own, which is what the rule warns about.
// eslint-disable-next-line no-misleading-character-class
const HIDDEN = /[\p{Cc}\p{Cf}\p{Zs}\p{Zl}\p{Zp}\u034f\u115f\u1160\u17b4\u17b5\u2800\u3164\uffa0\u{e0100}-\u{e01ef}]/u

/** Characters that can't be seen are written as their code, so that nothing is read other than it is. */
export function visible(text: string): string {
  const chars = [...text]
  return chars.map((c, i) => (c === ' ' || c === '\t' || c === '\n' || (c === '\r' && chars[i + 1] === '\n') || !HIDDEN.test(c) ? c : `[U+${c.codePointAt(0)!.toString(16).toUpperCase().padStart(4, '0')}]`)).join('')
}
