// Reads an HTML film's size, clips and sounds from its text. Nothing in the file runs.
// The numbers are read as `@hyperframes/core` 0.10.66 reads them, which plays the film.
import { Parser, defaultTreeAdapter, type DefaultTreeAdapterMap } from 'parse5'
import { MOST_FRAMES, MOST_ITEMS } from '../../shared/film/messages'
import type { FilmComposition, FilmScene, FilmSound } from '../../shared/contract/film'

export type Untimed = { id: string; why: 'depends' | 'no-length' }
export type HtmlFilm =
  | { film: FilmComposition; clips: FilmScene[]; sounds: FilmSound[]; untimed: Untimed[] }
  | { problem: { text: string; line: number } }

// The file is the project's: every size has a limit. The parser's time grows with the square of depth and of attributes.
export const MOST_TEXT = 1_000_000
const MOST_DEPTH = 256
const MOST_ELEMENTS = 100_000
const MOST_ATTRIBUTES = 500
const MOST_LAYER = 999
const MOST_NAME = 200
/** The runtime's loudest level, +12 dB. */
const MOST_VOLUME = 10 ** (12 / 20)

type Element = DefaultTreeAdapterMap['element']
type Node = DefaultTreeAdapterMap['node']
type Attributes = Map<string, string>

class Problem extends Error {
  constructor(text: string, readonly line = 1) {
    super(text)
  }
}

function parse(source: string) {
  if (source.length > MOST_TEXT) throw new Problem('The film file is too large.')
  let elements = 0
  let cut = 0
  const parser = new Parser<DefaultTreeAdapterMap>({
    sourceCodeLocationInfo: true,
    onParseError: (error) => { if (error.code.startsWith('eof-in-')) cut = error.startLine },
    treeAdapter: {
      ...defaultTreeAdapter,
      // Every element, `<br>` too, which is never open.
      createElement: (...of) => {
        if (++elements > MOST_ELEMENTS) throw new Problem('The film file has too many elements.')
        return defaultTreeAdapter.createElement(...of)
      },
      onItemPush: () => {
        if (parser.openElements.stackTop >= MOST_DEPTH) throw new Problem('The film file has too many elements.')
      },
    },
  })
  // parse5 has no limit of its own here, and compares each new attribute with every one before it.
  const tokenizer = parser.tokenizer as unknown as { currentToken: { attrs: unknown[] }; _createAttr(first: string): void }
  const create = tokenizer._createAttr.bind(tokenizer)
  tokenizer._createAttr = (first) => {
    if (tokenizer.currentToken.attrs.length >= MOST_ATTRIBUTES) throw new Problem('A tag in the film file has too many attributes.')
    create(first)
  }
  parser.tokenizer.write(source, true)
  if (cut) throw new Problem('The film file ends in the middle of a tag.', cut)
  return parser.document
}

const children = (node: Node) => ('childNodes' in node ? node.childNodes.filter((child): child is Element => 'attrs' in child) : [])
const attributes = (element: Element): Attributes => new Map(element.attrs.map((one) => [one.name, one.value]))
const lineOf = (element: Element) => element.sourceCodeLocation?.startLine ?? 1

function number(value: string | undefined) {
  if (value === undefined || value.trim() === '') return null
  const found = Number(value)
  return Number.isFinite(found) ? found : null
}
/** A width or a height: the runtime takes the whole number at its start. */
function size(value: string | undefined) {
  const found = Number.parseInt(value ?? '', 10)
  return found > 0 && found <= 16_384 ? found : null
}
/** A whole number or a fraction from 1 to 240. Anything else, `29.97` too, plays at 30. */
function rate(value: string | undefined) {
  const found = /^\s*(\d{1,9})(?:\/(\d{1,9}))?\s*$/.exec(value ?? '')
  const fps = found ? Number(found[1]) / Number(found[2] ?? 1) : 30
  return fps >= 1 && fps <= 240 ? fps : 30
}
/** The id a start like `intro` or `intro + 2` waits for. */
function waitsFor(start: string) {
  if (number(start) !== null) return null
  const text = start.trim()
  if (/^[\w.:-]+$/.test(text)) return text
  // The text is cut first: a long run of spaces would make the pattern slow.
  return /^([\w.:-]+)\s*[+-]\s*(?:\d+(?:\.\d+)?|\.\d+)$/.exec(text.slice(0, MOST_NAME * 2))?.[1] ?? null
}

function describe(elements: Element[]) {
  const all = elements.map((element) => ({ element, at: attributes(element) }))
  const root = all.find(({ at }) => at.has('data-composition-id') && at.get('data-root') === 'true') ??
    all.find(({ at }) => at.has('data-composition-id'))
  if (!root) throw new Problem('There is no film in the file.')
  const sized = all.find(({ at }) => at.has('data-composition-id') && at.has('data-width') && at.has('data-height')) ??
    all.find(({ at }) => at.has('data-width') && at.has('data-height')) ?? root
  const line = lineOf(root.element)
  const id = root.at.get('data-composition-id')!
  if (!id || id.length > MOST_NAME) throw new Problem("The film's id is missing or too long.", line)
  const width = size(sized.at.get('data-width'))
  const height = size(sized.at.get('data-height'))
  if (!width || !height) throw new Problem("The film's width or height is missing or not a number.", line)
  const fps = rate(root.at.get('data-fps'))
  const seconds = number(root.at.get('data-duration'))
  const duration = seconds === null ? 0 : frameAt(seconds, fps)
  if (!(duration >= 1 && duration <= MOST_FRAMES)) throw new Problem("The film's length is missing or not a number.", line)
  const names = new Set(all.flatMap(({ at }) => [at.get('id'), at.get('data-composition-id')]))
  return { film: { id, width, height, fps, duration }, root: root.element, names }
}

