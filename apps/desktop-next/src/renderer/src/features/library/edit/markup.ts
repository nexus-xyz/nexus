// The parts of a design's or a deck's source that a person can change on the page itself. The pages host marks every
// start tag with its place in the source (`data-nx-at`), and the canvas names its parts by those places. The editor on
// the website reads a source in the same way, also the names of the parts in a shared draft (`keyOf`): a contract.
//
// - A part's text, when it holds nothing but text, and its `translate`, `width` and `height`.
// - A tweak: a CSS variable with a `@tweak` comment after it (`--gap: 24px; /* @tweak range 8 64 4 "Gap" */`).
// - The skeleton is the source without all of those. Two sources with one skeleton have the same parts in the same
//   order, so a canvas made from one can show the other. Everything else is a change of the skeleton.
//
// The page is not trusted. What a canvas says is checked against the source, and refused when it does not fit.

export interface Tag {
  /** Where its `<` is. */
  at: number
  /** In lower case. */
  name: string
  /** Just past its `>`. */
  end: number
}
interface Range {
  from: number
  to: number
}
export type Shape = Record<'translate' | 'width' | 'height', string>
export interface Part {
  at: number
  tag: string
  /** A board or a slide: its parts move, and it does not. */
  frame: boolean
  /** Its `style` with the space before it, or the empty place for one. None: it is written in a way we leave alone. */
  style?: Range
  shape: Shape
  /** What is in it, when that is only text. */
  text?: Range
}
export interface Markup {
  source: string
  skeleton: string
  /** A short name of the skeleton. */
  key: string
  parts: readonly Part[]
  /** The value of each tweak, by variable. */
  tweaks: ReadonlyMap<string, Range>
}

/** What is in these is text, whatever it looks like. */
const RAW = new Set(['script', 'style', 'textarea', 'title', 'xmp', 'iframe', 'noembed', 'noframes', 'plaintext'])
/** The pages host marks none of these. */
const UNMARKED = new Set(['html', 'head', 'body', 'meta', 'link', 'script', 'style', 'title', 'base', 'template'])
const SHAPE = ['translate', 'width', 'height'] as const
const PX = String.raw`-?\d{1,5}(?:\.\d{1,2})?px`
const SHAPES: Record<keyof Shape, RegExp> = { translate: new RegExp(`^(?:|none|${PX}(?: ${PX})?)$`), width: new RegExp(`^(?:|${PX})$`), height: new RegExp(`^(?:|${PX})$`) }
const STYLE = /\sstyle\s*=\s*("([^"]*)"|'([^']*)')/i
const TWEAK = /(--[A-Za-z0-9_-]{1,64})(\s*:\s*)([^;{}]{1,200}?)(\s*;\s*\/\*\s*@tweak\b)/g

/** Pixels, or nothing to take it away. */
export const isShape = (property: string, value: string) => (SHAPE as readonly string[]).includes(property) && SHAPES[property as keyof Shape].test(value)

/** Just past the `>` of a start tag. A `>` in a quoted value is no end. */
function endOfTag(html: string, from: number): number {
  for (let at = from; at < html.length; at++) {
    const char = html[at]!
    if (char === '>') return at + 1
    if (char !== '"' && char !== "'") continue
    at = html.indexOf(char, at + 1)
    if (at < 0) return -1
  }
  return -1
}

