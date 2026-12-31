import { useQuery } from '@tanstack/react-query'
import { useRef, useState } from 'react'
import { Note, Row, SaveButton, Section, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { useOrgs } from '@/models/orgs'
import { call } from '@/services/platform'
import { Avatar, Button, Input } from '@/ui'
import type { Member } from '@shared/rest/members'

export function Identity() {
  const access = useAccess()
  const orgs = useOrgs()
  const current = orgs.data?.find((org) => org.id === access.org)
  const [saved, setSaved] = useState<{ name: string; logo: string }>()
  const [draft, setDraft] = useState<string>()
  const file = useRef<HTMLInputElement>(null)
  const { busy, save, status } = useSave(['me'], ['orgs'])
  const [forLogo, setForLogo] = useState(false)
  const name = saved?.name ?? access.orgName
  const logo = saved?.logo ?? current?.logo
  const typed = draft?.trim() ?? ''
  if (access.personal || !access.can('org.settings')) return <Row label={access.personal ? 'Personal' : name} lead={<Avatar name={name} src={logo} size={28} square />} />
  const update = (change: { name: string } | { imageUrl: null } | File) => save(async () => {
    setForLogo(change instanceof File || 'imageUrl' in change)
    try {
      if (change instanceof File && (change.size > 1024 * 1024 || !['image/jpeg', 'image/webp', 'image/png'].includes(change.type))) throw new Error()
      const body = change instanceof File ? { type: change.type, data: btoa(Array.from(new Uint8Array(await change.arrayBuffer()), (byte) => String.fromCharCode(byte)).join('')) } : change
      setSaved(await call('org.identity', body))
      if ('name' in body) setDraft(undefined)
    } catch {
      throw new Error(change instanceof File ? 'Check that the logo is a PNG, JPEG or WebP up to 1 MB and that uploads are available.' : 'Organization changes are unavailable. Try again later.')
    }
  })
  return (
    <>
      <Row label="Organization name">
        {!forLogo && status}
        <Input data-long className="w-56!" aria-label="Organization name" maxLength={80} disabled={busy} value={draft ?? name} onChange={(e) => setDraft(e.target.value)} />
        <SaveButton aria-label="Save organization name" changed={!!typed && typed !== name} disabled={busy} onClick={() => void update({ name: typed })} />
      </Row>
      <Row label="Logo" lead={<Avatar name={name} src={logo} size={28} square />} hint="PNG, JPEG or WebP up to 1 MB">
        {forLogo && status}
        <input ref={file} type="file" className="hidden" accept="image/png,image/jpeg,image/webp" aria-label="Logo file" onChange={(e) => {
          const chosen = e.target.files?.[0]
          e.target.value = ''
          if (chosen) void update(chosen)
        }} />
        <Button size="sm" disabled={busy} onClick={() => file.current?.click()}>Upload</Button>
        {logo && <Button size="sm" disabled={busy} onClick={() => void update({ imageUrl: null })}>Remove</Button>}
      </Row>
    </>
  )
}

export function BillingManagers({ members }: { members: Member[] }) {
  const query = useQuery({ queryKey: ['billing-managers'], queryFn: () => call('org.managers'), retry: false })
  const { busy, save, status } = useSave(['billing-managers'])
  const admins = members.filter((person) => person.role === 'admin')
  const managers = query.data
  if (query.isPending) return null
  return (
    <Section title="Who can manage billing" action={status} hint="Admins you allow can change the plan, cards, seats, credits and usage limit.">
      {!managers ? <Note>Billing permissions are unavailable.</Note> : !admins.length ? <Note>There are no admins yet.</Note> : admins.map((person) => {
        const allow = !managers.includes(person.userId)
        const name = person.name || person.email
        return (
          <Row key={person.userId} label={name} hint={allow ? 'No billing access' : 'Can manage billing'}>
            <Button size="sm" disabled={busy} onClick={() => void save(async () => {
              try {
                await call('org.manager', { user: person.userId, allow })
              } catch {
                throw new Error('Could not change billing access. Refresh and try again.')
              }
            })}>{allow ? 'Allow' : 'Remove access'}</Button>
          </Row>
        )
      })}
    </Section>
  )
}
