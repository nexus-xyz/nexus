import type { FilmComposition, FilmProblem, FilmScene, FilmSound, FilmSource } from '../contract'

// What goes between the four parts of Video. A film's page and the process that builds it run a project's own code, so
// all they say is checked here before anybody uses it: the kind, the type and the size of each field.
//
//   window ⇄ film page    `ToFilm`, `FromFilm`      a port: play, seek, point, and the clock
//   main   ⇄ film page    `ToPage`, `FromPage`      a port: which film to show, and when a frame is really drawn
//   main   ⇄ worker       `ToWorker`, `FromWorker`  what to build, and what came out

// ---- Window ⇄ film page ----------------------------------------------------------------------------------------

/** `seq` goes up with each seek. The film answers the newest one and skips the others. */
export type ToFilm =
  | { kind: 'play' }
  | { kind: 'pause' }
  /** Set drag only for intermediate pointer moves. Send the final frame without it, even if unchanged. */
  | { kind: 'seek'; seq: number; frame: number; drag?: boolean }
  | { kind: 'rate'; rate: number }
  | { kind: 'volume'; volume: number; muted: boolean }
  /** Plays this part again and again. Null: the whole film once. */
  | { kind: 'loop'; range: { from: number; to: number } | null }
  /** `element`: the person points at a thing. `area`: they draw a box. Null: they stop. */
  | { kind: 'point'; at: 'element' | 'area' | null }

/** Where the film is. Between two of these the window counts on by itself. `sent` is `Date.now()` in the film's page. */
export interface FilmClock {
  revision: string
  frame: number
  sent: number
  rate: number
  playing: boolean
  /** It waits for a file, so the frame stands still although it plays. */
  waiting: boolean
  /** The newest seek that is drawn. */
  seq: number
}
export interface FilmPicked {
  revision: string
  frame: number
  /** Parts of the picture, 0 to 1. */
  area: { x: number; y: number; width: number; height: number }
  /** What the person pointed at. Null: only an area. */
  element: { text: string; selector: string; source: FilmSource | null } | null
}
export type FromFilm =
  | ({ kind: 'clock' } & FilmClock)
  | ({ kind: 'picked' } & FilmPicked)
  /** The person left pointing with Escape. */
  | { kind: 'left' }
  /** A key pressed while the film has the keyboard, such as `Shift+ArrowLeft`. */
  | { kind: 'key'; key: string }

// ---- Main ⇄ film page ------------------------------------------------------------------------------------------

/** Addresses in the film's own scheme. */
export interface FilmParts {
  revision: string
  /** The module whose `default` is the film's component, and `props` what it gets. */
  film: string
  composition: FilmComposition
}
export type ToPage =
  | { kind: 'show'; id: number; parts: FilmParts; frame: number }
  /** Draws these frames beside each other, each `width` wide and with its number, for one picture. Only in a page nobody sees. */
  | { kind: 'sheet'; id: number; parts: FilmParts; frames: number[]; width: number; columns: number; numbers: boolean }
export type FromPage =
  | { kind: 'ready' }
  /** Answers `show` and `sheet`: exactly this is painted now, with its fonts and pictures. */
  | { kind: 'drawn'; id: number; revision: string; frames: number[]; width: number; height: number }
  | { kind: 'failed'; id: number; problem: FilmProblem }
  /** The film broke while it played. */
  | { kind: 'problem'; revision: string; problem: FilmProblem }
  /** Scenes and sounds that played so far. */
  | { kind: 'seen'; revision: string; scenes: FilmScene[]; sounds: FilmSound[] }

// ---- Main ⇄ worker ---------------------------------------------------------------------------------------------

export type ToWorker =
  /** `folder`: the project, by its real path. `cache`: where built parts go. Both are main's. */
  | { kind: 'open'; folder: string; cache: string }
  | { kind: 'choose'; composition: string }
  | { kind: 'reload' }
  | { kind: 'close' }

/** What one build made. Names of files in the cache folder, each named by the hash of what is in it. */
export interface FilmBuilt {
  revision: string
  composition: FilmComposition
  film: string
  vendor: string
  css: string | null
  /** All parts needed for playback, including shared modules. Older versions lack this list. */
  parts?: string[]
  /** Project-relative registration file for the export CLI. */
  entry?: string
  /** The project's folder for `staticFile`, from the project's folder. */
  assets: string
  /** The project's own files that went in, from its folder, with the hash of each. */
  inputs: { path: string; hash: string }[]
  /** A hash of the files it uses from outside its folder. Nobody can put those back, so such a version only plays. */
  outside?: string
  /** Those files, absolute or from its folder. Only to notice a change: never write to them. */
  outsideFiles?: { path: string; hash: string }[]
  scenes: FilmScene[] | null
  sounds: FilmSound[] | null
}
export type FromWorker =
  | { kind: 'none'; why: 'missing'; needs: string[] }
  | { kind: 'none'; why: 'no-film' }
  | { kind: 'none'; why: 'unsupported'; text: string }
  | { kind: 'compositions'; list: FilmComposition[] }
  /** `selection`: the composition it builds. `edit`: a file changed, so every open composition is out of date. */
  | { kind: 'building'; selection?: string; edit?: boolean }
  | { kind: 'built'; built: FilmBuilt }
  | { kind: 'problem'; problem: FilmProblem }

