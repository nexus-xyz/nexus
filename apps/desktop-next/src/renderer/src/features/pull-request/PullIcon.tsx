import { GitMerge, GitPullRequest, GitPullRequestClosed, GitPullRequestDraft } from 'lucide-react'
import { cn } from '@/lib/cn'
import { Icon, type IconType } from '@/ui'
import { TONE } from './tone'

const SHAPES: Record<string, IconType> = { open: GitPullRequest, draft: GitPullRequestDraft, merged: GitMerge, closed: GitPullRequestClosed }

/** A pull request's icon: its shape and colour say its state, and red says that something is wrong. */
export function PullIcon({ state, trouble, size = 12, className }: { state: string; trouble?: boolean; size?: number; className?: string }) {
  return <Icon icon={SHAPES[state] ?? GitPullRequest} size={size} className={cn(trouble ? 'text-destructive' : (TONE[state] ?? 'text-icon'), className)} />
}
