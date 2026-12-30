import { type OcrLine, validLines } from '@shared/pdfOcr'
import { HUES } from '@shared/pdfNotes'
import type { PdfCacheEntry } from '@shared/contract/app'
import { call } from '@/services/platform'
import type { Words } from './file'
import type { OtherMark } from './read/marks'
import { INDEX_FORMAT, indexFromBytes, indexToBytes, type PageIndex } from './read/pageIndex'

const MARKS_FORMAT = 1
const decoder = new TextDecoder('utf-8', { fatal: true })
const encoder = new TextEncoder()

async function read<T>(entry: PdfCacheEntry, decode: (bytes: Uint8Array) => T | null) {
  try {
    const bytes = await call('app.pdf.cacheGet', entry)
    return bytes ? decode(bytes) : null
  } catch {
    return null
  }
}

async function save(entry: PdfCacheEntry, encode: () => Uint8Array) {
  try {
    await call('app.pdf.cachePut', { ...entry, bytes: encode() })
  } catch {
    // The reader can always rebuild this from the file.
  }
}

export const cachedIndex = (key: string) => read({ key, part: 'index', version: INDEX_FORMAT }, indexFromBytes)
export const saveIndex = (key: string, pages: readonly (PageIndex | undefined)[]) =>
  save({ key, part: 'index', version: INDEX_FORMAT }, () => indexToBytes(pages))

const strings = (value: unknown): value is string[] => Array.isArray(value) && value.every((item) => typeof item === 'string')

// Quote lookup uses the same folded text as find.
export function cachedWords(key: string) {
  return read<Words>({ key, part: 'words', version: INDEX_FORMAT }, (bytes) => {
    const { pages, labels } = JSON.parse(decoder.decode(bytes))
    return strings(pages) && pages.length && (labels === undefined || (strings(labels) && labels.length === pages.length)) ? { pages, labels } : null
  })
}

export const saveWords = (key: string, words: Words) =>
  save({ key, part: 'words', version: INDEX_FORMAT }, () => encoder.encode(JSON.stringify(words)))

function coordinates(value: unknown, length: number) {
  return Array.isArray(value) && value.length === length && value.every(Number.isFinite)
}

function validMark(mark: OtherMark) {
  if (!HUES.includes(mark.hue) || (mark.created !== undefined && !Number.isFinite(mark.created)) || (mark.edited !== undefined && !Number.isFinite(mark.edited))) return false
  if (typeof mark.id !== 'string' || typeof mark.ref !== 'string' || typeof mark.words !== 'string' || !Number.isSafeInteger(mark.page) || mark.page < 1 || !coordinates(mark.box, 4)) return false
  if (mark.kind === 'highlight') return Array.isArray(mark.boxes) && mark.boxes.length && mark.boxes.every((box) => coordinates(box, 4))
  if (mark.kind === 'ink') return Number.isFinite(mark.width) && Array.isArray(mark.strokes) && mark.strokes.length && mark.strokes.every((stroke) => Array.isArray(stroke) && stroke.length && stroke.every((pair) => coordinates(pair, 2)))
  return mark.kind === 'card' && typeof mark.icon === 'boolean'
}

export function cachedMarks(key: string) {
  return read<OtherMark[]>({ key, part: 'marks', version: MARKS_FORMAT }, (bytes) => {
    const marks = JSON.parse(decoder.decode(bytes))
    return Array.isArray(marks) && marks.every(validMark) ? marks : null
  })
}

export const saveMarks = (key: string, marks: readonly OtherMark[]) =>
  save({ key, part: 'marks', version: MARKS_FORMAT }, () => encoder.encode(JSON.stringify(marks)))

const scan = (key: string, page: number) => ({ key, part: `ocr-${page}` as const, version: 1 })
export const cachedScan = (key: string, page: number) => read(scan(key, page), bytes => {
  const lines: unknown = JSON.parse(decoder.decode(bytes))
  return validLines(lines) ? lines : null
})
export const saveScan = (key: string, page: number, lines: OcrLine[]) =>
  save(scan(key, page), () => encoder.encode(JSON.stringify(lines)))
