// What a tool call did to a file, for its row. GPUI: tool_body.rs `editor_target`, tool_rows.rs `fix_request`.

const FILE_TOOLS = /^(Read|Write|Edit|MultiEdit|NotebookEdit)$/
const text = (value: unknown) => (typeof value === 'string' ? value : '')

/** The file the call acts on, and for a read the line it started at. */
export function fileOf(name: string, input: Record<string, unknown>): { path: string; line?: number } | undefined {
  if (!FILE_TOOLS.test(name)) return undefined
  const path = text(input.file_path) || text(input.notebook_path)
  const line = name === 'Read' && typeof input.offset === 'number' && input.offset > 0 ? input.offset : undefined
  return path ? { path, line } : undefined
}

const count = (value: unknown) => {
  const said = text(value)
  return said ? said.split('\n').length - (said.endsWith('\n') ? 1 : 0) : 0
}

/** How many lines an edit or a written file changes. */
export function changedLines(name: string, input: Record<string, unknown>): { added: number; removed: number } {
  if (!/^(Write|Edit|MultiEdit)$/.test(name)) return { added: 0, removed: 0 }
  const edits = Array.isArray(input.edits) ? (input.edits as Record<string, unknown>[]) : [input]
  return edits.reduce<{ added: number; removed: number }>((sum, edit) => ({ added: sum.added + count(edit.new_string ?? edit.content), removed: sum.removed + count(edit.old_string) }), { added: 0, removed: 0 })
}

/** What "Ask the agent to fix it" sends: the step, and its error as the agent printed it. */
export function fixRequest(verb: string, detail: string, error: string): string {
  const step = detail.trim() ? `${verb} ${detail.trim()}` : verb
  return `This step failed: ${step}\n\n\`\`\`\n${error.trimEnd()}\n\`\`\`\n\nFix it.`
}
