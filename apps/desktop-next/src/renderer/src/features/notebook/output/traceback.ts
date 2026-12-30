import { terminal } from './ansi'

// Keep the exception together, even when its message continues on the following lines.
// Python can put a colour reset between the name and the colon.
export function traceback(shown: string, errorName: string) {
  const text = terminal(shown.replace(/\r\n?/g, '\n')).map(run => run.text).join('')
  // A backwards search for a long repeated name can take seconds.
  const name = errorName && errorName.length <= 256 ? text.lastIndexOf(errorName + ':') : -1
  const start = text.lastIndexOf('\n', name < 0 ? text.trimEnd().length - 1 : name) + 1
  const stack = text.slice(0, start)
  const message = text.slice(start)

  // IPython points at the failing line in each call. Plain Python puts the source after File.
  let source = -1
  for (const file of stack.matchAll(/^[ \t]*File[ \t]+[^\n]*\n/gm)) source = file.index + file[0].length
  const runs: { text: string; className: string }[] = []
  let from = 0
  const muted = 'text-muted-foreground'
  for (const line of stack.matchAll(/[^\n]*\n/g)) {
    if (line.index !== source && !/^[ \t]*--+>/.test(line[0])) continue
    // A hostile trace can alternate arrow and context on every line. Keep the rest as plain text.
    if (runs.length >= 1024) break
    if (line.index > from) runs.push({ text: stack.slice(from, line.index), className: muted })
    runs.push({ text: line[0], className: '' })
    from = line.index + line[0].length
  }
  if (from < start) runs.push({ text: stack.slice(from), className: from && runs.length < 1024 ? muted : '' })
  if (message) runs.push({ text: message, className: 'text-destructive font-bold' })
  return runs
}