/** The start and the end tags, in order. */
function tagsOf(html: string): { starts: Tag[]; ends: { at: number; name: string }[] } {
  const starts: Tag[] = []
  const ends: { at: number; name: string }[] = []
  const lower = html.toLowerCase()
  const next = (from: number) => (from <= 0 ? -1 : html.indexOf('<', from))
  for (let at = html.indexOf('<'); at >= 0; ) {
    if (html.startsWith('<!--', at)) {
      const close = html.indexOf('-->', at + 4)
      at = close < 0 ? -1 : next(close + 3)
      continue
    }
    const after = html[at + 1] ?? ''
    if (!/[A-Za-z]/.test(after)) {
      // An end tag, a doctype, or a `<` in text.
      const close = '/!?'.includes(after) && after ? html.indexOf('>', at) : at
      const end = after === '/' ? /^[A-Za-z][A-Za-z0-9:-]*/.exec(html.slice(at + 2, at + 82)) : null
      if (end && close > 0) ends.push({ at, name: end[0].toLowerCase() })
      at = close < 0 ? -1 : next(close + 1)
      continue
    }
    const name = /^[A-Za-z][A-Za-z0-9:-]*/.exec(html.slice(at + 1, at + 80))![0].toLowerCase()
    const end = endOfTag(html, at + 1 + name.length)
    if (end < 0) break
    starts.push({ at, name, end })
    if (!RAW.has(name)) at = next(end)
    else {
      const close = lower.indexOf(`</${name}`, end)
      at = close < 0 ? -1 : next(close + 2)
    }
  }
  return { starts, ends }
}
export const startTags = (html: string) => tagsOf(html).starts
export const isMarked = ({ name }: Tag) => !UNMARKED.has(name)

/** A design has boards, and a deck slides. Undefined: it is a page like any other. */
export function canvasIn(source: string): 'design' | 'slides' | undefined {
  const heads = startTags(source).map(({ at, end }) => source.slice(at, end))
  if (heads.some((head) => /\sdata-artboard(?=[\s=/>])/i.test(head))) return 'design'
  return heads.some((head) => /^<section\s/i.test(head) && /\sdata-slide(?=[\s=/>])/i.test(head)) ? 'slides' : undefined
}

const declarations = (style: string) =>
  style
    .split(';')
    .map((one) => one.trim())
    .filter(Boolean)
const propertyOf = (declaration: string) => declaration.slice(0, declaration.indexOf(':')).trim().toLowerCase()
function shapeOf(style: string): Shape {
  const shape: Shape = { translate: '', width: '', height: '' }
  for (const one of declarations(style)) if (one.includes(':') && propertyOf(one) in shape) shape[propertyOf(one) as keyof Shape] = one.slice(one.indexOf(':') + 1).trim()
  return shape
}
/** An empty value takes the property away. The rest stays as it is written. */
function withShape(style: string, shape: Partial<Shape>): string {
  const all = declarations(style)
  for (const [property, value] of Object.entries(shape)) {
    const at = all.findIndex((one) => propertyOf(one) === property)
    if (value) all.splice(at < 0 ? all.length : at, at < 0 ? 0 : 1, `${property}: ${value}`)
    else if (at >= 0) all.splice(at, 1)
  }
  return all.join('; ')
}
/** Where the style of a start tag is. Two of them, or one without quotes, are left alone. */
function styleOf(source: string, { at, name, end }: Tag): { range?: Range; value: string; written: boolean } {
  const head = source.slice(at, end)
  const found = STYLE.exec(head)
  const count = head.match(/\sstyle(?=[\s=/>])/gi)?.length ?? 0
  const value = found ? (found[2] ?? found[3] ?? '') : ''
  const written = !!found
  if (count > 1 || (count === 1 && !found)) return { value, written }
  const from = found ? at + found.index : at + 1 + name.length
  return { range: { from, to: found ? from + found[0].length : from }, value, written }
}
/** What is between the tags, when that is only text. */
function textIn(source: string, { name, end }: Tag): Range | undefined {
  if (RAW.has(name)) return undefined
  const close = source.indexOf('<', end)
  return close >= 0 && source.slice(close, close + 2 + name.length).toLowerCase() === `</${name}` ? { from: end, to: close } : undefined
}

/** FNV-1a: a name for the skeleton, never a proof that two are the same. */
function nameOf(text: string): string {
  let value = 0x811c9dc5
  for (let at = 0; at < text.length; at++) value = Math.imul(value ^ text.charCodeAt(at), 0x01000193)
  return (value >>> 0).toString(16).padStart(8, '0')
}

