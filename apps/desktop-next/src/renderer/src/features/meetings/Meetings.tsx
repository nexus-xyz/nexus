import type { UseQueryResult } from '@tanstack/react-query'
import { Loaded, Page } from '@/features/settings'
import { navigate } from '@/models/navigation'
import { Button, EmptyState, Segmented } from '@/ui'
import type { MeetingsStatus } from '@shared/rest/meetings'
import { Calendar } from './Calendar'
import { Notes } from './Notes'
import { Recurring } from './Recurring'
import { useStatus } from './useMeetings'

const TABS = [
  { value: 'calendar', label: 'Calendar' },
  { value: 'notes', label: 'Notes' },
  { value: 'recurring', label: 'Recurring' },
] as const
type Tab = (typeof TABS)[number]['value']

/** The person's calls: where Nexus joins, the notes it wrote, and what each recurring one does by itself. */
export function Meetings({ tab: asked }: { tab?: string }) {
  const status = useStatus()
  const tab = TABS.find(({ value }) => value === asked)?.value ?? 'calendar'
  const on = status.data?.enabled
  return (
    <Page
      title="Meetings"
      actions={
        on && (
          <Button size="sm" variant="ghost" onClick={() => navigate('settings', { section: 'assistant', row: 'meetings' })}>
            Settings
          </Button>
        )
      }
    >
      <IfOn status={status}>
        {(now) => (
          <>
            <Segmented<Tab> label="Meetings" className="mb-6" value={tab} options={TABS} onValueChange={(next) => navigate('meetings', next === 'calendar' ? {} : { tab: next })} />
            <div key={tab}>{tab === 'calendar' ? <Calendar blocked={now.blocked} /> : tab === 'notes' ? <Notes /> : <Recurring />}</div>
          </>
        )}
      </IfOn>
    </Page>
  )
}

/** What needs meetings, or one line where the person has none. */
export const IfOn = ({ status, children }: { status: UseQueryResult<MeetingsStatus | null>; children: (now: MeetingsStatus) => React.ReactNode }) => (
  <Loaded query={status} what="your meetings">
    {(now) => (now?.enabled ? children(now) : <EmptyState title="Meetings aren't available" description={now ? 'Your organization has turned them off.' : "This Nexus server doesn't have them."} />)}
  </Loaded>
)
