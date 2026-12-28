import { cn } from '@/lib/cn'

const LETTERS: Record<string, [string, string]> = {
  added: ['A', 'text-success'],
  modified: ['M', 'text-waiting'],
  deleted: ['D', 'text-destructive'],
  renamed: ['R', 'text-waiting'],
}

export function StatusLetter({ status }: { status: string }) {
  const [letter, tone] = LETTERS[status] ?? ['?', 'text-faint']
  return (
    <span role="img" aria-label={status} className={cn('w-3 shrink-0 text-center font-mono text-xs', tone)}>
      {letter}
    </span>
  )
}

export function Counts({ added, removed }: { added: number; removed: number }) {
  return (
    <span className="flex shrink-0 gap-1.5 font-mono text-xs">
      {added > 0 && <span className="text-success">+{added}</span>}
      {removed > 0 && <span className="text-destructive">−{removed}</span>}
    </span>
  )
}
