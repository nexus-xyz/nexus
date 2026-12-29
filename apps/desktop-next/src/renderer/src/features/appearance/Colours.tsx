import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect, useRef, useState } from 'react'
import { confirm, Row, Section, useSave } from '@/features/settings'
import { call } from '@/services/platform'
import { Button, Select } from '@/ui'
import type { Choices, Palette } from '@shared/rest/colours'
import { chosenPalette } from './chosenPalette'
import { manifest, readPalette } from './palette'
import { askBeforeWearing, wornForm } from './themeLayout'

const queryKey = ['colour-themes']
export function Colours() {
  const cache = useQueryClient()
  const file = useRef<HTMLInputElement>(null)
  const { data } = useQuery({ queryKey, queryFn: () => call('colours.read') })
  const save = useSave()
  useEffect(() => {
    if (!data) return
    const theme = data.imported.find((entry) => entry.id === data.selected)?.theme
    chosenPalette.put('current', theme && wornForm(theme))
  }, [data])
  const [preview, setPreview] = useState<Palette>()
  const [error, setError] = useState('')
  if (!data) return <Section title="Color themes" anchor="colours"><Row label={data === null ? 'Color themes are unavailable' : 'Loading themes…'} /></Section>
  const current = data.imported.find((entry) => entry.id === data.selected)
  const wear = (selected: string, imported: Choices['imported']) => save.save(async () => {
    const result = await call('colours.save', { selected, imported, version: data.version })
    cache.setQueryData(queryKey, result)
    setPreview(undefined)
  })
  // A theme whose layout opens a page asks first, as the shared rules say (themeLayout.ts).
  const change = (selected: string, imported: Choices['imported'] = data.imported) => void (async () => {
    const theme = imported.find((entry) => entry.id === selected)?.theme
    const ask = theme && (await askBeforeWearing(theme))
    if (!ask) return wear(selected, imported)
    confirm({ title: `Use ${theme.name}?`, body: ask.question, action: 'Apply', run: async () => (ask.agree(), wear(selected, imported)) })
  })()
  const pick = async (chosen: File) => {
    setError('')
    setPreview(undefined)
    try {
      if (chosen.size > 65536) throw new Error('Choose a theme smaller than 64 KB.')
      setPreview(readPalette(await chosen.text()))
    } catch (problem) {
      setError(problem instanceof SyntaxError ? 'Choose a JSON theme file.' : (problem as Error).message)
    }
  }
  return (
    <Section title="Color themes" anchor="colours" action={save.status} foot={error || (data.imported.length >= 8 ? 'Remove a theme before importing another.' : undefined)}>
      <Row label="Colors">
        <Select label="Colors" value={current?.id ?? 'nexus'} disabled={save.busy} onValueChange={(id) => change(id)}
          options={[{ value: 'nexus', label: 'Nexus' }, ...data.imported.map(({ id, theme }) => ({ value: id, label: theme.name }))]} />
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
        <Button size="sm" disabled={save.busy} onClick={() => confirm({
          title: 'Publish this theme?', body: 'Anyone can find and use these colors.', action: 'Publish',
          run: async () => {
            await call('colours.publish', { slug: current.id, title: current.theme.name, summary: current.theme.description || current.theme.name, manifest: manifest(current.theme) })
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