export function markupOf(source: string): Markup {
  const tags = startTags(source)
  const parts: Part[] = []
  const holes: (Range & { text: string })[] = []
  for (const tag of tags.filter(isMarked)) {
    const { range, value, written } = styleOf(source, tag)
    const text = textIn(source, tag)
    parts.push({ at: tag.at, tag: tag.name, frame: /\sdata-(?:artboard|slide)(?=[\s=/>])/i.test(source.slice(tag.at, tag.end)), style: range, shape: shapeOf(value), text })
    if (written) {
      const found = STYLE.exec(source.slice(tag.at, tag.end))!
      const rest = withShape(value, { translate: '', width: '', height: '' })
      holes.push({ from: tag.at + found.index, to: tag.at + found.index + found[0].length, text: rest && ` style="${rest}"` })
    }
    if (text) holes.push({ ...text, text: '\0' })
  }
  const tweaks = new Map<string, Range>()
  const known = new Set(tweaksIn(stylesOf(source, tags)).map(({ name }) => name))
  for (const { from, to } of styleRanges(source, tags)) {
    for (const match of source.slice(from, to).matchAll(TWEAK)) {
      const [, name, colon, value] = match as unknown as [string, string, string, string]
      if (!known.has(name) || tweaks.has(name)) continue
      const at = from + match.index + name.length + colon.length
      tweaks.set(name, { from: at, to: at + value.length })
      holes.push({ from: at, to: at + value.length, text: '\0' })
    }
  }
  let skeleton = ''
  let last = 0
  for (const { from, to, text } of holes.sort((a, b) => a.from - b.from)) {
    skeleton += source.slice(last, from) + text
    last = to
  }
  skeleton += source.slice(last)
  return { source, skeleton, key: nameOf(skeleton), parts, tweaks }
}

function styleRanges(source: string, tags: readonly Tag[]): Range[] {
  const lower = source.toLowerCase()
  return tags.flatMap(({ name, end }) => {
    if (name !== 'style') return []
    const close = lower.indexOf('</style', end)
    return [{ from: end, to: close < 0 ? source.length : close }]
  })
}
const stylesOf = (source: string, tags: readonly Tag[]) => styleRanges(source, tags).map(({ from, to }) => source.slice(from, to)).join('\n')

// ---- Tweaks ----------------------------------------------------------------------------------------------------

export interface Tweak {
  name: string
  value: string
  allows(value: string): boolean
}
const MOST_TWEAKS = 40

