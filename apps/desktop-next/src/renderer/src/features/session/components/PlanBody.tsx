import { Check, Circle } from 'lucide-react'
import type { ToolRow } from '@/models/registry'
import { cn } from '@/lib/cn'
import { Icon, StatusMark } from '@/ui'
import { Markdown } from '@/ui/Markdown'

interface Todo {
  content?: string
  status?: string
}

/** A plan the agent showed, or its list of steps. */
export function PlanBody({ row: { input } }: { row: ToolRow }) {
  if (typeof input.plan === 'string') return <Markdown text={input.plan} />
  const todos = Array.isArray(input.todos) ? (input.todos as Todo[]) : []
  if (todos.length === 0) return <div className="text-xs text-faint">No steps.</div>
  return (
    <ul className="flex flex-col gap-1 text-sm">
      {todos.map(({ content, status }, at) => (
        <li key={at} className={cn('flex gap-2', status === 'in_progress' ? 'text-foreground' : 'text-muted-foreground')}>
          <span aria-hidden className="flex h-5 w-3.5 shrink-0 items-center justify-center">
            {status === 'in_progress' ? <StatusMark mark="running" /> : <Icon icon={status === 'completed' ? Check : Circle} size={status === 'completed' ? 14 : 10} className={status === 'completed' ? 'text-success' : 'text-icon'} />}
          </span>
          <span className="sr-only">{status === 'completed' ? 'Done:' : status === 'in_progress' ? 'Now:' : 'To do:'}</span>
          <span className="min-w-0 [overflow-wrap:anywhere]">{content}</span>
        </li>
      ))}
    </ul>
  )
}
