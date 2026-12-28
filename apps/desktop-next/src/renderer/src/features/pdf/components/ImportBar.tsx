import { useStore } from 'zustand'
import { failed, notify } from '@/models/notices'
import { Button } from '@/ui'
import type { Notebook } from '../notebook'

/** Offers to make notes of what another app marked in the file. */
export function ImportBar({ notebook }: { notebook: Notebook }) {
  const count = useStore(notebook.store, (state) => state.offered?.length)
  if (!count) return null
  const take = () =>
    void notebook.importMarks().then((left) => {
      if (left) notify(`${left === 1 ? "1 highlight has no text under it and wasn't" : `${left} highlights have no text under them and weren't`} imported`)
    }, failed("Couldn't import the notes"))
  return (
    <div role="status" className="absolute inset-x-3 bottom-3 z-20 mx-auto flex w-fit max-w-full animate-arrive flex-wrap items-center gap-2 rounded-md bg-lid py-2 pr-2 pl-3 text-sm shadow-pop ring-1 ring-ring-menu">
      <span className="min-w-0 flex-1">{count === 1 ? 'This PDF has 1 highlight or note from another app.' : `This PDF has ${count} highlights and notes from other apps.`}</span>
      <Button size="sm" onClick={() => notebook.putOffImport()}>
        Not now
      </Button>
      <Button size="sm" variant="primary" onClick={take}>
        Import
      </Button>
    </div>
  )
}
