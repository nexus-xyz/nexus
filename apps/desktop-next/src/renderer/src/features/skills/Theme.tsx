import { useQueryClient } from '@tanstack/react-query'
import { useEffect, useState } from 'react'
import { askBeforeWearing, fromCatalog, wearChosen } from '@/features/appearance'
import { Note, Row, Section } from '@/features/settings'
import { useAccess } from '@/models/access'
import { kept } from '@/models/kept'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { useAim } from '@/ui/aim'
import { Button } from '@/ui'
import type { Install } from '@shared/rest/catalog'
import type { Palette } from '@shared/rest/colours'
import { FULL, installTheme, sourceKey } from './themeInstall'

/** The catalog item each imported theme came from, by its id: this device only (themeInstall.ts). */
const sources = kept<string>('theme-sources', { stays: true })

/** The colours a swatch shows of each mode, in this order, where the theme sets them. */
const SWATCH = ['nx-frame', 'nx-bg', 'nx-bg-raised', 'nx-fg', 'nx-primary', 'nx-line']

function Swatches({ mode, colours }: { mode: string; colours?: Record<string, string> }) {
  const shown = SWATCH.flatMap((token) => (colours?.[token] ? [colours[token]] : []))
  if (!shown.length) return null
  return (
    <span className="flex items-center gap-2">
      <span className="w-9 text-xs text-faint">{mode}</span>
      <span className="flex gap-1">
        {shown.map((colour, at) => (
          <span key={at} className="size-5 rounded-full border border-border" style={{ backgroundColor: colour }} />
        ))}
      </span>
    </span>
  )
}

/** What installing a theme wears, and the one click that does it. */
export function AddTheme({ item, referrer, renew }: { item: Install; referrer?: string; renew(): void }) {
  const client = useQueryClient()
  const { signedIn } = useAccess()
  // The theme as the account would keep it, and the question before a theme with a page is worn, as in Settings: shown
  // here, and the click on Install answers it.
  const [read, setRead] = useState<{ theme: Palette; ask: Awaited<ReturnType<typeof askBeforeWearing>> } | { why: string }>()
  useEffect(() => {
    let live = true
    const done = (got: NonNullable<typeof read>) => live && setRead(got)
    void fromCatalog(item.title, item.theme ?? {}).then(
      async (theme) => done({ theme, ask: await askBeforeWearing(theme).catch(() => null) }),
      (error: Error) => done({ why: error.message }),
    )
    return () => void (live = false)
  }, [item])
  const theme = read && 'theme' in read ? read.theme : undefined
  const ask = read && 'ask' in read ? read.ask : null
  const [busy, setBusy] = useState(false)
  const [result, setResult] = useState<{ done?: string; problem?: string; full?: boolean }>({})
  const aim = useAim(item.revision, !!theme && !busy && !result.done)

  const install = async () => {
    if (!theme) return
    setBusy(true)
    setResult({})
    const save = async () => {
      const got = await installTheme(item, theme, { call, referrer, sourceOf: (id) => sources.getState()[id] })
      if (got.kind === 'renew') return void renew()
      if (got.kind === 'full') return void setResult({ problem: FULL, full: true })
      sources.put(got.id, sourceKey(item))
      client.setQueryData(['colour-themes'], got.choices)
      wearChosen(theme)
      const done = `${theme.name} is installed and in use.`
      setResult({ done })
      notify(done, { tone: 'success' })
      return true
    }
    try {
      await (ask ? ask.apply(async () => (await save()) === true) : save())
    } catch (error) {
      setResult({ problem: (error as Error).message })
    } finally {
      setBusy(false)
    }
  }

  return (
    <>
      <Section title="What will be installed" foot="A copy of this version goes to your color themes and is worn at once.">
        <Row
          label={theme?.name ?? item.title}
          hint={
            <span className="mt-1 flex flex-col gap-1">
              <Swatches mode="Light" colours={theme?.light} />
              <Swatches mode="Dark" colours={theme?.dark} />
            </span>
          }
        />
        {theme?.layout !== undefined && <Row label="Layout" hint="It also arranges the workspace: which tools and places show, in its order." />}
        {theme?.background !== undefined && <Row label="Background" hint="It also draws a pixel scene behind New session. You can turn it off under Background." />}
      </Section>
      {read && 'why' in read && (
        <p role="alert" className="mb-3 text-sm text-destructive">
          {read.why}
        </p>
      )}
      {ask && !result.done && <Note>{ask.question} Installing it agrees to this.</Note>}
      {result.problem && (
        <p role="alert" className="mb-3 text-sm text-destructive">
          {result.problem}
        </p>
      )}
      {result.done && <Note>{result.done}</Note>}
      <div className="flex flex-wrap gap-2">
        <Button variant="primary" loading={busy} disabled={!theme || !!result.done || !signedIn} {...aim(() => void install())}>
          Install
        </Button>
        {result.full && <Button onClick={() => navigate('settings', { section: 'appearance' })}>Open Appearance</Button>}
      </div>
    </>
  )
}
