import { type KeyboardEvent, useState } from 'react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { confirm, Note, Row, SaveButton, Section, useSave, useWeb, Waiting } from '@/features/settings'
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

const RESERVED = 'That address is reserved.'
const REFUSED: Record<string, string> = {
  handle_taken: 'That address is taken.',
  handle_reserved: RESERVED,
  handle_lookalike: RESERVED,
  handle_invalid: 'Use 3 to 63 letters, digits and single hyphens.',
  rename_too_soon: 'The address changed less than 30 days ago.',
}

const key = ['company-page']
export function Company() {
  const query = useQuery({ queryKey: key, queryFn: () => call('company.page'), retry: false })
  if (query.isPending) return <Waiting what="the public page" />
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
  const busy = save.busy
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
  // Every old link redirects for 90 days, then the address is free for anyone (Gateway's handle rules).
  const changeAddress = (handle: string) => confirm({
    title: `Change the address to ${handle}?`,
    body: `Links to ${orgSlug} redirect here for 90 days. After that, anyone can take ${orgSlug}. You can change the address again in 30 days.`,
    action: 'Change address',
    run: async () => {
      try {
        const saved = await call('company.address', { handle })
        if (site) leaveFor(`${orgPath(saved)}/settings/general`)
        else setAddress(undefined)
      } catch (error) {
        throw new Error(REFUSED[(error as { code?: string }).code ?? ''] ?? 'Could not change the address. Try again later.', { cause: error })
      }
    },
  })
  const toggle = (label: string, value: boolean, change: Partial<CompanyPage>, hint?: string) => (
    <Row label={label} hint={hint}>
      <Switch label={label} checked={value} disabled={busy} onCheckedChange={() => void save.save(() => update(change))} />
    </Row>
  )
  const next = address?.trim().toLowerCase() ?? ''
  const changing = !!next && next !== orgSlug
  const canChange = changing && !busy && !retitled && links === undefined
  const enter = (enabled: boolean, run: () => void) => (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== 'Enter' || event.nativeEvent.isComposing || !enabled || busy) return
    event.preventDefault()
    run()
  }
  return (
    <Section title="Public page" anchor="public-page" action={save.status}>
      {toggle('Public page', page.public, { public: !page.public }, 'Anyone can see a public page.')}
      <Row label="Page address" hint="This is also your organization’s address.">
        <Input data-long className="w-56!" aria-label="Page address" onKeyDown={enter(canChange, () => changeAddress(next))} value={address ?? orgSlug} disabled={busy} onChange={(e) => setAddress(e.target.value)} />
        {changing && <Button size="sm" className="order-first animate-fade" disabled={!canChange} onClick={() => changeAddress(next)}>Change</Button>}
      </Row>
      <Row label="Description">
        <Input data-long className="w-56!" aria-label="Description" onKeyDown={enter(retitled, saveTitle)} disabled={busy} maxLength={160} value={title ?? page.title} onChange={(e) => setTitle(e.target.value)} />
        <SaveButton aria-label="Save description" changed={retitled} disabled={busy} onClick={() => void saveTitle()} />
      </Row>
      <Row label="Links">
        {draft.length < 4 && <Button size="sm" disabled={busy} onClick={() => setLinks([...draft, { label: '', url: '' }])}>Add link</Button>}
        <SaveButton aria-label="Save links" changed={links !== undefined} disabled={busy} onClick={() => void saveLinks()} />
      </Row>
      {draft.map((link, index) => (
        <Row key={index} label={`Link ${index + 1}`}>
          <Input aria-label={`Link ${index + 1} name`} placeholder="Name" onKeyDown={enter(links !== undefined, saveLinks)} maxLength={40} disabled={busy} value={link.label} onChange={(e) => setLinks(draft.map((one, i) => i === index ? { ...one, label: e.target.value } : one))} />
          <Input aria-label={`Link ${index + 1} address`} placeholder="https://" onKeyDown={enter(links !== undefined, saveLinks)} disabled={busy} value={link.url} onChange={(e) => setLinks(draft.map((one, i) => i === index ? { ...one, url: e.target.value } : one))} />
          <Button size="sm" disabled={busy} onClick={() => setLinks(draft.filter((_, i) => i !== index))}>Remove</Button>
        </Row>
      ))}
      {toggle('Keep member profiles private', page.membersCap === 'private', { membersCap: page.membersCap === 'private' ? 'any' : 'private' }, 'While on, no member’s profile is public.')}
      {toggle('Show activity', page.showActivity, { showActivity: !page.showActivity }, 'Work by day. Never prompts, repositories or spend.')}
      {toggle('Show members with public profiles', page.showMembers, { showMembers: !page.showMembers })}
      {page.shown && <Row label="View public page" open={() => web.openSite('/' + encodeURIComponent(orgSlug))} away />}
    </Section>
  )
}
