import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { Loaded, useSave } from '@/features/settings'
import { call } from '@/services/platform'
import { Button, EmptyState, Textarea } from '@/ui'
import type { Instructions as Saved } from '@shared/rest/instructions'

const MAX = 64 * 1024

export function Instructions() {
  const saved = useQuery({ queryKey: ['instructions'], queryFn: () => call('instructions.get'), staleTime: Infinity })
  // Across the desktop bridge only the message distinguishes a server without this feature.
  if (!saved.data && saved.error?.message === "Instructions aren't turned on for your account. Ask your admin to turn them on.") {
    return <EmptyState title="Instructions aren't turned on" description="Ask your admin to turn them on for your account." />
  }
  return (
    <Loaded query={saved} what="your instructions">
      {(data) => <Editor key={data.version} saved={data} />}
    </Loaded>
  )
}

function Editor({ saved }: { saved: Saved }) {
  const client = useQueryClient()
  const [text, setText] = useState(saved.text)
  const save = useSave()
  const long = new Blob([text]).size > MAX
  return (
    <div data-anchor="text" className="flex flex-col gap-3">
      <Textarea aria-label="Your instructions" placeholder="How you like to work: your style, your tools, and what agents should always or never do." value={text} onChange={(e) => setText(e.target.value)} className="min-h-72 font-hint text-sm" />
      <div className="flex items-center gap-3">
        <span className="flex-1 text-hint text-muted-foreground">{long ? <span className="text-destructive">Instructions are at most 64 KiB. Shorten them and save again.</span> : save.busy || save.error ? save.status : 'Cloud sessions read these first. A project can add its own instructions.'}</span>
        {save.error && (
          <Button size="sm" onClick={() => void client.invalidateQueries({ queryKey: ['instructions'] })}>
            Reload
          </Button>
        )}
        <Button
          variant="primary"
          loading={save.busy}
          disabled={long || text === saved.text}
          onClick={() => void save.save(async () => client.setQueryData(['instructions'], await call('instructions.set', { text, version: saved.version })), 'Saved. New cloud sessions will use them.')}
        >
          Save
        </Button>
      </div>
    </div>
  )
}
