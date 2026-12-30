import type { PdfQuote } from '@/models/pdf'
import type { PdfHead } from '@/models/workbench/files'
import type { Platform } from '@/services/platform'
import type { AppMethod } from '@shared/contract'
import { bounded, isNotesKey, MOST_NOTES, noteOf, type Note } from '@shared/pdfNotes'
import type { BookState } from '../book'
import type { OcrLine } from '@shared/pdfOcr'
import { validLines } from '@shared/pdfOcr'
import type { PageText } from '../read/glyphs'
import type { Trail } from '../read/history'
import type { Part } from '../notebook'
import type { Reading } from '../reading'
import { HELD_INPUTS } from './input'
import { webLink } from '../xfa/messages'

export interface Visit {
  reading: Reading
  width: number
  left: number
  top: number
  typed: string
  trail: Trail
  labels: BookState['labels']
  outline: BookState['outline']
  scans: [number, OcrLine[]][]
  texts: [number, PageText][]
  past: (readonly Note[])[]
  future: (readonly Note[])[]
  /** Where each marked passage is, so that it need not be looked for again. */
  places: [string, readonly Part[]][]
  tab?: 'contents' | 'notes'
}
export interface Look { theme: string; size: string; ground: string; reduce: boolean }
export interface Input {
  type: 'wheel' | 'keydown' | 'pointerdown' | 'pointerup' | 'pointermove' | 'pointercancel'
  clientX: number; clientY: number; button: number; buttons: number; pointerId: number
  deltaX: number; deltaY: number; deltaMode: number
  key: string; code: string; ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean
}
export interface Open {
  kind: 'open'
  source: Omit<PdfHead, 'block'>
  path: string
  forAgent: string
  ask: boolean
  outside: boolean
  os: Platform['os']
  look: Look
  visit?: Visit
  password?: string
  quote?: PdfQuote
}
export type ToReader = Open | { kind: 'theme'; look: Look } | { kind: 'quote'; quote: PdfQuote }
  | { kind: 'rest' | 'end' | 'ping' | 'confirm' | 'left' } | { kind: 'input'; events: Input[]; focus: boolean }
  | { kind: 'answer'; id: number; ok: boolean; value?: unknown }

type Method = Exclude<Extract<AppMethod, `app.pdf.${string}` | 'app.saveFile'>, 'app.pdf.picture'>
export type Request = { kind: 'call'; id: number; method: Method; params: Record<string, unknown> }
  | { kind: 'block'; id: number; offset: number }
export type ToPane = Request | { kind: 'drawn' | 'failed' | 'stumbled' | 'openOutside' | 'pong' }
  | { kind: 'link'; url: string } | { kind: 'ask'; words: string }
  | { kind: 'notice'; title: string; tone: 'neutral' | 'error' | 'success' }
  | { kind: 'key'; event: Input }
  | { kind: 'state'; idle: boolean; active: boolean }
  | { kind: 'picture'; visit: Visit; label: string; password?: string }

const text = (v: unknown): v is string => typeof v === 'string'
const bool = (v: unknown) => typeof v === 'boolean'
const positive = (v: unknown): v is number => Number.isSafeInteger(v) && Number(v) > 0
const object = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && Object.getPrototypeOf(v) === Object.prototype
const notes = (v: unknown) => Array.isArray(v) && v.every(n => noteOf(n))
const spot = (v: unknown) => object(v) && positive(v.page) && typeof v.down === 'number' && v.down >= 0 && v.down <= 1
const reading = (v: unknown) => object(v) && spot(v.spot) && object(v.contents) && bool(v.contents.open) && Number.isFinite(v.contents.width)
  && (v.zoom === 'fit_width' || v.zoom === 'fit_page' || (object(v.zoom) && Number.isFinite(v.zoom.scale)))
  && text(v.mode) && text(v.theme) && ['continuous', 'book', 'one_page'].includes(v.mode) && ['light', 'dark', 'sepia'].includes(v.theme)
