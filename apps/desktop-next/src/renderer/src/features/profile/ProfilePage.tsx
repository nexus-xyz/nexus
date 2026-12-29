import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { PersonAvatar, PHOTO_DIALOG } from '@/features/faces'
import { Row, Section, useSave } from '@/features/settings'
import { useSignedIn } from '@/models/account'
import { useOrgs } from '@/models/orgs'
import { openOverlay } from '@/models/overlay'
import { call } from '@/services/platform'
import { Button, EmptyState, Input, Switch } from '@/ui'
import type { Profile } from '@shared/rest/profile'
import { PublishedItems } from './PublishedItems'

const queryKey = ['public-profile']

export function ProfilePage() {
  const personal = useOrgs().data?.find((org) => org.personal)
  const query = useQuery({ queryKey, queryFn: () => call('profile.read') })
  if (query.isPending) return <Section><Row label="Loading profile…" /></Section>
  if (!query.data) return <EmptyState title="Public profiles are unavailable" />
  return <Editor data={query.data} handle={personal?.slug} />
}

function Editor({ data, handle }: { data: Profile; handle?: string }) {
  const cache = useQueryClient()
  const save = useSave()
  const rename = useSave(['orgs'], ['me'], ['referrals'])
  const me = useSignedIn()?.user
  const [next, setNext] = useState<string>()
  const [title, setTitle] = useState<string>()
  const [links, setLinks] = useState<string[]>()
  const urls = links ?? Array.from({ length: 4 }, (_, i) => data.links[i]?.url ?? '')
  const update = (change: () => Promise<Profile>) => save.save(async () => {
    const result = await change()
    cache.setQueryData(queryKey, result)
  })
  const details = () => update(async () => {
    const values = urls.map((url) => url.trim()).filter(Boolean).map((value) => {
      const url = URL.canParse(value) && new URL(value)
      if (!url || url.protocol !== 'https:' || url.username || url.password) throw new Error('Enter links that start with https:// and have no login details.')
      return data.links.find((link) => link.url === value) ?? { label: url.host.slice(0, 40), url: url.href }
    })
    return call('profile.update', { ...(title !== undefined && { title: title.trim() || null }), ...(links && { links: values }) })
  }).then((ok) => {
    if (ok) { setTitle(undefined); setLinks(undefined) }
  })
  return (
    <>
      {handle && (
        <Section title="Handle" action={rename.status} foot="Your personal address changes too. Old links redirect for 90 days.">
          <div className="flex gap-2 py-3">
            <Input aria-label="Handle" value={next ?? handle} disabled={rename.busy} onChange={(e) => setNext(e.target.value)} />
            <Button disabled={!next?.trim() || next.trim() === handle} loading={rename.busy} onClick={() => {
              if (next) void rename.save(() => call('profile.handle', { handle: next.trim() })).then((ok) => ok && setNext(undefined))
            }}>Change</Button>
          </div>
        </Section>
      )}
      <Section title="Visibility" action={save.status}>
        <Row label="Public profile" hint={data.public && !data.shown ? 'Your organization keeps your profile private.' : 'Anyone can see a public profile.'}>
          <Switch label="Public profile" checked={data.public} disabled={save.busy} onCheckedChange={(value) => void update(() => call('profile.update', { public: value }))} />
        </Row>
        <Row label="Show activity">
          <Switch label="Show activity" checked={data.showActivity} disabled={save.busy} onCheckedChange={(showActivity) => void update(() => call('profile.update', { showActivity }))} />
        </Row>
      </Section>
      <Section title="Photo">
        <Row label="Profile photo" lead={<PersonAvatar person={me} name={handle ?? 'You'} size={40} />}>
          <Button size="sm" onClick={() => openOverlay(PHOTO_DIALOG)}>Change photo</Button>
        </Row>
      </Section>
      <Section title="Title and links">
        <div className="space-y-2 py-3">
          <Input aria-label="Title" placeholder="Title" disabled={save.busy} maxLength={160} value={title ?? data.title} onChange={(e) => setTitle(e.target.value)} />
          {urls.map((url, i) => (
            <Input key={i} aria-label={`Link ${i + 1}`} placeholder="https://" disabled={save.busy} value={url} onChange={(e) => setLinks(urls.map((one, at) => at === i ? e.target.value : one))} />
          ))}
          <Button disabled={save.busy || (title === undefined && !links)} onClick={() => void details()}>Save</Button>
        </div>
      </Section>
      <PublishedItems />
    </>
  )
}
