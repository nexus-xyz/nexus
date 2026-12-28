import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { site } from '@/services/site'
import { Button, Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'

type From = { params: Parameters<typeof call<'analytics.export'>>[1]; make?: never } | { params?: never; /** The file's text, of figures the page holds. */ make(): string }

/** The session and JSON Lines files can be had here: not in a browser until the website passes their calls on. */
export function useExportsPassed(): boolean {
  const passed = useQuery({ queryKey: ['usage', 'exports-passed'], queryFn: () => call('analytics.exportsPassed'), enabled: !!site, staleTime: Infinity, retry: false })
  return !site || passed.data === true
}

/** Saves Gateway's file, or one made here, through the app's own save dialog. */
export function Export({ params, make, name }: From & { name: string }) {
  const access = useAccess()
  const [state, setState] = useState<{ busy?: boolean; said?: string }>({})
  const lines = useExportsPassed() && !!params
  const run = async (format: 'csv' | 'jsonl' = 'csv') => {
    setState({ busy: true })
    try {
      const text = params ? await call('analytics.export', { ...params, format }) : make!()
      const saved = await call('app.saveText', { name: `nexus-${name}-${access.orgSlug}-${new Date().toISOString().slice(0, 10)}.${format}`, text })
      setState({ said: saved ? 'Saved.' : '' })
    } catch (error) {
      setState({ said: `The file didn't download: ${(error as Error).message}` })
    }
  }
  return (
    <>
      {state.said && <span role="status" className="text-sm text-muted-foreground">{state.said}</span>}
      {lines ? (
        <Menu>
          <MenuTrigger asChild>
            <Button size="sm" loading={state.busy}>
              Export
            </Button>
          </MenuTrigger>
          <MenuContent align="end">
            <MenuItem onSelect={() => void run('csv')}>CSV</MenuItem>
            <MenuItem onSelect={() => void run('jsonl')}>JSON Lines</MenuItem>
          </MenuContent>
        </Menu>
      ) : (
        <Button size="sm" loading={state.busy} onClick={() => void run()}>
          Export CSV
        </Button>
      )}
    </>
  )
}
