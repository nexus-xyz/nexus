import type { Ref } from 'react'
import { showHidden } from '@shared/links'
import { cn } from '@/lib/cn'
import { toolKind } from '@/lib/toolWords'
import { commandOf, isCommand, isShownRun } from '../approval'
import { Diff } from './EditBody'

const LABELS: Record<string, string> = { file_path: 'File', notebook_path: 'Notebook', url: 'Address', query: 'Search', path: 'Folder', pattern: 'Pattern', timeout: 'Time limit', cwd: 'Folder', prompt: 'Task', description: 'Purpose', run_in_background: 'In the background', replace_all: 'Replace all' }
/** The change itself shows these. */
const CHANGE = ['old_string', 'new_string', 'content', 'edits']
const said = (value: unknown) => (typeof value === 'string' ? value : JSON.stringify(value, null, 2))

/** What the call would do, as text to copy. */
export const requestText = (agent: string | null | undefined, tool: string, input: Record<string, unknown>): string => commandOf(agent, tool, input) ?? (isCommand(tool) ? said(input) : (['file_path', 'url', 'query'].map((key) => input[key]).find((value) => typeof value === 'string') as string | undefined) ?? said(input))

/**
 * Everything the call would do, in one part that scrolls: nothing is cut, and nothing scrolls inside it. The card
 * allows only once the end of it was in view.
 */
export function Request({ agent, tool, input, region, withCopy, prose }: { agent?: string | null; tool: string; input: Record<string, unknown>; region?: Ref<HTMLDivElement>; withCopy?: boolean; prose?: boolean }) {
  const kind = toolKind(tool)
  // A write without a body has nothing to draw: then its input says so.
  const edits = (kind === 'edit' || kind === 'write') && CHANGE.some((key) => key in input)
  // The whole command leads; what else the call says stays listed under it.
  const main = isCommand(tool) ? undefined : [...(isShownRun(tool) ? ['command'] : []), 'file_path', 'url', 'query'].find((key) => typeof input[key] === 'string')
  const rest = isCommand(tool) ? [] : Object.entries(input).filter(([key]) => key !== main && !(edits && CHANGE.includes(key)))
  return (
    <div ref={region} tabIndex={0} role="region" aria-label="The full request" data-request className={cn('selectable flex min-h-9 flex-col gap-2 overflow-y-auto rounded-control border border-border bg-well px-3 py-2 text-sm leading-5 text-foreground outline-none focus-visible:ring-1 focus-visible:ring-focus', !prose && 'font-mono', withCopy && 'pr-9')}>
      {(main || isCommand(tool)) && <pre className="font-mono break-words whitespace-pre-wrap">{showHidden(main ? said(input[main]) : requestText(agent, tool, input))}</pre>}
      {edits && <Diff input={input} whole />}
      {rest.length > 0 && (
        <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 text-xs">
          {rest.map(([key, value]) => {
            const terminal = isShownRun(tool)
            const wait = terminal && key === 'wait_ms'
            const label = wait ? 'Wait for output' : terminal && key === 'request_id' ? 'Request ID' : LABELS[key] ?? key
            const text = wait && typeof value === 'number' ? `${value / 1000} s` : showHidden(said(value))
            const wide = prose && (key === 'Task' || text.includes('\n'))
            return (
              <div key={key} className="contents">
                <dt className={cn('font-sans text-muted-foreground', wide && 'col-span-2')}>{label}</dt>
                <dd className={cn('min-w-0 break-words whitespace-pre-wrap', wide && 'col-span-2', key === 'Action' && 'font-mono')}>{text}</dd>
              </div>
            )
          })}
        </dl>
      )}
    </div>
  )
}
