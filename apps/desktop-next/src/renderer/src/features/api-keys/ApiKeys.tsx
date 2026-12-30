import { navigate } from '@/models/navigation'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Copy } from 'lucide-react'
import { useState } from 'react'
import { confirm, Loaded, Row, Section, useWeb } from '@/features/settings'
import type { Token } from '@shared/rest/keys'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Input } from '@/ui'

const day = (at: string) => (at ? new Date(at).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' }) : '')

export function ApiKeys() {
  const client = useQueryClient()
  const web = useWeb()
  const tokens = useQuery({ queryKey: ['keys'], queryFn: () => call('keys.list') })
  const [name, setName] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  // The secret lives only here, and goes with the page.
  const [made, setMade] = useState<{ label: string; secret: string } | null>(null)
  const [copied, setCopied] = useState(false)

  const create = async () => {
    setBusy(true)
    setError('')
    try {
      const { token, secret } = await call('keys.create', { label: name.trim() })
      setMade({ label: token.label, secret })
      setCopied(false)
      setName('')
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
      await client.invalidateQueries({ queryKey: ['keys'] })
    }
  }

  const revoke = (tokens: Token[], title: string, body: string, action: string) =>
    confirm({
      title,
      body,
      action,
      danger: true,
      run: async () => {
        for (const one of tokens) await call('keys.revoke', { id: one.id })
      },
    })

  return (
    <>
      <Section title="New key" foot="A key has the same access as you." anchor="new-key">
        <form
          className="flex flex-wrap items-center gap-2 py-3"
          onSubmit={(e) => {
            e.preventDefault()
            if (name.trim()) void create()
          }}
        >
          <Input aria-label="Key name" placeholder="CI deploy bot" value={name} onChange={(e) => setName(e.target.value)} className="min-w-52 flex-1" />
          <Button type="submit" variant="primary" loading={busy} disabled={!name.trim()}>
            Create key
          </Button>
        </form>
        {error && (
          <p role="alert" className="py-3 text-sm text-destructive">
            {error}
          </p>
        )}
        {made && (
          <div className="py-3">
            <p className="mb-2 text-sm text-foreground">“{made.label}” is ready. Copy it now. You won&apos;t be able to see it again.</p>
            <div className="flex items-center gap-2">
              <code className="selectable min-w-0 flex-1 rounded-control bg-sunk px-2.5 shadow-sunk py-1.5 font-hint text-sm break-all">{made.secret}</code>
              <Button
                size="sm"
                icon={Copy}
                onClick={() =>
                  void navigator.clipboard.writeText(made.secret).then(
                    () => setCopied(true),
                    () => notify("Couldn't copy. Select the key and copy it.", { tone: 'error' }),
                  )
                }
              >
                {copied ? 'Copied' : 'Copy'}
              </Button>
              <Button size="sm" variant="ghost" onClick={() => setMade(null)}>
                Done
              </Button>
            </div>
          </div>
        )}
      </Section>
      <Loaded query={tokens} what="your keys">
        {(all) => {
          const keys = all.filter((one) => one.kind === 'api')
          const apps = all.filter((one) => one.kind !== 'api')
          const others = apps.filter((one) => !one.current)
          const those = others.length === 1 ? `“${others[0]!.label || others[0]!.prefix}”` : `${others.length} other apps`
          return (
            <>
              <Section title="Your keys" anchor="keys">
                {keys.map((one) => (
                  <Row key={one.id} label={one.label || one.prefix} hint={`${one.prefix}… · created ${day(one.createdAt)} · ${one.expiresAt ? `expires ${day(one.expiresAt)}` : 'never expires'}`}>
                    <Button size="sm" onClick={() => revoke([one], `Revoke “${one.label || one.prefix}”?`, 'Scripts using it stop working.', 'Revoke key')}>
                      Revoke
                    </Button>
                  </Row>
                ))}
                {keys.length === 0 && <Row label="No keys yet" hint="Create one above for a script or a CI job." />}
              </Section>
              <Section
                title={`Signed-in apps (${apps.length})`}
                anchor="apps"
                action={
                  others.length > 0 && (
                    <Button size="sm" onClick={() => revoke(others, `Sign out ${those}?`, 'This app stays signed in.', 'Sign out')}>
                      Sign out {those}
                    </Button>
                  )
                }
              >
                {apps.map((one) => (
                  <Row key={one.id} label={one.label || one.prefix} hint={`Since ${day(one.createdAt)}${one.current ? ' · this app' : ''}`}>
                    {!one.current && (
                      <Button size="sm" onClick={() => revoke([one], `Sign out “${one.label || one.prefix}”?`, 'That app will need to sign in again.', 'Sign out')}>
                        Sign out
                      </Button>
                    )}
                  </Row>
                ))}
              </Section>
            </>
          )
        }}
      </Loaded>
      <Section title="For developers" anchor="api">
        <Row label="API reference" open={() => web.openSite('/api')} away />
        <Row label="Developer apps" hint="Register a fork of a Nexus app and get its client ID." open={() => navigate('settings', { section: 'developer' })} />
      </Section>
    </>
  )
}
