import type { Ref } from 'react'
import { CalendarClock, Folder, Gauge, type LucideIcon, ScrollText, Tag } from 'lucide-react'
import { showHidden } from '@shared/links'
import { AgentMark, Icon } from '@/ui'
import type { AskedLines, ScheduleLine } from '../askedSchedule'

const ICONS: Record<Exclude<ScheduleLine['kind'], 'agent'>, LucideIcon> = { title: Tag, when: CalendarClock, where: Folder, limits: Gauge }

/** The schedule that an agent asks to turn on, in one part that scrolls: nothing is cut, and nothing scrolls inside it. */
export function ScheduleLines({ asked: { lines, rest, message }, agent, region }: { asked: AskedLines; agent: string; region: Ref<HTMLDivElement> }) {
  return (
    <div ref={region} tabIndex={0} role="region" aria-label="The full request" data-request className="selectable flex min-h-9 flex-col gap-3 overflow-y-auto rounded-control text-sm outline-none focus-visible:ring-1 focus-visible:ring-focus">
      {lines.map(({ kind, text, detail, warn }) => (
        <div key={kind} className="flex items-start gap-2.5">
          <span className="flex h-5 w-4 shrink-0 items-center justify-center">{kind === 'agent' ? <AgentMark of={agent} size={14} /> : <Icon icon={ICONS[kind]} size={14} className="text-icon" />}</span>
          <div className="min-w-0 flex-1 break-words">
            <p className={kind === 'limits' ? 'text-muted-foreground' : 'text-foreground'}>{showHidden(text)}</p>
            {detail && (
              <p className="text-muted-foreground">
                {warn && <span className="text-warning">{showHidden(warn)} </span>}
                {showHidden(detail)}
              </p>
            )}
          </div>
        </div>
      ))}
      {rest.map(([name, value]) => (
        <p key={name} className="pl-6.5 break-words whitespace-pre-wrap text-muted-foreground">
          {showHidden(`${name}: ${typeof value === 'string' ? value : JSON.stringify(value, null, 2)}`)}
        </p>
      ))}
      <div className="flex items-start gap-2.5">
        <span className="flex h-5 w-4 shrink-0 items-center justify-center">
          <Icon icon={ScrollText} size={14} className="text-icon" />
        </span>
        <p aria-label="Message for each run" className="min-w-0 flex-1 break-words whitespace-pre-wrap text-secondary">{showHidden(message)}</p>
      </div>
    </div>
  )
}