// ---- Checks ----------------------------------------------------------------------------------------------------

export const MOST_FRAMES = 1_000_000
export const MOST_ITEMS = 5_000
const MOST_INPUTS = 20_000

type Rec = Record<string, unknown>
const rec = (value: unknown): value is Rec => typeof value === 'object' && value !== null && !Array.isArray(value)
const exact = (value: Rec, ...names: string[]) =>
  Reflect.ownKeys(value).length === names.length && names.every((name) => Object.hasOwn(value, name))
const text = (value: unknown, most = 500): value is string => typeof value === 'string' && value.length <= most
const between = (value: unknown, low: number, high: number): value is number => typeof value === 'number' && value >= low && value <= high
const whole = (value: unknown, low: number, high: number): value is number => Number.isInteger(value) && between(value, low, high)
const part = (value: unknown) => between(value, 0, 1)
function list<T>(value: unknown, most: number, one: (item: unknown) => item is T): value is T[] {
  if (!Array.isArray(value) || value.length > most || Reflect.ownKeys(value).length !== value.length + 1) return false
  for (let i = 0; i < value.length; i++) {
    if (!Object.hasOwn(value, i) || !one(value[i])) return false
  }
  return true
}
const frame = (value: unknown): value is number => whole(value, 0, MOST_FRAMES)
const range = (value: Rec) => frame(value.from) && frame(value.to) && value.from < value.to

/** A path inside a folder, with `/`. Whoever opens it still looks at the real path. */
export const isWay = (value: unknown): value is string =>
  text(value, 1_000) && !/[\\\0:]/.test(value) && !value.startsWith('/') && value.split('/').every((name) => name !== '..' && name !== '.')
/** The name of a built part. */
export const isPart = (value: unknown): value is string => typeof value === 'string' && /^[a-f0-9]{16,64}\.(js|css)$/.test(value)
const isRevision = (value: unknown): value is string => typeof value === 'string' && /^[a-f0-9]{8,64}$/.test(value)

export const isComposition = (value: unknown): value is FilmComposition =>
  rec(value) && exact(value, 'id', 'width', 'height', 'fps', 'duration') && text(value.id, 200) && value.id !== '' &&
  whole(value.width, 1, 16_384) && whole(value.height, 1, 16_384) && between(value.fps, 1, 240) &&
  whole(value.duration, 1, MOST_FRAMES)
const isSource = (value: unknown): value is FilmSource =>
  rec(value) && exact(value, 'file', 'line', 'column', 'component') && isWay(value.file) &&
  whole(value.line, 0, 10_000_000) && whole(value.column, 0, 10_000_000) && (value.component === null || text(value.component, 200))
const isProblem = (value: unknown): value is FilmProblem =>
  rec(value) && exact(value, 'kind', 'text', 'at') && (value.kind === 'build' || value.kind === 'run') &&
  text(value.text, 8_000) && (value.at === null || isSource(value.at))
export const isScene = (value: unknown): value is FilmScene =>
  rec(value) && exact(value, 'id', 'name', 'from', 'to', ...(Object.hasOwn(value, 'layer') ? ['layer'] : [])) && text(value.id, 200) && text(value.name, 200) && range(value) &&
  (!Object.hasOwn(value, 'layer') || whole(value.layer, 0, 999))
export const isSound = (value: unknown): value is FilmSound =>
  rec(value) && exact(value, 'id', 'name', 'track', 'from', 'to', 'volume') && text(value.id, 200) && text(value.name, 200) &&
  ['music', 'effects', 'voice'].includes(value.track as string) && range(value) && (value.volume === null || between(value.volume, 0, 10))
const isScenes = (value: unknown): value is FilmScene[] => list(value, MOST_ITEMS, isScene)
const isSounds = (value: unknown): value is FilmSound[] => list(value, MOST_ITEMS, isSound)
const isArea = (value: unknown) => rec(value) && exact(value, 'x', 'y', 'width', 'height') &&
  part(value.x) && part(value.y) && part(value.width) && part(value.height)
const isInput = (value: unknown): value is { path: string; hash: string } =>
  rec(value) && exact(value, 'path', 'hash') && isWay(value.path) && isRevision(value.hash)

const isOutside = (value: unknown): value is { path: string; hash: string } =>
  rec(value) && exact(value, 'path', 'hash') && text(value.path, 4_000) && !value.path.includes('\0') && !isWay(value.path) && isRevision(value.hash)

