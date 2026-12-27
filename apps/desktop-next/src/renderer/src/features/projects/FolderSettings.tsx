import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import type { MemorySharing } from '@shared/contract/local'
import type { OverlayProps } from '@/models/registry'
import { useLists } from '@/models/sessions'
import { call } from '@/services/platform'
import { Button, Dialog, Switch, Tabs, TabsList, TabsTrigger } from '@/ui'

const memory: [MemorySharing, string, string][] = [
  ['off', 'Off', "Agents don't use shared memory."],
  ['repository', 'This repository only', "Agents save and read only this repository's notes."],
  ['shared', 'Shared', 'Agents save and read notes across all your projects.'],
]

/** A local project's folder: whether its own agent settings load, and what its agents remember. */
export function FolderSettingsDialog({ project, close }: OverlayProps<'folder-settings'>) {
  const client = useQueryClient()
  const name = useLists((lists) => lists.projects.find(({ id }) => id === project)?.name ?? 'Project')
  const folder = useQuery({ queryKey: ['folder', project], queryFn: () => call('local.folder', { project }), retry: false })
  const [error, setError] = useState<string>()
  const save = (change: Promise<void>, failed: string) => {
    setError(undefined)
    change.then(
      () => client.invalidateQueries({ queryKey: ['folder', project] }),
      (why: Error) => setError(`${failed}: ${why.message}`),
    )
  }
  const found = folder.data
  return (
    <Dialog open onOpenChange={(open) => !open && close()} title="Trust and memory" description={name} footer={<Button onClick={close}>Done</Button>}>
      <div className="flex flex-col gap-4 text-sm">
        {folder.isError && (
          <p role="alert" className="text-destructive">
            {folder.error.message}
          </p>
        )}
        {error && (
          <p role="alert" className="text-destructive">
            {error}
          </p>
        )}
        {found && (
          <>
            <div className="flex items-start justify-between gap-4">
              <div>
                <p className="font-medium">Trust this folder</p>
                <p className="text-muted-foreground">Agents use this project&apos;s own settings without asking.</p>
              </div>
              <Switch label="Trust this folder" checked={found.trusted === true} onCheckedChange={(trusted) => save(call('local.trustFolder', { project, trusted }), "Couldn't change trust for this folder")} />
            </div>
            <div className="flex flex-col items-start gap-1.5">
              <p className="font-medium">Memory</p>
              {found.memory === null ? (
                <p className="text-muted-foreground">Couldn&apos;t load this setting.</p>
              ) : (
                <>
                  <Tabs value={found.memory} onValueChange={(sharing) => save(call('local.shareMemory', { project, sharing: sharing as MemorySharing }), "Couldn't change the memory setting")}>
                    <TabsList aria-label="Memory">
                      {memory.map(([value, label]) => (
                        <TabsTrigger key={value} value={value}>
                          {label}
                        </TabsTrigger>
                      ))}
                    </TabsList>
                  </Tabs>
                  <p className="text-muted-foreground">
                    {memory.find(([value]) => value === found.memory)?.[2]}
                  </p>
                </>
              )}
            </div>
          </>
        )}
      </div>
    </Dialog>
  )
}
