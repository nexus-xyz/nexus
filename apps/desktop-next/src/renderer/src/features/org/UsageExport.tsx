import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { site } from '@/services/site'
import { Button, Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'

type From = { params: Parameters<typeof call<'analytics.export'>>[1]; make?: never } | { params?: never; /** The file's text, of figures the page holds. */ make(): string }

/** The rest of a file that stopped at the server's row limit. */
interface Next {
  more: { cursor: string; from?: string; to?: string }
  part: number
  format: 'csv' | 'jsonl'
  asked?: string
}

/** The session and JSON Lines files can be had here: not in a browser until the website passes their calls on. */
export function useExportsPassed(): boolean {
  const passed = useQuery({ queryKey: ['usage', 'exports-passed'], queryFn: () => call('analytics.exportsPassed'), enabled: !!site, staleTime: Infinity, retry: false })
  return !site || passed.data === true
}

/** Saves Gateway's file, or one made here, through the app's own save dialog. */
export function Export({ params, make, name }: From & { name: string }) {
  const access = useAccess()
  const [state, setState] = useState<{ busy?: boolean; said?: string; next?: Next }>({})
  // The next part belongs to the figures that were asked for: other days or filters start a new file.
  const asked = JSON.stringify(params)
  const lines = useExportsPassed() && !!params
  const run = async (format: 'csv' | 'jsonl' = 'csv', next?: Next) => {
    setState({ busy: true })
    try {
      const file = params ? await call('analytics.export', { ...params, ...next?.more, format }) : { text: make!() }
      const part = next?.part ?? 1
      const saved = await call('app.saveText', { name: `nexus-${name}-${access.orgSlug}-${new Date().toISOString().slice(0, 10)}${part > 1 ? `-part${part}` : ''}.${format}`, text: file.text })
      // Not saved: the same part is offered again.
      if (!saved) return setState(next ? { next } : {})
      if (file.next) setState({ said: 'Saved. The file is full, and there is more.', next: { more: file.next, part: part + 1, format, asked } })
      else setState({ said: file.unsure ? 'Saved. The file may not hold everything: choose fewer days to be sure.' : 'Saved.' })
    } catch (error) {
      setState({ next, said: `The file didn't download: ${(error as Error).message}` })
    }
  }
  return (
    <>
      {state.said && <span role="status" className="text-sm text-muted-foreground">{state.said}</span>}
      {state.next && state.next.asked === asked && (
        <Button size="sm" disabled={state.busy} onClick={() => void run(state.next!.format, state.next)}>
          Export part {state.next.part}
        </Button>
      )}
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
