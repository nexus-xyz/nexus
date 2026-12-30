import { useMemo, useRef, useState } from 'react'
import { PixelScene, type PixelSceneBackground, useReduced } from '@/features/backgrounds'
import { notify } from '@/models/notices'
import type { OverlayProps } from '@/models/registry'
import { call } from '@/services/platform'
import { Button, Dialog } from '@/ui'
import { Range } from '../Range'
import { publishTheme, type Ready } from './publish'
import type { Ask, Said } from './scene.worker'

/** Reads a picture in a worker of its own, which ends with the answer. */
function work(ask: Ask): Promise<Said> {
  const worker = new Worker(new URL('./scene.worker.ts', import.meta.url), { type: 'module' })
  return new Promise<Said>((done) => {
    worker.onmessage = ({ data }: MessageEvent<Said>) => done(data)
    worker.onerror = () => done({ ok: false, problem: "Couldn't read this picture." })
    worker.postMessage(ask, [ask.bytes])
  }).finally(() => worker.terminate())
}

/** What the preview draws in place of the references, which Gateway gives only once the pictures are uploaded. */
const UNSENT = `sha256:${'0'.repeat(64)}` as const
const png = (base64: string) => `data:image/png;base64,${base64}`
/** Larger than this is no picture of pixel art. */
const MAX_FILE = 20_000_000

type Background = Ready & { period: number | null; madeMask: string }

/**
 * Publishes the worn theme, with an optional background: a PNG of pixel art, rebuilt on its own grid when it was drawn
 * bigger, with a mask made from it (or the person's own). The preview is the scene as the app draws it.
 */
