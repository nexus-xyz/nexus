import { pageLink } from './pageLinks'

// The page a finished call published, from its answer (nexus-desktop-values/src/page_links.rs, `page_in_result`): a
// page tool of Nexus's own names it, and `nexus pages publish` prints a `View it:` line.

const PAGE_TOOLS = ['mcp__nexus__createPage', 'mcp__nexus__writePageVersion']

export interface WrittenPage {
  id: string
  title?: string
}

/** Only the leading JSON value of an answer: some agents join a `View it:` line after it. */
function answered(output: string): unknown {
  const text = output.trim()
  for (let end = text.length; end > 0; end = text.lastIndexOf('}', end - 2) + 1) {
    try {
      const value: unknown = JSON.parse(text.slice(0, end))
      // An agent that keeps the protocol's content blocks: the first block's text.
      return Array.isArray(value) ? JSON.parse((value as { text?: string }[]).find((block) => block.text)?.text ?? 'null') : value
    } catch {
      continue
    }
  }
  return undefined
}

export function writtenPage({ name, output, state }: { name: string; output?: string; state: string }): WrittenPage | undefined {
  if (state !== 'done' || !output) return undefined
  if (PAGE_TOOLS.includes(name)) {
    const page = (answered(output) as { page?: { id?: unknown; title?: unknown } } | undefined)?.page
    if (page && typeof page.id === 'string' && /^pag_[\w-]+$/.test(page.id)) return { id: page.id, title: (typeof page.title === 'string' && page.title.trim()) || undefined }
  }
  const link = /^\s*View it:\s*(\S+)/m.exec(output)?.[1]
  const id = link ? pageLink(link) : undefined
  return id ? { id } : undefined
}
