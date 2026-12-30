import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { PersonAvatar, PHOTO_DIALOG } from '@/features/faces'
import { Loaded, Row, Section, useSave, useWeb } from '@/features/settings'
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
  return (
    <Loaded query={query} what="your profile">
      {(data) => data ? <Editor data={data} handle={personal?.slug} /> : <EmptyState title="Public profiles are unavailable" />}
    </Loaded>
  )
}

function Editor({ data, handle }: { data: Profile; handle?: string }) {
  const cache = useQueryClient()
  const visibility = useSave()
  const about = useSave()
  // Both changes return the whole profile. Don't let an older reply replace a newer one.
  const busy = visibility.busy || about.busy
  const rename = useSave(['orgs'], ['me'], ['referrals'])
  const me = useSignedIn()?.user
  const web = useWeb()
  const [next, setNext] = useState<string>()
  const [title, setTitle] = useState<string>()
  const [links, setLinks] = useState<string[]>()
  const urls = links ?? Array.from({ length: 4 }, (_, i) => data.links[i]?.url ?? '')
  const newHandle = next?.trim()
  const canRename = !!newHandle && newHandle !== handle && !rename.busy
  const canSave = !busy && (title !== undefined || !!links)
  const update = (by: typeof visibility, change: () => Promise<Profile>) => by.save(async () => {
    const result = await change()
    cache.setQueryData(queryKey, result)
  })
  const details = () => update(about, async () => {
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
          <form className="flex gap-2 py-3" onSubmit={(event) => {
            event.preventDefault()
            if (canRename) void rename.save(() => call('profile.handle', { handle: newHandle })).then((ok) => ok && setNext(undefined))
          }}>
            <Input aria-label="Handle" value={next ?? handle} disabled={rename.busy} onChange={(e) => setNext(e.target.value)} />
            <Button type="submit" disabled={!canRename} loading={rename.busy}>Change</Button>
          </form>
        </Section>
      )}
      <Section title="Visibility" action={visibility.status}>
        <Row label="Public profile" hint={data.public && !data.shown ? 'Your organization keeps your profile private.' : 'Anyone can see a public profile.'}>
          {data.shown && handle && web.site && <Button size="sm" onClick={() => web.openUrl(`${web.site}/${encodeURIComponent(handle)}`)}>View</Button>}
          <Switch label="Public profile" checked={data.public} disabled={busy} onCheckedChange={(value) => void update(visibility, () => call('profile.update', { public: value }))} />
        </Row>
        <Row label="Show activity">
          <Switch label="Show activity" checked={data.showActivity} disabled={busy} onCheckedChange={(showActivity) => void update(visibility, () => call('profile.update', { showActivity }))} />
        </Row>
      </Section>
      <Section title="Photo">
        <Row label="Profile photo" lead={<PersonAvatar person={me} name={handle ?? 'You'} size={40} />}>
          <Button size="sm" onClick={() => openOverlay(PHOTO_DIALOG)}>Change photo</Button>
        </Row>
      </Section>
      <Section title="Title and links">
        <form className="space-y-2 py-3" onSubmit={(event) => {
          event.preventDefault()
          if (canSave) void details()
        }}>
          <Input aria-label="Title" placeholder="Title" disabled={busy} maxLength={160} value={title ?? data.title} onChange={(e) => setTitle(e.target.value)} />
          {urls.map((url, i) => (
            <Input key={i} aria-label={`Link ${i + 1}`} placeholder="https://" disabled={busy} value={url} onChange={(e) => setLinks(urls.map((one, at) => at === i ? e.target.value : one))} />
          ))}
          <div className="flex items-center gap-2">
            <Button type="submit" loading={about.busy} disabled={!canSave}>Save</Button>
            {!about.busy && about.status}
          </div>
        </form>
      </Section>
      <PublishedItems />
    </>
  )
}
