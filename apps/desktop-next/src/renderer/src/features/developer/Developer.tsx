import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { confirm, Row, Section, useSave } from '@/features/settings'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, EmptyState, Input } from '@/ui'
import type { Client } from '@shared/rest/developer'

const queryKey = ['developer']

export function Developer() {
  const cache = useQueryClient()
  const query = useQuery({ queryKey, queryFn: () => call('developer.list') })
  const save = useSave(queryKey)
  const [name, setName] = useState('')
  const [chosen, setChosen] = useState<string[]>([])
  if (query.isPending) return <Section><Row label="Loading apps…" /></Section>
  if (!query.data)
    return (
      <div role="alert">
        <EmptyState
          title="Couldn't load developer apps"
          description="The server didn't return a list of apps."
          action={<Button size="sm" loading={query.isFetching} onClick={() => void query.refetch()}>Try again</Button>}
        />
      </div>
    )
  const { clients, scopes } = query.data
  const allowedScopes = scopes.filter((scope) => chosen.includes(scope))
  const ready = name.trim() && allowedScopes.length > 0 && !save.busy
  const revoke = (app: Client) => confirm({
    title: `Revoke “${app.name}”?`, body: 'This app will no longer be able to sign anyone in.', danger: true, action: 'Revoke',
    run: async () => {
      await call('developer.revoke', { id: app.id })
      await cache.invalidateQueries({ queryKey })
    },
  })
  return (
    <>
      <Section title="Register an app" action={save.status}>
        <form className="space-y-3 py-3" onSubmit={(event) => {
          event.preventDefault()
          if (!ready) return
          void save.save(async () => {
            const app = await call('developer.register', { name: name.trim(), allowedScopes })
            cache.setQueryData(queryKey, { scopes, clients: [app, ...clients] })
            setName('')
            setChosen([])
          })
        }}>
          <Input aria-label="App name" placeholder="App name" disabled={save.busy} maxLength={100} value={name} onChange={(e) => setName(e.target.value)} />
          <fieldset disabled={save.busy} className="flex flex-wrap gap-3 text-sm">
            <legend className="mb-2 text-muted-foreground">Permissions the app may request</legend>
            {scopes.map((scope) => (
              <label className="flex items-center gap-2" key={scope}>
                <input type="checkbox" checked={chosen.includes(scope)} onChange={(e) => setChosen(e.target.checked ? [...chosen, scope] : chosen.filter((one) => one !== scope))} />
                {scope}
              </label>
            ))}
          </fieldset>
          <Button type="submit" disabled={!ready} loading={save.busy}>Register</Button>
        </form>
      </Section>
      <Section title="Your apps">
        {!clients.length && <Row label="No apps registered yet" />}
        {clients.toSorted((a, b) => Number(!!a.revoked) - Number(!!b.revoked)).map((app) => (
          <Row key={app.id} label={app.name} hint={
            <span className="block break-all">
              <code className="selectable">{app.id}</code><br />
              {app.scopes.join(', ') || 'All third-party permissions'}<br />
              {app.rate === undefined ? 'Default rate' : `${app.rate} requests per minute`} · {app.concurrent === undefined ? 'Default concurrency' : `${app.concurrent} at once per person`}
              {app.revoked && <span className="block">Revoked {new Date(app.revoked).toLocaleDateString()} {app.reason}</span>}
            </span>
          }>
            <div className="flex flex-wrap gap-2">
              <Button size="sm" onClick={() => void navigator.clipboard.writeText(app.id).then(() => notify('Copied'), failed("Couldn't copy the ID"))}>Copy ID</Button>
              {!app.revoked && <Button size="sm" onClick={() => revoke(app)}>Revoke</Button>}
            </div>
          </Row>
        ))}
      </Section>
    </>
  )
}
