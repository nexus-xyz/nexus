import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { useCopy } from '@/models/copies'
import { download, useDownloads } from '@/models/downloads'
import { samePerson } from '@/models/scope'
import { addProject, useLists } from '@/models/sessions'
import { call, platform } from '@/services/platform'
import { Button } from '@/ui'
import { progress } from './copyStatus'

export function MissingCopy({ project, cloud }: { project: string; cloud(): void }) {
  const request = useQuery({ queryKey: ['project', project], queryFn: () => call('projects.get', { project }), retry: false })
  const state = useDownloads((s) => s[project])
  const [checking, setChecking] = useState(false)
  const [error, setError] = useState('')
  const repos = request.data?.repos.map(({ name }) => name)
  const choose = async () => {
    if (!repos) return
    const same = samePerson()
    setChecking(true)
    setError('')
    try {
      const folder = await call('app.pickProjectFolder', { repositories: repos })
      if (!same() || folder === null) return
      if (!folder) return setError("This folder's Git remote doesn't match a repository in this project.")
      const id = await addProject(folder)
      if (!same() || !id) return
      const local = useLists.getState().projects.find((one) => one.id === id)
      if (local?.cloud && local.cloud !== project) return setError('This folder belongs to another project.')
      useCopy.put(project, id)
    } catch {
      setError("Couldn't check this folder. Try again.")
    } finally {
      setChecking(false)
    }
  }
  if (state?.running) return <p role="status" className="mt-2 px-3 text-sm text-muted-foreground">{progress(state.clone)}</p>
  return (
    <div className="mt-2 flex flex-wrap items-center gap-2">
      {repos && <p className="w-full text-sm text-muted-foreground">This project isn't on this computer yet. A download puts {repos.length === 1 ? 'its repository' : `its ${repos.length} repositories`} in your home folder.</p>}
      {(error || state?.error || request.isError) && <p role="alert" className="w-full text-sm text-destructive">{error || state?.error || "Couldn't load the repositories."}</p>}
      <Button size="sm" disabled={checking || request.isPending} onClick={() => {
        setError('')
        if (request.isError) void request.refetch()
        else void download(project)
      }}>{state?.error || request.isError ? 'Try again' : 'Download'}</Button>
      {platform().has.folderPicker && <Button size="sm" disabled={checking || !repos?.length} onClick={() => void choose()}>Use a folder I have</Button>}
      {(state?.error || request.isError) && <Button size="sm" variant="ghost" onClick={cloud}>Run in the cloud</Button>}
    </div>
  )
}
