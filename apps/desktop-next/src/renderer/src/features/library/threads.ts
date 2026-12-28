import type { PageComment } from '@shared/rest/pages'

// A page's comments as threads (GPUI page_comment_rules.rs, page_comments.rs).

export interface Thread {
  root: PageComment
  replies: readonly PageComment[]
  /** Its number on the canvas, for a thread with a pin. */
  n?: number
}

/** Oldest first. A reply whose thread is gone is left out, and so are the marks an older app's "Ask Nexus" made. */
export function threadsOf(comments: readonly PageComment[]): Thread[] {
  const said = comments.filter(({ chat }) => !chat)
  let n = 0
  return said.flatMap((root) => (root.threadId ? [] : [{ root, replies: said.filter(({ threadId }) => threadId === root.id), ...(root.pin && { n: ++n }) }]))
}

export const openOnes = (threads: readonly Thread[]) => threads.filter(({ root }) => !root.resolved)

/** Gateway's refusals in our words. */
const REFUSED: Record<string, string> = {
  page_comment_limit: 'This page has 1,000 comments, the most it can hold. Resolve or delete some first.',
  page_comment_forbidden: "Only its author or the page's owner can change that.",
  pages_off: 'Your organization turned pages off.',
  page_not_found: 'This page is no longer shared with you.',
  page_owner_only: "Only the page's owner can ask Nexus to change it.",
}
const facts = (error: unknown) => (typeof error === 'object' && error !== null ? (error as { code?: unknown; status?: unknown }) : {})
export function refusal(error: unknown): string {
  const { code } = facts(error)
  return (typeof code === 'string' && REFUSED[code]) || (error instanceof Error ? error.message : String(error))
}
/** There are no comments to be had here: the button and the list go. */
export const hasNone = (error: unknown) => facts(error).status === 404 || ['pages_off', 'page_not_found', 'not_found'].includes(String(facts(error).code))
