import { useState } from 'react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Note, Row, Section, useSave, useWeb } from '@/features/settings'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { leaveFor, orgPath, site } from '@/services/site'
import { Button, Input, Select, Switch } from '@/ui'
import type { CompanyPage } from '@shared/rest/company'
import type { OrgSettings } from '@shared/rest/org'

const choices = [
  ['singleSignOn', 'Single sign-on'], ['directoryName', 'Name from a directory'], ['localSessions', 'Local sessions'],
  ['crashReports', 'Crash and error reports'], ['apiKeyExpiry', 'API key expiry'], ['personalMemory', 'Personal memory'],
] as const

export function MemberChoices({ settings }: { settings: OrgSettings }) {
  const save = useSave(['org'])
  return (
    <Section title="What members can change" anchor="member-choices" action={save.status} hint="Choose a setting for everyone or let each member decide.">
      {choices.map(([setting, label]) => {
        const lock = settings.memberChoices?.[setting]
        return (
          <Row key={setting} label={label} hint={lock && `Set by ${lock.by}`}>
            <Select label={label} disabled={save.busy} value={lock ? (lock.on ? 'on' : 'off') : 'own'}
              options={[{ value: 'own', label: 'Members decide' }, { value: 'on', label: 'Always on' }, { value: 'off', label: 'Always off' }]}
              onValueChange={(choice) => void save.save(async () => {
                try {
                  await call('company.lock', { setting, value: choice === 'own' ? null : choice === 'on' })
                } catch {
                  throw new Error('Changes to member settings are unavailable.')
                }
              })} />
          </Row>
        )
      })}
    </Section>
  )
}

const key = ['company-page']
export function Company() {
  const query = useQuery({ queryKey: key, queryFn: () => call('company.page'), retry: false })
  if (query.isPending) return null
  return query.data ? <Editor page={query.data} /> : <Note>Public pages are unavailable.</Note>
}

function Editor({ page }: { page: CompanyPage }) {
  const client = useQueryClient()
  const web = useWeb()
  const { orgSlug } = useAccess()
  const [title, setTitle] = useState<string>()
  const [links, setLinks] = useState<CompanyPage['links']>()
  const [address, setAddress] = useState<string>()
  const save = useSave()
  const rename = useSave(['me'], ['orgs'])
  const busy = save.busy || rename.busy
  const draft = links ?? page.links
  const retitled = title !== undefined && title.trim() !== page.title
  const update = async (change: Partial<CompanyPage>) => {
    try {
      client.setQueryData(key, await call('company.update', change))
    } catch {
      throw new Error('Could not update the public page. Check the details and try again.')
    }
  }
  const saveTitle = () => save.save(async () => {
    await update({ title: title!.trim() })
    setTitle(undefined)
  })
  const saveLinks = () => save.save(async () => {
    const values = draft.filter((one) => one.url.trim() || one.label.trim()).map((one) => {
      const url = URL.canParse(one.url) && new URL(one.url)
      if (!url || url.protocol !== 'https:' || url.username || url.password) throw new Error('Use https links without sign-in details.')
      return { label: one.label.trim() || url.host.slice(0, 40), url: url.href }
    })
    await update({ links: values })
    setLinks(undefined)
  })
  const toggle = (label: string, value: boolean, change: Partial<CompanyPage>, hint?: string) => (
    <Row label={label} hint={hint}>
      <Switch label={label} checked={value} disabled={busy} onCheckedChange={() => void save.save(() => update(change))} />
    </Row>
  )
  const next = address?.trim().toLowerCase()
  return (
    <Section title="Public page" anchor="public-page" action={save.status}>
      {toggle('Public page', page.public, { public: !page.public }, 'Anyone can see a public page.')}
      <Row label="Page address" hint="Changing this also changes your organization’s address.">
        <Input aria-label="Page address" value={address ?? orgSlug} disabled={busy} onChange={(e) => setAddress(e.target.value)} />
        {next && next !== orgSlug && <Button size="sm" disabled={busy || retitled || links !== undefined} onClick={() => void rename.save(async () => {
          try {
            const handle = await call('company.address', { handle: next })
            if (site) leaveFor(`${orgPath(handle)}/settings/general`)
            else setAddress(undefined)
          } catch {
            throw new Error('Could not change the address. Check that the name is available.')
          }
        })}>Change</Button>}
        {rename.status}
      </Row>
      <Row label="Description">
        <Input aria-label="Description" disabled={busy} maxLength={160} value={title ?? page.title} onChange={(e) => setTitle(e.target.value)} />
        {retitled && <Button size="sm" disabled={busy} onClick={() => void saveTitle()}>Save</Button>}
      </Row>
      {draft.map((link, index) => (
        <Row key={index} label={`Link ${index + 1}`}>
          <Input aria-label={`Link ${index + 1} name`} placeholder="Name" maxLength={40} disabled={busy} value={link.label} onChange={(e) => setLinks(draft.map((one, i) => i === index ? { ...one, label: e.target.value } : one))} />
          <Input aria-label={`Link ${index + 1} address`} placeholder="https://" disabled={busy} value={link.url} onChange={(e) => setLinks(draft.map((one, i) => i === index ? { ...one, url: e.target.value } : one))} />
          <Button size="sm" disabled={busy} onClick={() => setLinks(draft.filter((_, i) => i !== index))}>Remove</Button>
        </Row>
      ))}
      <Row label="Links">
        {draft.length < 4 && <Button size="sm" disabled={busy} onClick={() => setLinks([...draft, { label: '', url: '' }])}>Add link</Button>}
        {links !== undefined && <Button size="sm" disabled={busy} onClick={() => void saveLinks()}>Save</Button>}
      </Row>
      {toggle('Keep member profiles private', page.membersCap === 'private', { membersCap: page.membersCap === 'private' ? 'any' : 'private' }, 'While on, no member’s profile is public.')}
      {toggle('Show activity', page.showActivity, { showActivity: !page.showActivity }, 'Work by day. Never prompts, repositories or spend.')}
      {toggle('Show members with public profiles', page.showMembers, { showMembers: !page.showMembers })}
      {page.shown && <Row label="View public page" open={() => web.openSite('/' + encodeURIComponent(orgSlug))} away />}
    </Section>
  )
}