/** The first frame at or after a time. */
const frameAt = (seconds: number, fps: number) => Math.ceil(seconds * fps - 1e-6) + 0

/**
 * `from`: where the composition around an element starts, `shown`: where the nearest timed element does. Null: unknown.
 * `nested`: a clip is around it, so it is no scene of its own.
 */
type Around = { from: number | null; shown: number | null; end: number; nested: boolean }

export function readHtmlFilm(source: string): HtmlFilm {
  try {
    const document = parse(source)
    const elements: Element[] = []
    const collect = (node: Node) => children(node).forEach((child) => { elements.push(child); collect(child) })
    collect(document)
    const { film, root, names } = describe(elements)
    const clips: FilmScene[] = []
    const sounds: FilmSound[] = []
    const untimed: Untimed[] = []
    const ids = new Set<string>()
    let count = 0

    // The window uses an id as a key. A second clip with the same id gets `#2`; the film itself still sees the first.
    // The number to try next for each id: counting from 2 each time is slow when every clip has one id.
    const tried = new Map<string, number>()
    const unique = (wanted: string) => {
      const short = wanted.slice(0, MOST_NAME - 8)
      let id = short
      let next = tried.get(short) ?? 2
      while (ids.has(id)) id = `${short}#${next++}`
      tried.set(short, next)
      ids.add(id)
      return id
    }

    function add(element: Element, at: Attributes, start: number | null, end: number | null, nested: boolean) {
      const sound = element.tagName === 'audio'
      const audible = sound || (element.tagName === 'video' && at.get('data-has-audio') === 'true' && !at.has('muted'))
      const scene = !sound && !nested
      if (!scene && !audible) return
      if (++count > MOST_ITEMS) throw new Problem('The film has too many clips.', lineOf(element))
      const id = unique(at.get('id') || at.get('data-composition-id') || `clip-${count}`)
      if (start === null) return void untimed.push({ id, why: 'depends' })
      if (end === null) return void untimed.push({ id, why: 'no-length' })
      const from = frameAt(start, film.fps)
      const to = Math.min(frameAt(end, film.fps), film.duration)
      if (!(from >= 0 && from < to)) return
      const name = (at.get('data-label')?.trim() || id).slice(0, MOST_NAME)
      const track = Number.parseInt(at.get('data-track-index') ?? at.get('data-track') ?? '', 10)
      const layer = track >= 0 && track <= MOST_LAYER ? { layer: track } : {}
      if (scene) clips.push({ id, name, from, to, ...layer })
      if (audible) {
        const role = at.get('data-timeline-role')
        const level = Number.parseFloat(at.get('data-volume') ?? '')
        sounds.push({
          id, name, from, to,
          track: role === 'music' || role === 'voice' ? role : 'effects',
          volume: at.has('data-automation') ? null : Number.isFinite(level) ? Math.min(Math.max(level, 0), MOST_VOLUME) : 1,
        })
      }
    }

    function walk(element: Element, around: Around) {
      const at = attributes(element)
      if (at.has('data-hidden') || ['script', 'style', 'template', 'noscript'].includes(element.tagName)) return
      let inside = around
      const written = at.get('data-start')
      if (written !== undefined && element !== root) {
        const waits = waitsFor(written)
        // A start that names nothing begins with the composition around it, as a start that is no number does.
        const start = around.from === null || (waits !== null && names.has(waits)) ? null : around.from + Math.max(0, number(written) ?? 0)
        const length = number(at.get('data-duration'))
        const until = number(at.get('data-end'))
        // `data-end` of a sound or a video counts from its composition's start, any other from the film's.
        const base = element.tagName === 'audio' || element.tagName === 'video' ? around.from ?? 0 : 0
        const end = start === null ? null : length !== null && length > 0 ? start + length
          : until !== null && base + until > start ? base + until : null
        add(element, at, start, end === null ? null : Math.min(end, around.end), around.nested)
        inside = { ...around, shown: start, end: Math.min(end ?? around.end, around.end), nested: true }
      }
      if (at.has('data-composition-id') && element !== root) {
        inside = { ...inside, from: written === undefined ? inside.shown : inside.shown ?? null }
      }
      children(element).forEach((child) => walk(child, inside))
    }
    children(document).forEach((child) => walk(child, { from: 0, shown: 0, end: Infinity, nested: false }))
    return { film, clips, sounds, untimed }
  } catch (error) {
    if (!(error instanceof Problem)) throw error
    return { problem: { text: error.message, line: error.line } }
  }
}
