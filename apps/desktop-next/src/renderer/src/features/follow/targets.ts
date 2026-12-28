import { fileLinks } from '@/lib/fileLinks'
import { writtenPage } from '@/lib/writtenPage'
import type { Row } from '@/models/sessions'
import type { Target } from '@/models/workbench/follow'

// What the pane can show of the agent's work (GPUI side_pane/navigation/state.rs `collect`).

const EDITS = new Set(['Write', 'Edit', 'MultiEdit', 'NotebookEdit'])
const PATCHED = /^\*\*\* (?:Add File|Update File|Delete File|Move to): (.+)$/gm

/** The files a patch touches: `apply_patch`, also when a script calls it. */
function patched(name: string, input: Record<string, unknown>): string[] {
  const text = [input.patch, input.input, input.code].find((one) => typeof one === 'string')
  if (typeof text !== 'string') return []
  let patch = ''
  if (name.endsWith('apply_patch')) patch = text
  else if (name === 'exec' || name === 'functions.exec') {
    const quoted = /tools\.apply_patch\(\s*("(?:\\.|[^"\\])*")/.exec(text)?.[1]
    try {
      patch = quoted ? (JSON.parse(quoted) as string) : ''
    } catch {}
  }
  return [...patch.matchAll(PATCHED)].map((match) => match[1]!.trim())
}

function targetOf(row: Row): Target | undefined {
  if (row.kind === 'text') {
    const link = row.streaming ? undefined : fileLinks(row.text).at(-1)
    return link && { tool: 'files', ...link }
  }
  if (row.kind !== 'tool') return
  if (row.name === 'Task' || row.name === 'Agent') return { tool: 'agents' }
  // A call that waits or failed changed nothing.
  if (row.state !== 'done') return
  const page = writtenPage(row)
  if (page) return { tool: 'artifacts', page: page.id }
  if (EDITS.has(row.name)) {
    const path = row.input.file_path ?? row.input.notebook_path ?? row.input.path
    return { tool: 'changes', path: typeof path === 'string' ? path : undefined }
  }
  const paths = patched(row.name, row.input)
  if (paths.length) return { tool: 'changes', path: paths.at(-1) }
  // The shared commands of the app's tools, not every command of the agent's own shell.
  if (/run_command|shared_command|terminal/i.test(row.name)) return { tool: 'commands' }
}

/** The newest thing in the transcript that the pane can show, as one string: stable while it is the same. */
export function newest(rows: readonly Row[]): string {
  for (let i = rows.length - 1; i >= 0; i--) {
    const row = rows[i]!
    const target = targetOf(row)
    // A sub-agent's steps are news of their own.
    if (target) return JSON.stringify([row.key, row.kind === 'tool' && target.tool === 'agents' ? row.children.length : 0, target])
  }
  return ''
}

export const targetIn = (value: string) => (JSON.parse(value) as [string, number, Target])[2]