/** The tweaks that a page's CSS names, the first of each name. One that is written wrong is none. */
export function tweaksIn(css: string): Tweak[] {
  const found = new Map<string, Tweak>()
  for (const [, name, written, rest] of css.matchAll(/(--[A-Za-z0-9_-]{1,64})\s*:\s*([^;{}]{1,200}?)\s*;\s*\/\*\s*@tweak\b([^*]{0,400})\*\//g) as IterableIterator<[string, string, string, string]>) {
    if (found.size >= MOST_TWEAKS) break
    if (found.has(name)) continue
    const value = written.trim()
    // The words at the end, in quotes, are its name on the canvas.
    const spec = rest.trim().replace(/\s*(["'])[^"']{1,60}\1\s*$/, '').trim()
    const kind = /^\S*/.exec(spec)![0]
    const allows = allowed(kind.toLowerCase(), value, spec.slice(kind.length).trim())
    if (allows) found.set(name, { name, value, allows: (next) => next === value || allows(next) })
  }
  return [...found.values()]
}
const amountOf = (value: string) => {
  const found = /^(-?\d*\.?\d+)([a-z%]*)$/i.exec(value)
  return found && { amount: Number(found[1]), unit: found[2]!.toLowerCase() }
}
function allowed(kind: string, value: string, rest: string): ((next: string) => boolean) | undefined {
  if (kind === 'color') return (next) => /^#[0-9a-f]{6}$/i.test(next)
  if (kind === 'choice' || kind === 'toggle') {
    const options = rest
      .split('|')
      .map((one) => one.trim())
      .filter(Boolean)
      .slice(0, 12)
    return (kind === 'toggle' ? options.length === 2 : options.length >= 2) ? (next) => options.includes(next) : undefined
  }
  const [now, bounds] = [amountOf(value), rest.split(/\s+/).map(Number)]
  const [least = NaN, most = NaN] = bounds
  if (kind !== 'range' || !now || !bounds.every(Number.isFinite) || !(most > least)) return undefined
  return (next) => {
    const wanted = amountOf(next)
    return !!wanted && wanted.unit === now.unit && wanted.amount >= least && wanted.amount <= most
  }
}

// ---- Text ------------------------------------------------------------------------------------------------------

const NAMED: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ' }
/** Text as it is read. */
export const readText = (source: string) =>
  source.replace(/&(#x[0-9a-f]{1,6}|#\d{1,7}|[a-z]{2,8});/gi, (whole, code: string) => {
    if (code[0] !== '#') return NAMED[code.toLowerCase()] ?? whole
    const point = /^#x/i.test(code) ? parseInt(code.slice(2), 16) : parseInt(code.slice(1), 10)
    return point > 0 && point <= 0x10ffff ? String.fromCodePoint(point) : whole
  })
export const plainText = (source: string) => readText(source).replace(/\s+/g, ' ').trim()
const writeText = (text: string) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
/** The new text, with the space around the old one. */
const around = (old: string, text: string) => /^\s*/.exec(old)![0] + writeText(text.trim()) + (old.trim() ? /\s*$/.exec(old)![0] : '')

// ---- Changes on a canvas that is one with the draft ------------------------------------------------------------

/** A part by its number in `parts`, or a tweak by its name. */
export type Change = { part: number; tag: string; text?: string; shape?: Partial<Shape> } | { tweak: string; value: string }
export interface Write extends Range {
  text: string
  /** What it changes, for everybody in the draft, and all of its text after. */
  key: string
  value: string
}
export type Refused = { refused: string }

const keyOf = ({ key }: Markup, part: number, field: 'text' | 'style') => `${key}:${part}.${field}`
const tweakKey = (name: string) => `t:${name}`
function rangeOf(markup: Markup, key: string): Range | undefined {
  if (key.startsWith('t:')) return markup.tweaks.get(key.slice(2))
  const found = /^([0-9a-f]{8}):(\d+)\.(text|style)$/.exec(key)
  return found?.[1] === markup.key ? markup.parts[Number(found[2])]?.[found[3] as 'text' | 'style'] : undefined
}
/** What stands there now. */
export function valueAt(markup: Markup, key: string): string | undefined {
  const range = rangeOf(markup, key)
  return range && markup.source.slice(range.from, range.to)
}
/** The least change that puts `value` there. */
export function put(markup: Markup, key: string, value: string): Write[] {
  const range = rangeOf(markup, key)
  const old = valueAt(markup, key)
  if (!range || old === undefined || old === value) return []
  const least = Math.min(old.length, value.length)
  let head = 0
  while (head < least && old[head] === value[head]) head++
  let tail = 0
  while (tail < least - head && old[old.length - 1 - tail] === value[value.length - 1 - tail]) tail++
  return [{ from: range.from + head, to: range.to - tail, text: value.slice(head, value.length - tail), key, value }]
}

export function writesOf(markup: Markup, change: Change): { writes: Write[] } | Refused {
  const { source } = markup
  if ('tweak' in change) {
    const tweak = tweaksIn(stylesOf(source, startTags(source))).find(({ name }) => name === change.tweak)
    if (!tweak || !markup.tweaks.has(change.tweak)) return { refused: "This setting isn't in the page any more." }
    return tweak.allows(change.value) ? { writes: put(markup, tweakKey(change.tweak), change.value) } : { refused: "This setting can't have that value." }
  }
  const part = markup.parts[change.part]
  if (part?.tag !== change.tag) return { refused: "This part isn't in the page any more." }
  const writes: Write[] = []
  if (change.text !== undefined) {
    if (!part.text) return { refused: "This text has other parts in it, so it can't change here." }
    writes.push(...put(markup, keyOf(markup, change.part, 'text'), around(source.slice(part.text.from, part.text.to), change.text)))
  }
  if (change.shape && Object.keys(change.shape).length) {
    if (part.frame) return { refused: "A board's own size can't change here." }
    if (!part.style || !Object.entries(change.shape).every(([property, value]) => isShape(property, value))) return { refused: "This part can't move here." }
    writes.push(...put(markup, keyOf(markup, change.part, 'style'), styleWith(source.slice(part.style.from, part.style.to), change.shape)))
  }
  return { writes }
}
/** `written`: a style with its name and quotes, or nothing. */
function styleWith(written: string, shape: Partial<Shape>): string {
  const found = STYLE.exec(written)
  const quote = found?.[1]?.[0] ?? '"'
  const next = withShape(found ? (found[2] ?? found[3] ?? '') : '', shape)
  return next && ` style=${quote}${next}${quote}`
}

export interface Shown {
  /** By number in `parts`: its text as it is read, and its shape. */
  parts: { part: number; text?: string; shape?: Shape }[]
  tweaks: Record<string, string>
}
/** What a canvas that shows `before` changes to show `after`. Undefined: it has to load again. */
export function between(before: Markup, after: Markup): Shown | undefined {
  if (before.skeleton !== after.skeleton) return undefined
  const parts = after.parts.flatMap((now, part) => {
    const was = before.parts[part]!
    const { text, shape } = shownAt(after, part)!
    const other = {
      ...(now.text && was.text && after.source.slice(now.text.from, now.text.to) !== before.source.slice(was.text.from, was.text.to) && { text }),
      ...(shape && SHAPE.some((property) => now.shape[property] !== was.shape[property]) && { shape }),
    }
    return Object.keys(other).length ? [{ part, ...other }] : []
  })
  const tweaks = [...after.tweaks.keys()].map((name) => [name, valueAt(after, tweakKey(name))!] as const).filter(([name, value]) => valueAt(before, tweakKey(name)) !== value)
  return { parts, tweaks: Object.fromEntries(tweaks) }
}
/** All that a canvas shows of a part, to put a refused change back. */
export function shownAt({ source, parts }: Markup, part: number): Shown['parts'][number] | undefined {
  const now = parts[part]
  return now && { part, ...(now.text && { text: readText(source.slice(now.text.from, now.text.to)) }), ...(!now.frame && { shape: { ...now.shape } }) }
}
export const tweakAt = (markup: Markup, name: string) => valueAt(markup, tweakKey(name)) ?? ''

// ---- All changes since a canvas loaded -------------------------------------------------------------------------

/** A part, by its place in the source the canvas was made from. */
export interface PartEdit {
  at: number
  tag: string
  text?: { from: string; to: string }
  shape?: Partial<Shape>
}
/** A slide that goes before another one, or to the end. */
export interface Move {
  slide: number
  before: number | null
}
export interface Edits {
  parts: readonly PartEdit[]
  moves: readonly Move[]
  tweaks: Readonly<Record<string, string>>
}

/** `source` with the edits that fit it, and why the first other one did not. */
export function withEdits(source: string, { parts, moves, tweaks }: Edits): { source: string; refused?: string } {
  const tags = new Map(startTags(source).map((tag) => [tag.at, tag]))
  const changes: (Range & { text: string })[] = []
  let refused: string | undefined
  const refuse = (why: string) => void (refused ??= why)
  for (const { at, tag: name, text, shape } of new Map(parts.map((one) => [one.at, one])).values()) {
    const tag = tags.get(at)
    if (!tag || tag.name !== name || !isMarked(tag)) {
      refuse("This part isn't in the page any more.")
      continue
    }
    const range = text && textIn(source, tag)
    const old = range && source.slice(range.from, range.to)
    if (text && (old === undefined || plainText(old) !== plainText(writeText(text.from)))) {
      refuse(old === undefined ? "This text has other parts in it, so it can't change here." : 'This text changed since you opened the page.')
      continue
    }
    const style = shape && Object.keys(shape).length ? styleOf(source, tag).range : undefined
    if (shape && Object.keys(shape).length && (!style || !Object.entries(shape).every(([property, value]) => isShape(property, value)))) {
      refuse("This part can't move here.")
      continue
    }
    if (style) changes.push({ ...style, text: styleWith(source.slice(style.from, style.to), shape!) })
    if (range) changes.push({ ...range, text: around(old!, text!.to) })
  }
  const markup = Object.keys(tweaks).length ? markupOf(source) : undefined
  for (const [tweak, value] of Object.entries(tweaks)) {
    const said = writesOf(markup!, { tweak, value })
    if ('refused' in said) refuse(said.refused)
    else changes.push(...said.writes)
  }
  changes.sort((a, b) => a.from - b.from)
  const order = moves.length ? inOrder(source, moves, refuse) : [{ from: 0, to: source.length }]
  // No change goes over the edge of a slide: a style is in a start tag, and a text between two tags.
  const next = order.map(({ from, to }) => {
    let [text, at] = ['', from]
    for (const change of changes) {
      if (change.from < from || change.to > to) continue
      text += source.slice(at, change.from) + change.text
      at = change.to
    }
    return text + source.slice(at, to)
  })
  return { source: next.join(''), refused }
}

/** The slides from their start to their end, without those inside another one. */
function slidesIn(source: string): Range[] {
  const { starts, ends } = tagsOf(source)
  const open: Tag[] = []
  const found: Range[] = []
  const all = [...starts, ...ends.map((end) => ({ ...end, end: undefined }))].filter(({ name }) => name === 'section').sort((a, b) => a.at - b.at)
  for (const tag of all) {
    if (tag.end !== undefined) {
      open.push(tag as Tag)
      continue
    }
    const start = open.pop()
    const close = source.indexOf('>', tag.at)
    if (start && close > 0 && /\sdata-slide(?=[\s=>/])/i.test(source.slice(start.at, start.end))) found.push({ from: start.at, to: close + 1 })
  }
  return found.filter((one) => !found.some((other) => other.from < one.from && one.to <= other.to)).sort((a, b) => a.from - b.from)
}

/** It has comments in it at most, and no tag. */
function onlyWords(text: string): boolean {
  for (let at = text.indexOf('<'); at >= 0; at = text.indexOf('<', at)) {
    const end = text.startsWith('<!--', at) ? text.indexOf('-->', at + 4) : -1
    if (end < 0) return false
    at = end + 3
  }
  return true
}
/** The source in pieces, with its slides in their new order. Only slides that stand side by side change places. */
function inOrder(source: string, moves: readonly Move[], refuse: (why: string) => void): Range[] {
  const slides = slidesIn(source)
  if (!slides.length) return (refuse("This slide isn't in the page any more."), [{ from: 0, to: source.length }])
  let row = 0
  const rows = new Map(
    slides.map(({ from }, n) => {
      const last = slides[n - 1]
      if (last && !onlyWords(source.slice(last.to, from))) row++
      return [from, row]
    }),
  )
  const order = slides.map(({ from }) => from)
  for (const { slide, before } of moves) {
    if (!rows.has(slide) || slide === before || (before !== null && rows.get(before) !== rows.get(slide))) {
      refuse("This slide can't move there.")
      continue
    }
    const was = order.indexOf(slide)
    order.splice(was, 1)
    const last = order.findLastIndex((one) => rows.get(one) === rows.get(slide))
    order.splice(before !== null ? order.indexOf(before) : last < 0 ? was : last + 1, 0, slide)
  }
  const by = new Map(slides.map((one) => [one.from, one]))
  // What stands between two places stays between them.
  return [{ from: 0, to: slides[0]!.from }, ...slides.flatMap(({ to }, n) => [by.get(order[n]!)!, { from: to, to: slides[n + 1]?.from ?? source.length }])]
}
