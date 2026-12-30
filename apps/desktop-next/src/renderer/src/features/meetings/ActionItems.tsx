import { useState } from 'react'
import { showHidden } from '@shared/links'
import type { ActionItem, ItemState, MeetingDetail } from '@shared/rest/meetings'
import { readBegin } from '@/features/home'
import { confirm, Row, Section } from '@/features/settings'
import { useAccess } from '@/models/access'
import { useNexusPaused, useNexusThere } from '@/models/nexusState'
import { call } from '@/services/platform'
import { Button, Textarea } from '@/ui'
import { useAct } from './useMeetings'
import { askFor, ITEM_WORD, mayChange, ownerOf } from './words'

/** What people agreed to do. Nexus starts one only after the person says so, and shows a draft first. */
export const ActionItems = ({ meeting }: { meeting: MeetingDetail }) => (
  <Section title="Action items">
    {meeting.items.map((item) => (
      <Item key={item.id} meeting={meeting} item={item} />
    ))}
  </Section>
)

function Item({ meeting, item }: { meeting: MeetingDetail; item: ActionItem }) {
  const { userId } = useAccess()
  const there = useNexusThere()
  const paused = useNexusPaused()
  const { act, busy } = useAct()
  const [typed, setTyped] = useState<string>()
  const change = (what: { state?: ItemState; text?: string }) => act(() => call('meetings.changeItem', { id: meeting.id, item: item.id, ...what }), "Couldn't change the action item")
  const start = () =>
    confirm({
      title: 'Start this with Nexus?',
      body: `“${showHidden(item.text)}” Nexus drafts it, and asks you before it sends or starts anything.`,
      action: 'Start',
      run: async () => {
        await call('meetings.changeItem', { id: meeting.id, item: item.id, state: 'started' })
        const { begin } = await readBegin()
        const text = askFor(meeting.title, item)
        begin({ text, server: 'nexus', chat: true }, { way: 'nexus', draft: 'bot:nexus', words: text })
      },
    })
  if (typed !== undefined) {
    const text = typed.trim()
    const keep = async () => {
      if (text && !busy && (text === item.text || (await change({ text })))) setTyped(undefined)
    }
    return (
      <div className="flex flex-col gap-2 py-3">
        <Textarea aria-label="Action item" autoFocus rows={2} maxLength={1000} value={typed} disabled={busy} onChange={(e) => setTyped(e.target.value)} onKeyDown={(e) => (e.key === 'Escape' ? setTyped(undefined) : e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing && (e.preventDefault(), void keep()))} />
        <div className="flex justify-end gap-2">
          <Button size="sm" variant="ghost" disabled={busy} onClick={() => setTyped(undefined)}>
            Cancel
          </Button>
          <Button size="sm" variant="primary" loading={busy} disabled={!text} onClick={() => void keep()}>
            Save
          </Button>
        </div>
      </div>
    )
  }
  return (
    <Row label={<span className="selectable">{item.text}</span>} hint={[ownerOf(meeting, item), ITEM_WORD[item.state]].filter(Boolean).join(' · ')}>
      {mayChange(meeting, item, userId) && (
        <>
          {item.state === 'open' && (
            <>
              <Button size="sm" variant="ghost" disabled={busy} onClick={() => setTyped(item.text)}>
                Edit
              </Button>
              <Button size="sm" variant="ghost" disabled={busy} onClick={() => void change({ state: 'dismissed' })}>
                Dismiss
              </Button>
              {there && !paused ? (
                <Button size="sm" disabled={busy} onClick={start}>
                  Start
                </Button>
              ) : (
                <Button size="sm" disabled={busy} onClick={() => void change({ state: 'done' })}>
                  Mark done
                </Button>
              )}
            </>
          )}
          {item.state === 'started' && (
            <Button size="sm" disabled={busy} onClick={() => void change({ state: 'done' })}>
              Mark done
            </Button>
          )}
          {item.state === 'dismissed' && (
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => void change({ state: 'open' })}>
              Reopen
            </Button>
          )}
        </>
      )}
    </Row>
  )
}
