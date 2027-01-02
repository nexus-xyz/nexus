import { useQuery } from '@tanstack/react-query'
import { Copy } from 'lucide-react'
import { useState } from 'react'
import { confirm, Loaded, Note, Row, SaveButton, Section, useWeb } from '@/features/settings'
import { useAccess } from '@/models/access'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Input, Select, Switch } from '@/ui'
import type { OrgSettings } from '@shared/rest/org'
import { Company, MemberChoices } from './Company'
import { Identity } from './Identity'
import { IncognitoPolicy } from './Incognito'
import { SyncedSessions } from './SyncedSessions'

const ACCESS = [{ value: 'public', label: 'Anyone with the link' }, { value: 'named', label: 'Specific people' }, { value: 'off', label: 'No one outside' }]
const WHO = [{ value: 'everyone', label: 'Everyone' }, { value: 'admins', label: 'Owners and admins' }]

const change = (now: string, after: string) => `Now: ${now}. After: ${after}.`
function selection(options: { value: string; label: string }[], now: string, after: string) {
  const label = (key: string) => options.find((one) => one.value === key)?.label ?? key
  return change(label(now), label(after))
}

/** Every change here is for the whole organization, so it asks first. */
const ask = (title: string, name: string, value: unknown, body?: string) =>
  confirm({ title, body, action: 'Save', run: () => call('org.setSetting', { name, value }).then(() => void notify(savedText(name, value), { tone: 'success' })) })

/** What the desktop app says once a change is saved. */
function savedText(name: string, value: unknown): string {
  if (name === 'requireDeviceApprovals') return value ? 'Saved. New devices now need approval from a trusted device.' : 'Saved. New devices no longer need approval.'
  if (name === 'chatRetentionDays') return 'Saved. Messages older than this are deleted.'
  if (name === 'webSearch.engine') return value === 'off' ? 'Saved. Web search is off.' : 'Saved.'
  if (name === 'artifacts.pages' && value === false) return 'Saved. Pages no longer open, shared or not.'
  if (name === 'artifacts.pages.public' && value === false) return 'Saved. Public page links no longer open.'
  return name.startsWith('artifacts.') ? 'Saved. Links already shared keep working until revoked.' : 'Saved.'
}

