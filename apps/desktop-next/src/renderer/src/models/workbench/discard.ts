import type { FileDiff, Hunk } from '@shared/nexus-kit/protocol/types'
import { failed, notify } from '../notices'
import { inSession } from '../change'
import { reload } from './changes'
import { readFile, writeFile } from './files'

// Putting a file, or one part of it, back to how the view's other side has it. The protocol has no word for it, so the
// file is written back with `writeSessionFile`: it refuses when the file changed since it was read, and the words that
// were there come back with Undo.

/** The lines of one side of a hunk, and whether its last one ends the file with no newline. */
function side(hunk: Hunk, sign: '-' | '+') {
  const lines: string[] = []
  let open = false
  let last = ''
  for (const raw of hunk.lines) {
    if (raw[0] === '\\') {
      if (last === ' ' || last === sign) open = true
      continue
    }
    last = raw[0]!
    if (last === ' ' || last === sign) lines.push(raw.slice(1))
  }
  return { lines, open }
}

/** `text` with `hunks` undone. Null: the file does not hold them as they are shown, so nothing is written. */
export function undone(text: string, hunks: readonly Hunk[]): string | null {
  const lines = text.split('\n')
  let ends = text.endsWith('\n')
  if (ends || !text) lines.pop()
  // From the bottom up, so that the places above stay true.
  for (const hunk of [...hunks].sort((a, b) => b.newStart - a.newStart)) {
    const now = side(hunk, '+')
    const was = side(hunk, '-')
    // A side with no lines names the line it comes after.
    const at = now.lines.length ? hunk.newStart - 1 : hunk.newStart
    if (at + now.lines.length > lines.length || now.lines.some((line, i) => lines[at + i] !== line)) return null
    const atEnd = at + now.lines.length === lines.length
    lines.splice(at, now.lines.length, ...was.lines)
    if (atEnd) ends = !was.open && lines.length > 0
  }
  return lines.join('\n') + (ends ? '\n' : '')
}

/** Why a file's changes cannot be discarded here. Undefined: they can. */
export function keeps({ file, tooLarge }: FileDiff): string | undefined {
  if (file.status === 'added') return 'New file'
  if (file.status === 'renamed') return 'Renamed'
  if (file.binary) return 'Not text'
  if (tooLarge) return 'Too large'
  return undefined
}

const changed = () => new Error('The file has changed since you opened it. Refresh, then try again.')

/** Discards the changes of one file as `diff` shows them, or of one part of it. */
export async function discard(session: string, diff: FileDiff, part?: number) {
  const { path, status } = diff.file
  const name = path.slice(path.lastIndexOf('/') + 1)
  const hunks = part === undefined ? diff.hunks : [diff.hunks[part]!]
  // A deleted file comes back whole, and there is nothing of it to lose.
  if (status === 'deleted') {
    const text = undone('', diff.hunks)
    if (text === null) throw changed()
    await writeFile(session, path, text, null)
    await reload(session)
    return notify(`Restored ${name}`, { tone: 'success' })
  }
  const file = await readFile(session, path)
  if (file.text === undefined || file.cut) throw new Error("This file can't be changed here.")
  const next = undone(file.text, hunks)
  if (next === null) throw changed()
  const written = await writeFile(session, path, next, file.sha256)
  await reload(session)
  notify(part === undefined ? `Discarded the changes in ${name}` : `Discarded one part of ${name}`, {
    stays: true,
    action: {
      label: 'Undo',
      run: () =>
        void writeFile(session, path, file.text!, written)
          .then(() => reload(session))
          .catch(failed(`Couldn't restore ${name}`)),
    },
  })
}

/** The uncommitted changes of one file, for a place that shows no diff, such as the file tree. */
export async function uncommittedDiff(session: string, path: string): Promise<FileDiff | undefined> {
  let cursor: string | undefined
  do {
    const page = await inSession(session, 'listSessionDiffs', { against: { kind: 'head' }, cursor })
    const diff = page.diffs.find((one) => one.file.path === path)
    if (diff) return diff
    cursor = page.next ?? undefined
  } while (cursor)
  return undefined
}
