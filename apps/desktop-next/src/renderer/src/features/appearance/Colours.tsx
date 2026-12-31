import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect, useRef, useState } from 'react'
import { loadScenePictures } from '@/features/backgrounds'
import { confirm, Row, Section, useSave } from '@/features/settings'
import { useStanding } from '@/models/account'
import { navigate } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { call } from '@/services/platform'
import { Button, Select } from '@/ui'
import type { Choices, Palette } from '@shared/rest/colours'
import { chosenPalette, nexusColours, ownBackgrounds, withOwnBackground } from './chosenPalette'
import { BUILT_IN, manifest, readPalette, refusal } from './palette'
import { askBeforeWearing } from './themeLayout'

const queryKey = ['colour-themes']
export function Colours() {
  if (useStanding() === 'none') return (
    <Section title="Color themes" anchor="colours">
      <Row label="Sign in to use color themes" open={() => navigate('settings', { section: 'account' })} />
    </Section>
  )
  return <AccountColours />
}

function AccountColours() {
  const cache = useQueryClient()
  const file = useRef<HTMLInputElement>(null)
  const { data, isError, isFetching, refetch } = useQuery({ queryKey, queryFn: () => call('colours.read') })
  const save = useSave()
  const nexusHere = nexusColours((s) => s.on === true)
  const own = ownBackgrounds()
  useEffect(() => {
    if (!data || nexusHere) return
    // As it came, layout too: apply() checks it again each time, and wears it only when the rules accept it. With the
    // background this device keeps for it while the account can't (chosenPalette.ts).
    const entry = [...BUILT_IN, ...data.imported].find((one) => one.id === data.selected)
    chosenPalette.put('current', entry && withOwnBackground(entry.id, entry.theme))
  }, [data, nexusHere, own])
  const picture = useRef<HTMLInputElement>(null)
  const [preview, setPreview] = useState<Palette>()
  const [error, setError] = useState('')
  if (!data) return (
    <Section title="Color themes" anchor="colours">
      {isError || data === null ? (
        <Row label={<span role="alert">Couldn&apos;t load color themes.</span>}>
          <Button size="sm" loading={isFetching} onClick={() => void refetch()}>Try again</Button>
        </Row>
      ) : <Row label="Loading themes…" />}
    </Section>
  )
  const themes = [...BUILT_IN, ...data.imported]
  /** One that the person brought: only that can be published or removed. */
  const imported = data.imported.find((entry) => entry.id === data.selected)
  // As it is worn: its background too, where this device keeps it.
  const current = imported && { id: imported.id, theme: withOwnBackground(imported.id, imported.theme) }
  const refused = current && refusal(current.theme)
  // A background for the person's own theme, made once from a picture (publish/background.ts), or none.
  const setBackground = (chosen: File | null) => current && save.save(async () => {
    const [{ pictureAsBackground, saveBackground }, held] = await Promise.all([import('./publish/background'), loadScenePictures()])
    const done = chosen ? await pictureAsBackground(chosen, { call, held, choices: data, id: current.id }) : await saveBackground(call, data, current.id, undefined)
    ownBackgrounds.put(current.id, done.local)
    nexusColours.put('on', undefined)
    cache.setQueryData(queryKey, done.choices)
  })
  // Answers whether the theme was saved: a failed save shows in the row.
  const wear = (selected: string, imported: Choices['imported']) => save.save(async () => {
    const result = await call('colours.save', { selected, imported, version: data.version })
    // A choice of the person's: this device wears it again.
    nexusColours.put('on', undefined)
    cache.setQueryData(queryKey, result)
    setPreview(undefined)
  })
  // A theme whose layout opens a page asks first, as the shared rules say (themeLayout.ts). The person's Apply is
  // kept only once the theme is saved.
  const change = (selected: string, imported: Choices['imported'] = data.imported) => {
    const theme = imported.find((entry) => entry.id === selected)?.theme
    const ask = theme && askBeforeWearing(theme)
    if (!ask) return void wear(selected, imported)
    confirm({ title: `Use ${theme.name}?`, body: ask.question, action: 'Apply', run: () => ask.apply(() => wear(selected, imported)) })
  }
  const pick = async (chosen: File) => {
    setError('')
    setPreview(undefined)
    try {
      if (chosen.size > 2_000_000) throw new Error('Choose a theme smaller than 2 MB.')
      setPreview(readPalette(await chosen.text()))
    } catch (problem) {
      setError(problem instanceof SyntaxError ? 'Choose a JSON theme file.' : (problem as Error).message)
    }
  }
  return (
    <Section title="Color themes" anchor="colours" action={save.status} foot={error || (refused && `Couldn't use this theme, so Nexus colors are shown. ${refused}`) || (data.imported.length >= 8 ? 'Remove a theme before importing another.' : undefined)}>
      <Row label="Colors">
        <Select label="Colors" value={(!nexusHere && themes.find(({ id }) => id === data.selected)?.id) || 'nexus'} disabled={save.busy} onValueChange={(id) => change(id)}
          options={[{ value: 'nexus', label: 'Nexus' }, ...themes.map(({ id, theme }) => ({ value: id, label: theme.name }))]} />

        <input ref={file} type="file" accept=".json" className="hidden" aria-label="Theme file" onChange={(e) => {
          const chosen = e.target.files?.[0]
          e.target.value = ''
          if (chosen) void pick(chosen)
        }} />
        <Button size="sm" disabled={save.busy || data.imported.length >= 8} onClick={() => file.current?.click()}>Import…</Button>
      </Row>
      {preview && <Row label={preview.name} hint={
        <span className="mt-1 flex gap-1">{Object.values(manifest(preview)).flatMap((mode) => Object.values(mode)).slice(0, 8).map((color, i) => <span key={i} className="size-5 rounded-full border border-border" style={{ backgroundColor: color }} />)}</span>
      }>
        <Button size="sm" disabled={save.busy} onClick={() => setPreview(undefined)}>Cancel</Button>
        <Button size="sm" disabled={save.busy} onClick={() => {
          const id = 'custom-' + crypto.randomUUID().slice(0, 8)
          change(id, [...data.imported, { id, theme: preview }])
        }}>Apply</Button>
      </Row>}
      {current && <Row label={current.theme.name}>
        <Button size="sm" disabled={save.busy || !!refused} onClick={() => openOverlay('publish-theme', { id: current.id, theme: current.theme })}>Publish…</Button>
        <Button size="sm" disabled={save.busy} onClick={() => confirm({
          title: 'Remove this theme?', body: 'Nexus colors will return on your account.', action: 'Remove', danger: true,
          run: async () => {
            const result = await call('colours.save', { selected: 'nexus', imported: data.imported.filter(({ id }) => id !== current.id), version: data.version })
            cache.setQueryData(queryKey, result)
          },
        })}>Remove</Button>
      </Row>}
      {current && <Row label="Background" hint={current.theme.background === undefined ? 'A PNG of pixel art, drawn and animated behind New session.' : 'Drawn behind New session, and published with the theme.'}>
        <input ref={picture} type="file" accept="image/png" className="hidden" aria-label="Background picture" onChange={(e) => {
          const chosen = e.target.files?.[0]
          e.target.value = ''
          if (chosen) void setBackground(chosen)
        }} />
        {current.theme.background !== undefined && <Button size="sm" disabled={save.busy} onClick={() => void setBackground(null)}>Remove</Button>}
        <Button size="sm" loading={save.busy} disabled={save.busy} onClick={() => picture.current?.click()}>{current.theme.background === undefined ? 'Use a picture as background…' : 'Use another picture…'}</Button>
      </Row>}
    </Section>
  )
}