const letters = (v: unknown): v is PageText => object(v) && Number.isFinite(v.width) && Number.isFinite(v.height)
  && Array.isArray(v.glyphs) && v.glyphs.every(glyph => object(glyph) && text(glyph.text) && Number.isFinite(glyph.em) && Array.isArray(glyph.box) && glyph.box.length === 4 && glyph.box.every(Number.isFinite))
  && Array.isArray(v.runs) && v.runs.every(run => object(run) && Number.isInteger(run.first) && Array.isArray(run.offsets) && run.offsets.every(Number.isFinite))
const pageText = (v: unknown) => letters(v) && (v.forFind === undefined ||
  (letters(v.forFind) && v.forFind.forFind === undefined && v.forFind.glyphs.length === v.glyphs.length))
const visit = (v: unknown) => object(v) && reading(v.reading) && positive(v.width) && Number.isFinite(v.left) && Number.isFinite(v.top) && text(v.typed)
  && (v.labels === undefined || (Array.isArray(v.labels) && v.labels.every(text)))
  && Array.isArray(v.outline) && v.outline.every(entry => object(entry) && text(entry.title) && bool(entry.open)
    && Number.isInteger(entry.depth) && Number.isInteger(entry.end) && (entry.to === undefined || spot(entry.to)))
  && Array.isArray(v.scans) && v.scans.every(pair => Array.isArray(pair) && positive(pair[0]) && validLines(pair[1]))
  && Array.isArray(v.texts) && v.texts.every(pair => Array.isArray(pair) && positive(pair[0]) && pageText(pair[1]))
  && Array.isArray(v.places) && v.places.every(pair => Array.isArray(pair) && text(pair[0]) && Array.isArray(pair[1]) && pair[1].every(part => object(part) && positive(part.page) && Number.isInteger(part.first) && Number.isInteger(part.last)))
  && object(v.trail) && [v.trail.back, v.trail.forward].every(a => Array.isArray(a) && a.every(spot))
  && [v.past, v.future].every(a => Array.isArray(a) && a.every(notes)) && (v.tab === undefined || v.tab === 'contents' || v.tab === 'notes')
const look = (v: unknown) => object(v) && text(v.theme) && text(v.size) && text(v.ground) && bool(v.reduce)
const quote = (v: unknown) => object(v) && positive(v.page) && text(v.words) && bool(v.sure)
const input = (v: unknown) => object(v) && text(v.type) && ['keydown', 'wheel', 'pointerdown', 'pointermove', 'pointerup', 'pointercancel'].includes(v.type)
  && [v.clientX, v.clientY, v.button, v.buttons, v.pointerId, v.deltaX, v.deltaY, v.deltaMode].every(Number.isFinite)
  && [v.ctrlKey, v.shiftKey, v.altKey, v.metaKey].every(bool) && text(v.key) && text(v.code)

export function accepts(method: unknown, p: Record<string, unknown>): method is Method {
  if ('file' in p || 'path' in p) return false
  const only = (...keys: string[]) => Object.keys(p).every(k => keys.includes(k))
  switch (method) {
    case 'app.pdf.reading': return only()
    case 'app.pdf.keepReading': return only('reading') && reading(p.reading)
    case 'app.pdf.notes':
    case 'app.pdf.keepNotes':
      return isNotesKey(p.key) && (p.id === undefined || text(p.id)) && (method === 'app.pdf.notes' ? only('key', 'id') : only('key', 'id', 'notes') && notes(p.notes))
    case 'app.pdf.imports': return only('key') && isNotesKey(p.key)
    case 'app.pdf.keepImports': return only('key', 'imported', 'notNow') && isNotesKey(p.key) && Array.isArray(p.imported) && p.imported.every(text) && bool(p.notNow)
    case 'app.pdf.cacheGet':
    case 'app.pdf.cachePut':
      return text(p.part) && /^(index|marks|words|alias|ocr-\d+|page-\d+-\d+(\.\d+)?-(light|dark|sepia))$/.test(p.part)
        && (p.part === 'alias' ? text(p.key) && p.key.startsWith('sha-') : isNotesKey(p.key)) && positive(p.version)
        && (method === 'app.pdf.cacheGet' ? only('key', 'part', 'version') : only('key', 'part', 'version', 'bytes') && p.bytes instanceof Uint8Array)
    case 'app.pdf.ocr': return only('key', 'page', 'width', 'height', 'png') && isNotesKey(p.key) && [p.page, p.width, p.height].every(positive) && p.png instanceof Uint8Array
    case 'app.saveFile': return only('name', 'data') && text(p.name) && !/[\\/\0]/.test(p.name) && /\.(pdf|md)$/i.test(p.name) && text(p.data) && /^[a-zA-Z0-9+/]*={0,2}$/.test(p.data)
    default: return false
  }
}