export function General() {
  const access = useAccess()
  const web = useWeb()
  const change = access.can('org.settings')
  const settings = useQuery({ queryKey: ['org'], queryFn: () => call('org.settings') })
  return (
    <>
      {!change && <Note>Only organization admins can change this.</Note>}
      <Section anchor="identity">
        <Identity />
        {web.site && (
          <Row label="Address" hint={web.url('').replace(/^https:\/\//, '')}>
            <Button size="sm" icon={Copy} onClick={() => void navigator.clipboard.writeText(web.url('')).then(() => notify('Copied'))}>
              Copy
            </Button>
          </Row>
        )}
      </Section>
      <Loaded query={settings} what="the organization's settings">
        {(s) => <Fields settings={s} lock={!change} />}
      </Loaded>
    </>
  )
}

function Toggle({ label, hint, name, value, lock, anchor }: { label: string; hint?: string; name: string; value: boolean; lock: boolean; anchor?: string }) {
  return (
    <Row label={label} hint={hint} lock={lock} anchor={anchor}>
      <Switch label={label} checked={value} onCheckedChange={(on) => ask(`Turn ${on ? 'on' : 'off'} “${label}”?`, name, on, 'It applies to everyone in the organization.')} />
    </Row>
  )
}

function Fields({ settings: s, lock }: { settings: OrgSettings; lock: boolean }) {
  const [days, setDays] = useState(s.retentionDays === null ? '' : String(s.retentionDays))
  const access = useAccess()
  const review = useQuery({ queryKey: ['org', 'review'], queryFn: () => call('org.reviewLevel'), retry: false })
  const reviewLock = !access.can('policy.manage') && (lock || 'Only owners and admins can change this.')
  const reviewers = REVIEW.map(([value, label]) => ({ value, label: review.data?.usual && value === review.data.level ? `${label} (default)` : label }))
  const valid = /^\d+$/.test(days) && Number(days) >= 1 && Number(days) <= 3650
  return (
    <>
      {!lock && !access.personal && <><Company /><MemberChoices settings={s} /></>}
      {s.synced && <SyncedSessions synced={s.synced} lock={lock} />}
      {s.mobileHidden && access.role === 'owner' && !access.personal && (
        <Section title="Phone app" hint="What members find in its menu." anchor="phone-app">
          {PLACES.map(([id, label]) => (
            <Row key={id} label={label}>
              <Switch label={`Show ${label} in the phone app`} checked={!s.mobileHidden!.includes(id)} onCheckedChange={(on) => ask(`${on ? 'Show' : 'Hide'} “${label}” in the phone app?`, 'hiddenMobilePlaces', on ? s.mobileHidden!.filter((one) => one !== id) : [...s.mobileHidden!, id], 'It applies to everyone in the organization.')} />
            </Row>
          ))}
        </Section>
      )}
      {s.sharing && (
        <Section title="External sharing" anchor="sharing">
          <Row label="External access" lock={lock}>
            <Select
              label="External access"
              value={s.sharing.external}
              options={ACCESS}
              onValueChange={(v) => ask('Change who can open shared sessions and artifacts?', 'artifacts.external', v, selection(ACCESS, s.sharing!.external, v))}
            />
          </Row>
          {s.sharing.external !== 'off' && (
            <>
              <Row label="Who can share externally" lock={lock}>
                <Select label="Who can share externally" value={s.sharing.who} options={WHO} onValueChange={(v) => ask('Change who can share externally?', 'artifacts.external.who', v, selection(WHO, s.sharing!.who, v))} />
              </Row>
              <Domains key={`allow:${s.sharing.allow}`} label="Allowed email domains" list={s.sharing.allow} save={(allow) => ask('Change the allowed email domains?', 'artifacts.external.domains', { allow, deny: s.sharing!.deny }, change(s.sharing!.allow.join(', ') || 'Any domain', allow.join(', ') || 'Any domain'))} lock={lock} />
              <Domains key={`deny:${s.sharing.deny}`} label="Blocked email domains" list={s.sharing.deny} save={(deny) => ask('Change the blocked email domains?', 'artifacts.external.domains', { allow: s.sharing!.allow, deny }, change(s.sharing!.deny.join(', ') || 'None', deny.join(', ') || 'None'))} lock={lock} />
              {s.sharing.external === 'public' && <Expiry key={`expiry:${s.sharing.maxDays}`} maxDays={s.sharing.maxDays} required={s.sharing.required} lock={lock} />}
              <Toggle label="Include source references in shared sessions" hint="File paths, code excerpts and repository names." name="artifacts.external.code" value={s.sharing.code} lock={lock} />
              <Toggle label="Allow external viewers to continue sessions" name="artifacts.external.continue" value={s.sharing.continue} lock={lock} />
            </>
          )}
        </Section>
      )}
      {s.sharing?.pagesSupported && (
        <Section title="Pages" anchor="pages">
          <Toggle label="Allow members to create and share pages" hint="If you turn this off, existing pages stop opening." name="artifacts.pages" value={s.sharing.pages} lock={lock} />
          <Toggle label="Public links to pages" name="artifacts.pages.public" value={s.sharing.pagesPublic} lock={lock} />
          <Toggle label="Live data on pages" hint="Read-only. An owner approves each query first." name="artifacts.pages.queries" value={s.sharing.pagesQueries} lock={lock} />
        </Section>
      )}
      <Section title="History and agents" anchor="chats">
        <Row label="Session retention" hint={`Days to keep sessions with no project${s.defaultRetentionDays ? `, ${s.defaultRetentionDays} by default` : ''}. Older messages and shared links are deleted for everyone. Coding agent sessions and sessions with Nexus aren't deleted.`} lock={lock} anchor="retention">
          <div className="w-20"><Input aria-label="Days to keep sessions with no project" inputMode="numeric" value={days} aria-invalid={days !== '' && !valid} onChange={(e) => setDays(e.target.value)} /></div>
          <SaveButton changed={days !== '' && Number(days) !== s.retentionDays} disabled={!valid} onClick={() => ask(`Keep sessions with no project for ${days} days?`, 'chatRetentionDays', Number(days), "Older messages are deleted for everyone and can't be recovered.")} />
        </Row>
        <IncognitoPolicy settings={s} lock={lock} />
        <Toggle label="Allow personal plans" hint="Agents can run on a person's own plan. Nexus shows the usage, but model policies and budgets don't apply." name="agentSubscriptions" value={s.agentSubscriptions} lock={lock} anchor="personal-plans" />
        {s.searchEngine ? (
          <>
            <Row label="Web search" anchor="web-search" lock={lock} hint={`Search queries go to the provider of the model that runs them.${s.searchEngine !== 'off' && s.searchHeldBack ? ` ${HELD_BACK}` : ''}`}>
              <Switch label="Web search" checked={s.searchEngine !== 'off'} onCheckedChange={(on) => ask(`Turn web search ${on ? 'on' : 'off'}?`, 'webSearch.engine', on ? 'borrowed' : 'off', on && s.searchHeldBack ? HELD_BACK : undefined)} />
            </Row>
            {s.searchEngine !== 'off' && s.searchModel !== undefined && <SearchModel current={s.searchModel} lock={lock} />}
          </>
        ) : (
          <Note>This Nexus server can&apos;t change web search settings yet.</Note>
        )}
        {s.requireDeviceApprovals !== null && <Toggle label="Require approvals for new devices" hint="The member approves it on one of their trusted devices." name="requireDeviceApprovals" value={s.requireDeviceApprovals} lock={lock} anchor="device-approvals" />}
      </Section>
      {(review.data?.level || review.error) && (
        <Section title="Code review" anchor="review">
          {review.data ? (
            <Row label="Automated reviews" hint="What Nexus Review and other automated reviewers can do on your pull requests." lock={reviewLock}>
              <Select
                label="Automated reviews"
                value={review.data.level}
                options={reviewers}
                onValueChange={(level) => confirm({ title: 'Change what automated reviewers can do?', body: selection(reviewers, review.data.level, level), action: 'Save', run: () => call('org.setReviewLevel', { level }) })}
              />
            </Row>
          ) : (
            <Row label={<span role="alert">Couldn&apos;t load the code review settings</span>} hint={review.error!.message}>
              <Button size="sm" loading={review.isFetching} onClick={() => void review.refetch()}>Try again</Button>
            </Row>
          )}
        </Section>
      )}
    </>
  )
}

const PLACES = [['assistant', 'Nexus'], ['artifacts', 'Artifacts'], ['customize', 'Customize']] as const
const REVIEW = [['full', 'Approve and request changes'], ['request_changes', 'Request changes only'], ['comment', 'Comment only']] as const
const HELD_BACK = "Search doesn't run right now, because your organization uses zero data retention or a domain list. Nexus doesn't support search with those yet."

/** Domains as typed: split on commas, spaces and semicolons, lowercased, without a leading @. */
const domains = (text: string) => text.split(/[,;\s]+/).map((d) => d.replace(/^@+/, '').toLowerCase()).filter(Boolean)

function Domains({ label, list, lock, save }: { label: string; list: string[]; lock: boolean; save(list: string[]): void }) {
  const [text, setText] = useState(list.join(', '))
  return (
    <Row label={label} lock={lock}>
      <div className="w-56"><Input aria-label={label} placeholder="Any domain" value={text} onChange={(e) => setText(e.target.value)} /></div>
      <SaveButton aria-label={`Save: ${label}`} changed={domains(text).join() !== list.join()} onClick={() => save(domains(text))} />
    </Row>
  )
}

function Expiry({ maxDays, required, lock }: { maxDays: number | null; required: boolean; lock: boolean }) {
  const [text, setText] = useState(maxDays === null ? '' : String(maxDays))
  const days = text === '' ? null : Number(text)
  const valid = text === '' || (/^\d+$/.test(text) && days! >= 1 && days! <= 3650)
  const limit = (n: number | null) => n === null ? 'No limit' : n === 1 ? '1 day' : `${n} days`
  const set = (title: string, value: { maxDays: number | null; required: boolean }) => ask(title, 'artifacts.external.expiry', value, value.maxDays !== maxDays ? change(limit(maxDays), limit(value.maxDays)) : undefined)
  return (
    <>
      <Row label="Maximum expiry for public links" hint="In days, 1 to 3650. Leave empty for no limit." lock={lock}>
        <div className="w-20"><Input aria-label="Maximum expiry for public links, in days" inputMode="numeric" placeholder="No limit" value={text} aria-invalid={!valid} onChange={(e) => setText(e.target.value)} /></div>
        <SaveButton aria-label="Save: link expiry" changed={days !== maxDays} disabled={!valid} onClick={() => set('Change the maximum expiry for public links?', { maxDays: days, required })} />
      </Row>
      <Row label="Require an expiry for public links" lock={lock}>
        <Switch label="Require an expiry for public links" checked={required} onCheckedChange={(on) => set(on ? 'Require an expiry for public links?' : 'Allow public links that never expire?', { maxDays, required: on })} />
      </Row>
    </>
  )
}

function SearchModel({ current, lock }: { current: string; lock: boolean }) {
  const models = useQuery({ queryKey: ['models'], queryFn: () => call('policy.models') })
  const options = [
    { value: 'default', label: "The session's model (the cheapest one on Auto)" },
    { value: 'cheapest', label: 'The cheapest model that can search' },
    ...(models.data ?? []).filter((m) => m.allowed && m.searches).map((m) => ({ value: m.id, label: m.name })),
  ]
  if (!options.some((o) => o.value === current)) {
    const listed = models.data?.find((m) => m.id === current)
    options.push({ value: current, label: !models.data ? current : listed ? `${listed.name} (blocked by your policy)` : `${current} (not available)` })
  }
  return (
    <Row label="Search model" hint="People who aren't allowed to use this model can't search." lock={lock}>
      <Select label="Search model" value={current} options={options} onValueChange={(v) => ask('Change the search model?', 'webSearch.model', v === 'default' ? null : v, selection(options, current, v))} />
    </Row>
  )
}
