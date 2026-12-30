import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect, useRef, useState } from 'react'
import { confirm, Row, Section, useSave } from '@/features/settings'
import { useStanding } from '@/models/account'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Select } from '@/ui'
import type { Choices, Palette } from '@shared/rest/colours'
import { chosenPalette, nexusColours } from './chosenPalette'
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
  useEffect(() => {
    if (!data || nexusHere) return
    // As it came, layout too: apply() checks it again each time, and wears it only when the rules accept it.
    chosenPalette.put('current', [...BUILT_IN, ...data.imported].find((entry) => entry.id === data.selected)?.theme)
  }, [data, nexusHere])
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
  const current = data.imported.find((entry) => entry.id === data.selected)
  const refused = current && refusal(current.theme)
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
        <Button size="sm" disabled={save.busy || !!refused} onClick={() => confirm({
          title: 'Publish this theme?', body: 'Anyone can find and use these colors.', action: 'Publish',
          run: async () => {
            await call('colours.publish', { slug: current.id, title: current.theme.name, summary: current.theme.description || current.theme.name, manifest: manifest(current.theme) })
            notify('Theme published', { tone: 'success' })
          },
        })}>Publish</Button>
        <Button size="sm" disabled={save.busy} onClick={() => confirm({
          title: 'Remove this theme?', body: 'Nexus colors will return on your account.', action: 'Remove', danger: true,
          run: async () => {
            const result = await call('colours.save', { selected: 'nexus', imported: data.imported.filter(({ id }) => id !== current.id), version: data.version })
            cache.setQueryData(queryKey, result)
          },
        })}>Remove</Button>
      </Row>}
    </Section>
  )
}
