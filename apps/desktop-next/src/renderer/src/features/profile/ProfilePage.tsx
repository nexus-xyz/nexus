import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useRef, useState } from 'react'
import { Row, Section, useSave } from '@/features/settings'
import { useOrgs } from '@/models/orgs'
import { call } from '@/services/platform'
import { Avatar, Button, EmptyState, Input, Switch } from '@/ui'
import type { Profile } from '@shared/rest/profile'

const queryKey = ['public-profile']

async function square(file: File) {
  if (!['image/jpeg', 'image/png', 'image/webp'].includes(file.type)) throw new Error('Choose a JPEG, PNG or WebP photo.')
  const photo = await createImageBitmap(file)
  try {
    const canvas = document.createElement('canvas')
    canvas.width = canvas.height = 512
    const context = canvas.getContext('2d')
    if (!context) throw new Error("Couldn't resize your photo.")
    const side = Math.min(photo.width, photo.height)
    context.drawImage(photo, (photo.width - side) / 2, (photo.height - side) / 2, side, side, 0, 0, 512, 512)
    return canvas.toDataURL('image/jpeg', 0.9).slice('data:image/jpeg;base64,'.length)
  } finally {
    photo.close()
  }
}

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
  const file = useRef<HTMLInputElement>(null)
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
        <Row label="Profile photo" lead={<Avatar name={handle ?? 'You'} src={data.photoUrl || undefined} size={40} />}>
          <input ref={file} type="file" className="hidden" accept="image/png,image/jpeg,image/webp" onChange={(event) => {
            const chosen = event.target.files?.[0]
            event.target.value = ''
            if (chosen) void update(async () => call('profile.photo', { data: await square(chosen) }))
          }} />
          <Button size="sm" disabled={save.busy} onClick={() => file.current?.click()}>Upload</Button>
          {data.photoUrl && <Button size="sm" disabled={save.busy} onClick={() => void update(() => call('profile.update', { photoUrl: null }))}>Remove</Button>}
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
    </>
  )
}
