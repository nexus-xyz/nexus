// The spellings of math and diagrams that agents write, turned into the ones the renderer reads.

/** Pieces of `text` that are code: fences and spans. The rest may hold math. */
const CODE = /(^ {0,3}(`{3,}|~{3,})[\s\S]*?(?:^ {0,3}\2[ \t]*$|(?![\s\S]))|`+[^`\n]*`+)/gm

/** `$x$` as a person means it: no space inside, and no digit after, so that prices stay prices. */
const INLINE = /(^|[^\\$\w])\$(?![\s$])((?:\\.|[^\\$\n])+?)(?<!\s)\$(?![\d$])/g

/** `change` on the pieces of `text` that are not code. */
function outsideCode(text: string, change: (part: string) => string): string {
  let out = ''
  let from = 0
  for (const code of text.matchAll(CODE)) {
    out += change(text.slice(from, code.index)) + code[0]
    from = code.index + code[0].length
  }
  return out + change(text.slice(from))
}

/** `text` as it reads before the math library is here (`ready`): formulas without their dollar signs. */
export const withoutMarks = (text: string, ready: boolean): string => (ready || !text.includes('$$') ? text : outsideCode(text, (part) => part.replace(/\$\$([\s\S]+?)\$\$/g, (_all, math: string) => math)))

const prose = (part: string) =>
  part
    .replace(/\\\[([\s\S]+?)\\\]/g, (_all, math: string) => `\n$$\n${math.trim()}\n$$\n`)
    .replace(/\\\(([\s\S]+?)\\\)/g, (_all, math: string) => `$$${math.trim()}$$`)
    .replace(INLINE, (_all, before: string, math: string) => `${before}$$${math}$$`)

export function richText(written: string): string {
  // The math library takes a `math` fence before a block can offer its source, so it gets a name of ours.
  const text = written.replace(/^( {0,3}(?:`{3,}|~{3,}))math[ \t]*$/gm, '$1formula')
  if (!/\\[([]|\$/.test(text)) return text
  return outsideCode(text, prose)
}
