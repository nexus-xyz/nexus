import { terminal } from './ansi'

const plain = (text: string) => terminal(text.replace(/\r\n?/g, '\n')).map(run => run.text).join('')

/** The line is the exception's own: its name, perhaps after its module, then a colon or nothing. */
function names(line: string, name: string) {
  const at = line.indexOf(name)
  const next = line[at + name.length]
  return at >= 0 && at <= 256 && (next === ':' || next === undefined) && /^[ \t]*(?:\w+\.)*$/.test(line.slice(0, at))
}

// Where the message is. Python writes it last, after the name. Julia writes it first, then the stack, and its
// name is not the notebook's. With neither sign, no line is the message.
function find(text: string, name: string, message: string) {
  const first = message.split('\n', 1)[0]!.trim()
  let named = -1
  let said = -1
  for (const match of text.matchAll(/[^\n]+/g)) {
    const line = match[0].trimEnd()
    // A search for a long name in every line can take seconds.
    if (name && name.length <= 256 && names(line, name)) named = match.index
    else if (said < 0 && first && line === first) said = match.index
  }
  if (named >= 0) {
    const stack = text.indexOf('\nStacktrace:', named)
    return { start: named, end: stack < 0 ? text.length : stack + 1 }
  }
  if (said < 0) return { start: text.length, end: text.length }
  const whole = message.trim()
  const line = text.indexOf('\n', text.startsWith(whole, said) ? said + whole.length : said)
  return { start: said, end: line < 0 ? text.length : line + 1 }
}

// Keep the exception together, even when its message continues on the following lines.
// Python can put a colour reset between the name and the colon.
export function traceback(shown: string, errorName: string, errorMessage = '') {
  const text = plain(shown)
  const { start, end } = find(text, errorName, plain(errorMessage.slice(0, 4096)))
  const stack = text.slice(0, start)
  const message = text.slice(start, end)
  const after = text.slice(end)

  // IPython points at the failing line in each call. Plain Python puts the source after File.
  let source = -1
  for (const file of stack.matchAll(/^[ \t]*File[ \t]+[^\n]*\n/gm)) source = file.index + file[0].length
  const runs: { text: string; className: string }[] = []
  let from = 0
  const muted = 'text-muted-foreground'
  for (const line of stack.matchAll(/[^\n]*\n|[^\n]+/g)) {
    if (line.index !== source && !/^[ \t]*--+>/.test(line[0])) continue
    // A hostile trace can alternate arrow and context on every line. Keep the rest as plain text.
    if (runs.length >= 1024) break
    if (line.index > from) runs.push({ text: stack.slice(from, line.index), className: muted })
    runs.push({ text: line[0], className: '' })
    from = line.index + line[0].length
  }
  if (from < start) runs.push({ text: stack.slice(from), className: from && runs.length < 1024 ? muted : '' })
  return { runs, message, after }
}
