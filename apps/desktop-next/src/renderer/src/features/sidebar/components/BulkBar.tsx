import { useEffect, useState } from 'react'
import { AlarmClock, Archive, Check, FolderMinus, LayoutList, MoreHorizontal, Pin, Trash2, X } from 'lucide-react'
import { deletes, useCopyStays } from '@/models/fullDelete'
import { useUnpushed } from '@/models/unpushed'
import { fileSessions, knownSession, useArrangement } from '@/models/sessions'
import { Button, Dialog, IconButton, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger } from '@/ui'
import { wordsOfMany, wordsOfOne } from '../deleteWords'
import { allArchived, anyRestores, changeAll, deleteAll, snoozePicked } from '../bulk'
import { endSelect, useSelect } from '../select'

/** Over the list in select mode: how many are picked, and what to do with them. Escape ends it. */
export function BulkBar() {
  const count = useSelect((s) => s.ids.size)
  const restore = useSelect((s) => s.ids.size > 0 && allArchived(s.ids))
  const stuck = useSelect((s) => restore && !anyRestores(s.ids))
  const sections = useArrangement((s) => s.sections)
  const [asking, setAsking] = useState(false)
  useEffect(() => {
    const end = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return
      event.preventDefault()
      endSelect()
    }
    window.addEventListener('keydown', end)
    return () => window.removeEventListener('keydown', end)
  }, [])
  const none = count === 0
  const file = (section: string | undefined) => {
    fileSessions([...useSelect.getState().ids], section)
    endSelect()
  }
  return (
    <div role="toolbar" aria-label="Selected sessions" className="animate-arrive mx-2 mb-1 flex shrink-0 flex-col gap-1.5 rounded-control bg-sunk p-1.5 shadow-sunk">
      <div className="flex items-center gap-1">
        <span role="status" className="min-w-0 flex-1 truncate px-1 text-sm font-medium">
          {count} selected
        </span>
        <IconButton icon={X} label="Stop selecting" size="sm" tooltip={false} onClick={endSelect} />
      </div>
      <div className="flex items-center gap-1">
        <Button size="sm" icon={Archive} disabled={none || stuck} onClick={() => changeAll({ archived: !restore })}>
          {restore ? 'Restore' : 'Archive'}
        </Button>
        <Button size="sm" icon={Check} disabled={none} onClick={() => changeAll({ settled: true })}>
          Done
        </Button>
        <span className="flex-1" />
        <Menu>
          <MenuTrigger asChild>
            <IconButton icon={MoreHorizontal} label="More actions" disabled={none} tooltip={false} />
          </MenuTrigger>
          <MenuContent side="top" align="end">
            <MenuItem icon={AlarmClock} movesFocus onSelect={snoozePicked}>
              Snooze…
            </MenuItem>
            <MenuItem icon={Pin} onSelect={() => changeAll({ pinned: true })}>Pin</MenuItem>
            <MenuSeparator />
            {sections.map((section) => (
              <MenuItem key={section.id} icon={LayoutList} onSelect={() => file(section.id)}>
                Move to {section.name}
              </MenuItem>
            ))}
            {sections.length > 0 && (
              <>
                <MenuItem icon={FolderMinus} onSelect={() => file(undefined)}>Remove from section</MenuItem>
                <MenuSeparator />
              </>
            )}
            <MenuItem icon={Trash2} destructive onSelect={() => setAsking(true)}>
              Delete…
            </MenuItem>
          </MenuContent>
        </Menu>
      </div>
      {asking && <DeleteAll onClose={() => setAsking(false)} />}
    </div>
  )
}

function DeleteAll({ onClose }: { onClose(): void }) {
  const [picked] = useState(() => [...useSelect.getState().ids].filter((id) => knownSession(id)))
  const [ids] = useState(() => picked.filter(deletes))
  const { checking: looking, unsure } = useUnpushed(ids)
  const { asking, stays } = useCopyStays(ids)
  const checking = looking || asking
  const rows = ids.flatMap((id) => knownSession(id)?.row ?? [])
  const copies = rows.filter((row) => stays && row.where.kind === 'cloud' && row.kind !== 'chat' && row.agent !== 'nexus').length
  const lost = unsure.map(({ work }) => work)
  const [only] = rows
  const kept = picked.length - ids.length
  const words = () => (rows.length === 1 && !kept && only!.where.kind === 'cloud' && only!.kind !== 'chat' ? wordsOfOne(lost[0], copies > 0) : wordsOfMany({ all: rows.length, lost, copies, stays, kept }))
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      cancel="Cancel"
      title={picked.length === 1 ? `Delete “${knownSession(picked[0]!)?.row.title ?? ''}”?` : `Delete ${picked.length} sessions?`}
      description={checking ? "Checking for work that isn't on GitHub…" : words()}
      footer={
        <>
          <Button onClick={() => changeAll({ archived: true })}>Archive instead</Button>
          <Button variant="danger" disabled={checking || rows.length === 0} onClick={() => deleteAll(unsure.map(({ session }) => session))}>
            {lost.length ? (rows.length === 1 ? 'Delete anyway' : 'Delete all anyway') : 'Delete'}
          </Button>
        </>
      }
    />
  )
}
