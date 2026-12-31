import type { PullRequestFacts } from '@shared/nexus-kit/protocol/types'

// What the card beside a hovered session row says about its pull request: where it stands, who reviewed it and what
// each asked, how its checks stand, and what else blocks it. The same words as Nexus GPUI's (crates/nexus-pull-requests,
// summary.rs), from the facts the engine's watch tells.

/** How a review reads: its dot, and its place. Changes first: they are what the person acts on. */
export type Tone = 'changes' | 'approved' | 'commented' | 'pending' | 'dismissed'

export interface ReviewLine {
  author: string
  tone: Tone
  /** "requested changes", "approved", "commented". */
  said: string
  /** The review's Markdown as plain text, at most `EXCERPT` long. `code` stays between backticks. */
  excerpt: string
}

export interface PullSummary {
  /** "#42", or "!42" on GitLab. */
  reference: string
  title: string
  /** "Changes requested", "Approved", "Open", "Draft", "Merged", "Closed". */
  headline: string
  reviews: ReviewLine[]
  /** Undefined when it is no longer open, or has no checks. */
  checks?: { line: string; failed: string[] }
  /** What else blocks an open one: a conflict, a review it still waits for. */
  notes: string[]
}

export const FAILED_SHOWN = 3
export const EXCERPT = 280

const TONES: Record<string, [Tone, string]> = {
  changesRequested: ['changes', 'requested changes'],
  approved: ['approved', 'approved'],
  commented: ['commented', 'commented'],
  dismissed: ['dismissed', 'review dismissed'],
  pending: ['pending', 'review pending'],
}
const ORDER: Tone[] = ['changes', 'approved', 'commented', 'pending', 'dismissed']

function headlineOf(pull: PullRequestFacts): string {
  const asked = (state: string) => pull.reviews.some((review) => review.state === state)
  if (pull.state === 'merged') return 'Merged'
  if (pull.state === 'closed') return 'Closed'
  if (pull.state === 'draft') return 'Draft'
  if (pull.review === 'changesRequested' || asked('changesRequested')) return 'Changes requested'
  if (pull.review === 'approved' || (!pull.review && asked('approved'))) return 'Approved'
  return 'Open'
}

/** A review's Markdown as one line of plain text: no headings, links, pictures or emphasis marks; code stays marked. */
export function excerptOf(body: string, most = EXCERPT): string {
  const text = body
    .replace(/<!--[\s\S]*?-->/g, ' ')
    .replace(/```[\s\S]*?```/g, ' ')
    .replace(/<[^>]+>/g, ' ')
    .replace(/!\[[^\]]*\]\([^)]*\)/g, ' ')
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/^\s{0,3}(#{1,6}|>|[-*+]|\d+\.)\s+/gm, '')
    .replace(/(\*\*|__|~~)(.+?)\1/g, '$2')
    .replace(/(^|[^\w*])[*_]([^*_\n]+)[*_](?=[^\w*]|$)/g, '$1$2')
    .replace(/\s+/g, ' ')
    .trim()
  return text.length > most ? `${text.slice(0, most - 1).trimEnd()}…` : text
}

export function summaryOf(pull: PullRequestFacts): PullSummary {
  const reviews = pull.reviews
    .map(({ author, state, body }): ReviewLine => {
      const [tone, said] = TONES[state] ?? ['commented', state.replace(/([A-Z])/g, ' $1').toLowerCase()]
      return { author, tone, said, excerpt: excerptOf(body) }
    })
    .sort((a, b) => ORDER.indexOf(a.tone) - ORDER.indexOf(b.tone))
  const open = pull.state === 'open' || pull.state === 'draft'
  const count = (state: string) => pull.checks.filter((check) => check.state === state).length
  const failed = pull.checks.filter((check) => check.state === 'failed').map((check) => check.name)
  const checks =
    open && pull.checks.length
      ? {
          line: (
            [
              [count('failed'), 'failed'],
              [count('passed'), 'passed'],
              [count('pending'), 'running'],
              [count('skipped'), 'skipped'],
            ] as const
          )
            .filter(([n]) => n > 0)
            .map(([n, word]) => `${n} ${word}`)
            .join(' · '),
          failed: failed.length > FAILED_SHOWN ? [...failed.slice(0, FAILED_SHOWN), `+${failed.length - FAILED_SHOWN} more`] : failed,
        }
      : undefined
  const decided = reviews.some((review) => review.tone === 'approved' || review.tone === 'changes')
  const notes = !open
    ? []
    : [...(pull.conflicts === true ? ['Conflicts with its base branch'] : []), ...(pull.state !== 'draft' && pull.review === 'required' && !decided ? ['Waiting for a review'] : [])]
  return { reference: `${pull.codeHost === 'gitlab' ? '!' : '#'}${pull.number}`, title: pull.title, headline: headlineOf(pull), reviews, checks, notes }
}