/** Only the closing port accepts these edits. The page supplies both the file and its identity. */
export interface Drafts { kind: 'drafts'; notes: readonly Note[] }
export function closingNotes(v: unknown): Drafts | undefined {
  if (!object(v) || v.kind !== 'drafts' || Object.keys(v).length !== 2 ||
    !Array.isArray(v.notes) || !v.notes.length || v.notes.length > MOST_NOTES) return
  const valid = bounded(v.notes.flatMap(note => noteOf(note) ?? []))
  if (valid.length === v.notes.length) return { kind: 'drafts', notes: valid }
}

export function fromReader(v: unknown, source: Pick<PdfHead, 'size' | 'width'>): v is ToPane {
  if (!object(v)) return false
  switch (v.kind) {
    case 'failed': case 'stumbled': case 'drawn': case 'pong': case 'openOutside': return Object.keys(v).length === 1
    case 'block': return Object.keys(v).length === 3 && positive(v.id) && positive(v.offset) && v.offset < source.size && v.offset % source.width === 0
    case 'call': return Object.keys(v).length === 4 && positive(v.id) && object(v.params) && accepts(v.method, v.params)
    case 'link': return webLink(v.url)
    case 'ask': return text(v.words)
    case 'key': return input(v.event) && object(v.event) && v.event.type === 'keydown'
    case 'notice': return text(v.title) && (v.tone === 'neutral' || v.tone === 'error' || v.tone === 'success')
    case 'state': return bool(v.idle) && bool(v.active)
    case 'picture': return visit(v.visit) && text(v.label) && (v.password === undefined || text(v.password))
    default: return false
  }
}

export function fromPane(v: unknown): v is ToReader {
  if (!object(v)) return false
  switch (v.kind) {
    case 'open': return object(v.source) && v.source.bytes instanceof Uint8Array && positive(v.source.width) && (v.source.size === 0 || positive(v.source.size))
      && v.source.bytes.length === Math.min(v.source.size, v.source.width) && (v.source.mediaType === undefined || text(v.source.mediaType))
      && text(v.source.sha256) && bool(v.source.cut) && text(v.path) && text(v.forAgent) && bool(v.ask) && bool(v.outside)
      && (v.os === 'mac' || v.os === 'linux' || v.os === 'windows') && look(v.look) && (v.visit === undefined || visit(v.visit))
      && (v.password === undefined || text(v.password)) && (v.quote === undefined || quote(v.quote))
    case 'theme': return look(v.look)
    case 'quote': return quote(v.quote)
    case 'end': case 'rest': case 'ping': case 'confirm': case 'left': return Object.keys(v).length === 1
    case 'input': return Array.isArray(v.events) && v.events.length <= HELD_INPUTS && v.events.every(input) && bool(v.focus)
    case 'answer': return positive(v.id) && bool(v.ok)
    default: return false
  }
}

export function validAnswer(method: string, value: unknown) {
  switch (method) {
    case 'block': return value instanceof Uint8Array
    case 'app.pdf.cacheGet': return value === null || value instanceof Uint8Array
    case 'app.pdf.reading': return value == null || object(value)
    case 'app.pdf.notes': return object(value) && notes(value.notes) && bool(value.carried)
      && (value.damaged === undefined || value.damaged === true)
    case 'app.pdf.imports': return object(value) && Array.isArray(value.imported) && value.imported.every(text) && bool(value.notNow)
    case 'app.pdf.ocr': return value === null || validLines(value)
    case 'app.pdf.keepNotes': return bool(value) || value === 'notes-only'
    case 'app.saveFile': return bool(value)
    default: return value === undefined
  }
}
