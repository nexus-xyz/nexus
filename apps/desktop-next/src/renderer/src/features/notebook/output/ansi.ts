// Map terminal colours to readable ink in both themes. Backgrounds mark a range without hiding its text.
const ink = ['text-foreground', 'text-destructive', 'text-success', 'text-warning', 'text-code-value', 'text-code-name', 'text-code-string', 'text-secondary']
const mark = ['bg-muted', 'bg-destructive/10', 'bg-success/15', 'bg-warning/15', 'bg-code-value/10', 'bg-code-name/10', 'bg-working/15', 'bg-foreground/5']

// In the 256-colour palette, 16–231 is a cube of six levels per channel. Greys use the theme's ink.
function hue(red: number, green: number, blue: number) {
  const mid = (Math.min(red, green, blue) + Math.max(red, green, blue)) / 2
  return Number(red > mid) + 2 * Number(green > mid) + 4 * Number(blue > mid)
}

function indexed(n: number) {
  if (n < 16) return n % 8
  if (n > 231) return 0
  return hue(Math.floor((n - 16) / 36), Math.floor((n - 16) / 6) % 6, (n - 16) % 6)
}

interface Run {
  text: string
  className: string
}

// Consume control strings (including clipboard and hyperlink commands), CSI and single escapes. Only SGR adds style.
// eslint-disable-next-line no-control-regex -- Match the terminal control bytes themselves.
const escapes = /(?:\x1b[\]PX^_]|[\x90\x98\x9d-\x9f])[\s\S]*?(?:\x07|\x1b\\|\x9c|$)|(?:\x1b\[|\x9b)([0-?]*)[ -/]*([@-~]|$)|\x1b[ -/]*[0-~]|[\x00-\x08\x0b-\x1f\x7f-\x9f]/g

export function terminal(text: string): Run[] {
  // Progress bars replace the current line. A trailing CR or CRLF leaves the final update visible.
  if (text.includes('\r')) text = text.replace(/^[^\r\n]*\r(?=[^\r\n])|\r/gm, '')
  const runs: Run[] = []
  let fg = '', bg = '', bold = ''
  let start = 0
  function append(value: string) {
    if (!value) return
    // A file can change colour on every letter. Keep the text without creating millions of spans.
    const className = runs.length >= 1024 ? '' : [fg, bg, bold].filter(Boolean).join(' ')
    const last = runs.at(-1)
    if (last?.className === className) last.text += value
    else runs.push({ text: value, className })
  }
  for (const match of text.matchAll(escapes)) {
    append(text.slice(start, match.index))
    start = match.index + match[0].length
    if (match[2] !== 'm' || match[1]!.length > 256 || !/^[\d;]*$/.test(match[1]!)) continue
    const codes = match[1]!.split(';').map(Number)
    for (let i = 0; i < codes.length; i++) {
      const code = codes[i]!
      if (code === 0) fg = bg = bold = ''
      else if (code === 1) bold = 'font-bold'
      else if (code === 22) bold = ''
      else if (code === 39) fg = ''
      else if (code === 49) bg = ''
      else if ((code >= 30 && code <= 37) || (code >= 90 && code <= 97)) fg = ink[code % 10]!
      else if ((code >= 40 && code <= 47) || (code >= 100 && code <= 107)) bg = mark[code % 10]!
      else if (code === 38 || code === 48) {
        const mode = codes[++i]
        const color = mode === 5 ? indexed(codes[++i]!) : mode === 2 ? hue(codes[++i]!, codes[++i]!, codes[++i]!) : 0
        if (code === 38) fg = ink[color]!
        else bg = mark[color]!
      }
    }
  }
  append(text.slice(start))
  return runs
}