export function PublishTheme({ id, theme, close }: OverlayProps<'publish-theme'>) {
  const [background, setBackground] = useState<Background>()
  const [reading, setReading] = useState(false)
  const [publishing, setPublishing] = useState(false)
  const [problem, setProblem] = useState('')
  const [drawable, setDrawable] = useState(true)
  // The chosen picture, and the size of its art pixels when the person says it: its grid could not be found, or they
  // correct the one that was.
  const [picture, setPicture] = useState<File>()
  const [pixel, setPixel] = useState<number>()
  const sceneFile = useRef<HTMLInputElement>(null)
  const maskFile = useRef<HTMLInputElement>(null)
  const moving = !useReduced()

  const read = async (file: File, kind: 'scene' | 'mask', period?: number) => {
    setProblem('')
    if (file.size > MAX_FILE) return setProblem('This file is too big for a background. Choose a smaller picture.')
    setReading(true)
    const bytes = await file.arrayBuffer()
    const said = await work(kind === 'mask' && background ? { kind, bytes, size: background.size } : { kind: 'scene', bytes, period })
    setReading(false)
    if (kind === 'scene' && (said.ok || said.noGrid)) setPicture(file)
    if (!said.ok) {
      if (said.noGrid) setPixel((now) => now ?? 4)
      return setProblem(said.problem)
    }
    setDrawable(true)
    if (said.kind === 'mask') return setBackground((now) => now && { ...now, mask: said.mask })
    setPixel(said.period ?? 1)
    setBackground((now) => ({ scene: said.scene, mask: said.mask, madeMask: said.mask, size: said.size, horizon: said.horizon, sky: said.sky, clouds: now?.clouds ?? 1, wind: now?.wind ?? 1, period: said.period }))
  }
  const change = (part: Partial<Background>) => setBackground((now) => now && { ...now, ...part })

  const scene = useMemo<PixelSceneBackground | null>(
    () => (background ? { scene: UNSENT, mask: UNSENT, size: background.size, horizon: background.horizon, sky: background.sky, clouds: background.clouds, wind: background.wind } : null),
    [background],
  )
  const images = useMemo(() => (background ? { scene: png(background.scene), mask: png(background.mask) } : null), [background?.scene, background?.mask]) // eslint-disable-line react-hooks/exhaustive-deps

  const publish = async () => {
    setPublishing(true)
    setProblem('')
    try {
      await publishTheme(call, { id, theme }, background)
      notify('Theme published', { tone: 'success' })
      close()
    } catch (error) {
      setProblem((error as Error).message)
      setPublishing(false)
    }
  }

  const own = background && background.mask !== background.madeMask
  const busy = reading || publishing
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !publishing && close()}
      title="Publish this theme?"
      description="Anyone can find and use these colors, and the background if you add one."
      className="w-[min(560px,calc(100vw-32px))]"
      footer={
        <>
          <Button disabled={publishing} onClick={close}>Cancel</Button>
          <Button variant="primary" loading={publishing} disabled={busy || (!!background && !drawable)} onClick={() => void publish()}>Publish</Button>
        </>
      }
    >
      <input ref={sceneFile} type="file" accept="image/png" className="hidden" aria-label="Background picture" onChange={(e) => {
        const chosen = e.target.files?.[0]
        e.target.value = ''
        if (chosen) void read(chosen, 'scene')
      }} />
      <input ref={maskFile} type="file" accept="image/png" className="hidden" aria-label="Background mask" onChange={(e) => {
        const chosen = e.target.files?.[0]
        e.target.value = ''
        if (chosen) void read(chosen, 'mask')
      }} />
      {!background ? (
        <div className="flex items-center justify-between gap-3">
          <div className="text-sm text-muted-foreground">
            {theme.background === undefined ? 'Background (optional): a PNG of pixel art. Nexus draws and animates it behind New session.' : "This theme's background is published with it. Add a PNG of pixel art to replace it."}
          </div>
          <Button size="sm" loading={reading} disabled={busy} onClick={() => sceneFile.current?.click()}>{picture ? 'Choose another…' : 'Add…'}</Button>
        </div>
      ) : (
        <>
          <div className="relative aspect-video w-full overflow-hidden rounded-md ring-1 ring-border">
            {scene && images && drawable && <PixelScene scene={scene} images={images} moving={moving} failed={() => setDrawable(false)} />}
            {!drawable && <p className="absolute inset-0 flex items-center justify-center p-4 text-center text-sm text-muted-foreground">This computer can&apos;t draw the preview, so it can&apos;t check this background.</p>}
          </div>
          <div className="flex items-center gap-2 text-sm text-muted-foreground">
            <span className="min-w-0 flex-1">
              {background.size[0]}×{background.size[1]} pixels{background.period ? `, rebuilt from its ${Math.round(background.period * 100) / 100}-pixel grid` : ''}. Sky:
            </span>
            {background.sky.map((colour, at) => <span key={at} className="size-4 shrink-0 rounded-full border border-border" style={{ backgroundColor: colour }} title={colour} />)}
          </div>
          <div>
            <Range label="Horizon" min={0.2} max={0.8} step={0.01} value={background.horizon} shown={`${Math.round(background.horizon * 100)}%`} disabled={busy} onChange={(horizon) => change({ horizon })} />
            <Range label="Cloud speed" min={0} max={4} step={0.1} value={background.clouds} shown={background.clouds.toFixed(1)} disabled={busy} onChange={(clouds) => change({ clouds })} />
            <Range label="Wind" min={0} max={1} step={0.05} value={background.wind} shown={`${Math.round(background.wind * 100)}%`} disabled={busy} onChange={(wind) => change({ wind })} />
          </div>
          <div className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
            <span className="min-w-0 flex-1">{own ? 'Mask: your own.' : 'Mask: made from the picture.'}</span>
            {own ? (
              <Button size="sm" disabled={busy} onClick={() => change({ mask: background.madeMask })}>Use the made one</Button>
            ) : (
              <Button size="sm" loading={reading} disabled={busy} onClick={() => maskFile.current?.click()}>Use my own mask…</Button>
            )}
            <Button size="sm" disabled={busy} onClick={() => sceneFile.current?.click()}>Change picture…</Button>
            <Button size="sm" disabled={busy} onClick={() => {
              setBackground(undefined)
              setPicture(undefined)
              setPixel(undefined)
            }}>Remove</Button>
          </div>
        </>
      )}
      {picture && pixel !== undefined && (
        <div className="flex items-center gap-2">
          <div className="min-w-0 flex-1">
            <Range label="Art pixel size" min={1} max={16} step={0.1} value={pixel} shown={pixel === 1 ? 'as is' : `${pixel.toFixed(1)} px`} disabled={busy} onChange={setPixel} />
          </div>
          <Button size="sm" loading={reading} disabled={busy || pixel === (background ? (background.period ?? 1) : undefined)} onClick={() => void read(picture, 'scene', pixel)}>Rebuild</Button>
        </div>
      )}
      {problem && <p role="alert" className="text-sm text-destructive">{problem}</p>}
    </Dialog>
  )
}
