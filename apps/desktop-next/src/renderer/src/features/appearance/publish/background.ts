import { backgroundJson } from '@shared/nexus-kit/theme-rules/background'
import type { Choices, Palette } from '@shared/rest/colours'
import { type Call, type Held, upload } from './publish'
import type { Ask, Png, Said } from './scene.worker'

// A picture becomes a theme's background once, when the theme is made: the app finds its pixel grid (or rebuilds it
// at about 256 art pixels wide), makes its mask, takes its horizon and sky colours from it, and gives it a gentle
// motion. Nothing is asked. Publishing later takes the theme as it is (publish.ts).

/** How the scene moves until the person changes it: art pixels a second the clouds slide, and how much the grass sways. */
export const MOTION = { clouds: 0.55, wind: 0.5 }

/** Reads a picture in a worker of its own, which ends with the answer. */
function work(ask: Ask): Promise<Said> {
  const worker = new Worker(new URL('./scene.worker.ts', import.meta.url), { type: 'module' })
  return new Promise<Said>((done) => {
    worker.onmessage = ({ data }: MessageEvent<Said>) => done(data)
    worker.onerror = () => done({ ok: false, problem: "Couldn't read this picture." })
    worker.postMessage(ask, [ask.bytes])
  }).finally(() => worker.terminate())
}

/**
 * Keeps one picture: on Gateway when it keeps pictures (the reference is then Gateway's), and on this device always,
 * so the scene draws at once and can be published later.
 */
async function keep(call: Call, held: Held, { png, hash }: Png, size: readonly [number, number]): Promise<`sha256:${string}`> {
  const asset = await upload(call, png, size)
  held.put(asset ? asset.slice(7) : hash, { png, sent: !!asset })
  return asset ?? `sha256:${hash}`
}

/** `theme` with `background`, or without one when it is undefined. */
const withBackground = (theme: Palette, background: unknown): Palette => {
  const rest = Object.fromEntries(Object.entries(theme).filter(([key]) => key !== 'background')) as unknown as Palette
  return background === undefined ? rest : { ...rest, background }
}

/**
 * Saves the person's theme `id` with `background` (or without one), and says what the account kept. A Gateway that
 * doesn't keep `background` in account themes yet refuses it or drops it: then the account keeps the theme without it,
 * and `local` is the background for this device to keep.
 */
export async function saveBackground(call: Call, choices: Choices, id: string, background: unknown): Promise<{ choices: Choices; local: unknown }> {
  const imported = (theme: (one: Palette) => Palette) => choices.imported.map((one) => (one.id === id ? { id, theme: theme(one.theme) } : one))
  const save = (list: Choices['imported']) => call('colours.save', { selected: id, imported: list, version: choices.version })
  let saved: Choices
  try {
    saved = await save(imported((theme) => withBackground(theme, background)))
  } catch (refused) {
    if (background === undefined) throw refused
    // Refused for its background? The theme without it is saved; else the first refusal stands.
    saved = await save(imported((theme) => withBackground(theme, undefined))).catch(() => Promise.reject(refused))
  }
  const kept = saved.imported.find((one) => one.id === id)?.theme.background
  return { choices: saved, local: background !== undefined && JSON.stringify(kept) !== JSON.stringify(background) ? background : undefined }
}

/** `file` as the background of the person's theme `id`: its scene and mask kept, the theme saved and to be worn. */
export async function pictureAsBackground(file: File, io: { call: Call; held: Held; choices: Choices; id: string }): Promise<{ choices: Choices; local: unknown; background: object }> {
  if (file.size > 20_000_000) throw new Error('This file is too big for a background. Choose a smaller picture.')
  const said = await work({ bytes: await file.arrayBuffer() })
  if (!said.ok) throw new Error(said.problem)
  const scene = await keep(io.call, io.held, said.scene, said.size)
  const mask = await keep(io.call, io.held, said.mask, said.size)
  const background = backgroundJson({ scene, mask, size: said.size, horizon: said.horizon, sky: said.sky, ...MOTION })
  return { ...(await saveBackground(io.call, io.choices, io.id, background)), background }
}