export function isFromFilm(value: unknown): value is FromFilm {
  if (!rec(value)) return false
  switch (value.kind) {
    case 'clock':
      return exact(value, 'kind', 'revision', 'frame', 'sent', 'rate', 'playing', 'waiting', 'seq') &&
        isRevision(value.revision) && frame(value.frame) && between(value.sent, 0, Number.MAX_SAFE_INTEGER) && between(value.rate, 0.1, 16) &&
        typeof value.playing === 'boolean' && typeof value.waiting === 'boolean' && whole(value.seq, 0, Number.MAX_SAFE_INTEGER)
    case 'picked':
      return exact(value, 'kind', 'revision', 'frame', 'area', 'element') &&
        isRevision(value.revision) && frame(value.frame) && isArea(value.area) &&
        (value.element === null || (rec(value.element) && exact(value.element, 'text', 'selector', 'source') &&
          text(value.element.text, 500) && text(value.element.selector, 1_000) &&
          (value.element.source === null || isSource(value.element.source))))
    case 'left':
      return exact(value, 'kind')
    case 'key':
      return exact(value, 'kind', 'key') && text(value.key, 40)
    default:
      return false
  }
}

export function isFromPage(value: unknown): value is FromPage {
  if (!rec(value)) return false
  switch (value.kind) {
    case 'ready':
      return exact(value, 'kind')
    case 'drawn':
      return exact(value, 'kind', 'id', 'revision', 'frames', 'width', 'height') &&
        whole(value.id, 0, Number.MAX_SAFE_INTEGER) && isRevision(value.revision) && list(value.frames, 100, frame) &&
        whole(value.width, 1, 16_384) && whole(value.height, 1, 16_384)
    case 'failed':
      return exact(value, 'kind', 'id', 'problem') && whole(value.id, 0, Number.MAX_SAFE_INTEGER) && isProblem(value.problem)
    case 'problem':
      return exact(value, 'kind', 'revision', 'problem') && isRevision(value.revision) && isProblem(value.problem)
    case 'seen':
      return exact(value, 'kind', 'revision', 'scenes', 'sounds') && isRevision(value.revision) && isScenes(value.scenes) && isSounds(value.sounds)
    default:
      return false
  }
}

function isBuilt(value: unknown): value is FilmBuilt {
  if (!rec(value)) return false
  const { entry, parts, film, vendor, css, inputs, outsideFiles = [] } = value
  const keys = ['revision', 'composition', 'film', 'vendor', 'css', 'assets', 'inputs', 'scenes', 'sounds']
  if (Object.hasOwn(value, 'entry')) {
    if (!isWay(entry) || entry.split('/').includes('')) return false
    keys.push('entry')
  }
  if (Object.hasOwn(value, 'outside')) {
    if (!isRevision(value.outside)) return false
    keys.push('outside')
  }
  if (Object.hasOwn(value, 'outsideFiles')) keys.push('outsideFiles')
  if (Object.hasOwn(value, 'parts')) {
    if (!list(parts, 64, isPart) || new Set(parts).size !== parts.length) return false
    if (![film, vendor, css].every((name) => name === null || (isPart(name) && parts.includes(name)))) return false
    keys.push('parts')
  }
  if (!exact(value, ...keys) || !isRevision(value.revision) || !isComposition(value.composition) ||
    !isPart(film) || !isPart(vendor) || (css !== null && !isPart(css)) || !isWay(value.assets) ||
    !list(inputs, MOST_INPUTS, isInput) || !list(outsideFiles, MOST_INPUTS, isOutside)) return false
  // Bound the largest variable payload even when each individual path is valid.
  let remaining = 4 * 1024 * 1024
  for (const input of [...inputs, ...outsideFiles]) {
    remaining -= input.path.length + input.hash.length
    if (remaining < 0) return false
  }
  return (value.scenes === null || isScenes(value.scenes)) && (value.sounds === null || isSounds(value.sounds))
}

export function isFromWorker(value: unknown): value is FromWorker {
  if (!rec(value)) return false
  switch (value.kind) {
    case 'none':
      if (value.why === 'no-film') return exact(value, 'kind', 'why')
      if (value.why === 'missing') return exact(value, 'kind', 'why', 'needs') && list(value.needs, 50, (item): item is string => text(item, 200))
      return value.why === 'unsupported' && exact(value, 'kind', 'why', 'text') && text(value.text, 2_000)
    case 'compositions':
      return exact(value, 'kind', 'list') && list(value.list, 2_000, isComposition)
    case 'building': {
      const keys = ['kind', 'selection', 'edit'].filter((name) => Object.hasOwn(value, name))
      return exact(value, ...keys) && (!('selection' in value) || text(value.selection, 200)) && (!('edit' in value) || typeof value.edit === 'boolean')
    }
    case 'built':
      return exact(value, 'kind', 'built') && isBuilt(value.built)
    case 'problem':
      return exact(value, 'kind', 'problem') && isProblem(value.problem)
    default:
      return false
  }
}
