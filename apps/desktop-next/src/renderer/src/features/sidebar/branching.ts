import type { Row } from '@/models/sessions'

export interface ForkPoint {
  /** The event that ended the turn: what the fork goes on from. */
  seq: number
  label: string
  /** The message that began the turn, cut short. */
  text: string
}

/** The turns a fork can start from, the latest first. A rewound turn is not in `rows`. */
export function forkPoints(rows: readonly Row[]): ForkPoint[] {
  const points: ForkPoint[] = []
  let asked = ''
  for (const row of rows) {
    if (row.kind === 'user') asked = row.text
    if (row.kind !== 'end') continue
    const line = asked.trim().split('\n')[0]!
    points.unshift({ seq: row.seq, label: `After turn ${points.length + 1}`, text: line.length > 48 ? `${line.slice(0, 47)}…` : line })
  }
  if (points[0]) points[0].label = 'The latest turn'
  return points
}

const ANSWER = 8000

/** What the fork answered since it was made: what was copied from its source has its first times, so it never counts. */
export function forkAnswer(rows: readonly Row[], since: number): string {
  let answer: string[] = []
  let latest = ''
  for (const row of rows) {
    if (row.kind === 'user') answer = []
    if (row.kind === 'text') answer.push(row.text)
    if (row.kind === 'end' && row.at && Date.parse(row.at) >= since) latest = answer.join('\n\n').trim() || latest
  }
  return latest
}

/** The message for the source, in the desktop app's words: a link to the fork, its answer, and where its changes are. */
export function sendBackText(fork: { id: string; title: string }, worktree: { path?: string | null; branch: string; base: string; removed?: boolean } | null | undefined, answer: string): string {
  const title = fork.title.replace(/[[\]()\\]/g, ' ').split(/\s+/).filter(Boolean).join(' ').slice(0, 60) || 'session'
  const cut = answer.length > ANSWER ? `${answer.slice(0, ANSWER)}…` : answer
  const changes = !worktree
    ? ''
    : worktree.removed || !worktree.path
      ? `\n\n${worktree.removed ? 'Its worktree was removed. ' : ''}Its branch \`${worktree.branch}\` keeps what it committed: \`git diff ${worktree.base}...${worktree.branch}\`.`
      : `\n\nIts changes are in the worktree \`${worktree.path}\`, on branch \`${worktree.branch}\` from \`${worktree.base}\`. See them with \`git -C ${worktree.path} diff ${worktree.base}\` and \`git -C ${worktree.path} status\`.`
  return `Result from the fork [${title}](session:${fork.id}):\n\n${cut}${changes}`
}
