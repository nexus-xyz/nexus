import { type Background, backgroundJson, parseBackground } from '@shared/nexus-kit/theme-rules/background'
import type { Json } from '@shared/nexus-kit/theme-rules/json'
import { Refusal } from '@shared/nexus-kit/theme-rules/refusal'
import type { Palette } from '@shared/rest/colours'
import { loadScenePictures } from '@/features/backgrounds'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { ACCOUNT_TOKEN, themeName } from '../catalogTheme'
import { chosenPalette, ownBackgrounds, wearChosen, withOwnBackground } from '../chosenPalette'
import { accountForm } from '../palette'
import { type Given, sceneFrom, wearMade } from './background'
import type { Held } from './publish'

// A background an agent proposes with its interface change (agent-window/preview.ts): a picture, made into a scene the
// same automatic way as "Use a picture as background", or a scene with its mask, or a scene already on Gateway. It
// shows at once; on the person's Keep it is worn with the colours on screen, as the person's own theme, so that
// "Publish current theme" publishes it.

type Mode = Record<string, string>
export interface Colours {
  light?: Mode
  dark?: Mode
}
export interface Refused {
  code: string
  at: string
  message: string
}

const PNG = /^(?:data:image\/png;base64,)?([A-Za-z0-9+/]+={0,2})$/
/** The bytes of a PNG an agent gave as base64 (a `data:image/png;base64,` address or the bare text), or null. */
function bytesOf(text: unknown): ArrayBuffer | null {
  const base64 = typeof text === 'string' ? PNG.exec(text.replace(/\s+/g, ''))?.[1] : undefined
  if (!base64) return null
  try {
    const raw = atob(base64)
    const bytes = new Uint8Array(raw.length)
    for (let at = 0; at < raw.length; at++) bytes[at] = raw.charCodeAt(at)
    return bytes.buffer
  } catch {
    return null
  }
}

const refused = (code: string, at: string, message: string): { refused: Refused } => ({ refused: { code, at: at ? `background.${at}` : 'background', message } })
const NUMBERS = ['horizon', 'sky', 'clouds', 'wind'] as const

/**
 * The scene an agent's `background` draws, ready to show (its pictures held on this device), or why it can't be. It is
 * `{ picture }`; or `{ scene, mask }` as PNGs, with any of `horizon`, `sky`, `clouds`, `wind`; or a whole pixel scene
 * whose pictures are already on Gateway (`sha256:` references).
 */
export async function sceneOfProposal(raw: unknown, held?: Held): Promise<{ scene: Background } | { refused: Refused }> {
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) return refused('bad_background', '', 'A background is an object: { picture } or { scene, mask } as PNG data.')
  const given = raw as Record<string, unknown>
  if (typeof given.scene === 'string' && given.scene.startsWith('sha256:')) {
    const read = parseBackground({ kind: 'pixel-scene', ...given } as Json)
    return read instanceof Refusal ? refused(read.code, read.at, 'A scene already on Nexus is a whole pixel scene: kind, scene, mask, size, horizon, sky, clouds and wind.') : { scene: read }
  }
  const extra = Object.keys(given).find((key) => !['kind', 'picture', 'scene', 'mask', ...NUMBERS].includes(key))
  if (extra) return refused('bad_background', extra, 'A background holds picture, or scene and mask, and horizon, sky, clouds and wind.')
  const input = 'picture' in given ? { picture: bytesOf(given.picture) } : { scene: bytesOf(given.scene), mask: bytesOf(given.mask) }
  const missing = Object.entries(input).find(([, bytes]) => !bytes)?.[0]
  if (missing) return refused('bad_asset', missing, 'Give each picture as a PNG in base64 (data:image/png;base64,…).')
  let scene: Background
  try {
    scene = await sceneFrom(input as { picture: ArrayBuffer } | { scene: ArrayBuffer; mask: ArrayBuffer }, given as Given, held ?? (await loadScenePictures()))
  } catch (error) {
    return refused('bad_asset', 'picture' in input ? 'picture' : 'scene', (error as Error).message)
  }
  // The numbers it gave, within the rules' bounds.
  const checked = parseBackground(backgroundJson(scene) as Json)
  return checked instanceof Refusal ? refused(checked.code, checked.at, 'Horizon is 0.2 to 0.8, sky 2 to 6 colours #rrggbb, clouds 0 to 4, wind 0 to 1.') : { scene: checked }
}

/** `theme` with `colours` (catalog names) over its own. */
function withColours(theme: Palette, colours: Colours): Palette {
  const out: Palette = { ...theme }
  for (const mode of ['light', 'dark'] as const) {
    const over = Object.fromEntries(Object.entries(colours[mode] ?? {}).flatMap(([name, value]) => (ACCOUNT_TOKEN[name] ? [[ACCOUNT_TOKEN[name], value]] : [])))
    if (Object.keys(over).length) out[mode] = { ...theme[mode], ...over }
  }
  return out
}

/**
 * Wears `scene` with `colours` (what is on screen, catalog names): in the person's own theme when they wear one, else
 * as a new theme of their own made from the one they wear. Saved to the account, the background kept on this device
 * where the account can't keep it. Throws in words.
 */
export async function wearProposal(scene: Background, colours: Colours, held?: Held): Promise<void> {
  const choices = await call('colours.read')
  if (!choices) throw new Error('Sign in to keep a background in your theme.')
  const own = choices.imported.find((one) => one.id === choices.selected)
  const worn = own?.theme ?? chosenPalette.getState().current ?? { version: 1 as const, name: 'My theme' }
  const name = themeName(worn.name)
  const taken = new Set(choices.imported.map((one) => one.id))
  const stem = `custom-${name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40) || 'theme'}`
  let id = own?.id ?? stem
  for (let n = 2; !own && taken.has(id); n++) id = `${stem}-${n}`
  const made = accountForm(withColours({ ...worn, name }, colours), "Couldn't keep these colors.")
  const done = await wearMade({ call, held: held ?? (await loadScenePictures()), choices, id, made }, scene)
  ownBackgrounds.put(id, done.local)
  const theme = done.choices.imported.find((one) => one.id === id)?.theme
  if (theme) wearChosen(withOwnBackground(id, theme))
  queryClient.setQueryData(['colour-themes'], done.choices)
}
