import { PICTURE_TYPES, type Cell, type Opened, type Output, type Picture } from './notebook'

type Fields = Record<string, unknown>
const fields = (value: unknown): Fields => (value && typeof value === 'object' && !Array.isArray(value) ? (value as Fields) : {})
const string = (value: unknown) => (typeof value === 'string' ? value : undefined)

function text(value: unknown): string | undefined {
  if (!Array.isArray(value)) return string(value)
  return value.every((line) => typeof line === 'string') ? value.join('') : undefined
}

function pictureOf(data: Fields): Picture | undefined {
  const svg = text(data['image/svg+xml'])
  if (svg) return { type: 'image/svg+xml', data: svg }
  for (const type of PICTURE_TYPES) {
    const body = text(data[type])
    if (body) return { type, data: body }
  }
}

// Python often saves the object's class or memory address in place of a description.
const REPR = /^<(?:(?:class|Figure size) [^<>\r\n]+|[^<>\r\n]+ (?:object|at (?:0x)?[\da-fA-F]+))>$/

function display(data: Fields): Output | undefined {
  // Some kernels save a display with no data before each plot. It is not an output that failed.
  if (!Object.keys(data).length) return
  const other = Object.keys(data).find((type) => type !== 'text/plain')
  const fallback = text(data['text/plain'])
  const plain = other && fallback && REPR.test(fallback.trim()) ? undefined : fallback
  const html = text(data['text/html'])
  const picture = pictureOf(data)
  if (html) {
    const scripts = /<script\b/i.test(html)
    if (!scripts || !picture) return { kind: 'html', html, scripts, plain }
  } else {
    const markdown = text(data['text/markdown'])
    if (markdown) return { kind: 'markdown', text: markdown }
    const tex = text(data['text/latex'])
    if (tex) return { kind: 'latex', tex, plain }
  }
  if (picture) return { kind: 'picture', picture, plain }
  if (html === '' && !plain) return
  // A script is never run. The view says so, whatever else the output holds as text.
  if (data['application/javascript'] !== undefined) return { kind: 'unsupported', type: 'application/javascript', plain }
  if (plain !== undefined) return { kind: 'text', from: 'result', text: plain }
  return { kind: 'unsupported', type: other ?? '' }
}

function outputs(values: unknown): Output[] {
  const result: Output[] = []
  if (!Array.isArray(values)) return result
  for (const value of values) {
    const item = fields(value)
    switch (item.output_type) {
      case 'stream': {
        const from = item.name === 'stderr' ? 'stderr' : 'stdout'
        const chunk = text(item.text) ?? ''
        const last = result.at(-1)
        if (last?.kind === 'text' && last.from === from) last.text += chunk
        else result.push({ kind: 'text', from, text: chunk })
        break
      }
      case 'error': {
        const lines = item.traceback
        const trace = Array.isArray(lines) ? lines.filter((line) => typeof line === 'string').join('\n') : string(lines) ?? ''
        result.push({ kind: 'error', name: string(item.ename) ?? '', message: string(item.evalue) ?? '', trace })
        break
      }
      case 'execute_result':
      case 'display_data': {
        const output = display(fields(item.data))
        if (output) result.push(output)
        break
      }
      default:
        result.push({ kind: 'unsupported', type: string(item.output_type) ?? '' })
    }
  }
  return result
}

// Older writers omit ids. Match unchanged cells across insertions without keeping another copy of their source.
function sourceKey(source: string) {
  let hash = 0
  for (let i = 0; i < source.length; i++) hash = (Math.imul(hash, 31) + source.charCodeAt(i)) | 0
  return 'source-' + hash
}

function readCells(values: unknown[]): Cell[] {
  const seen = new Map<string, number>()
  return values.map((value, index) => {
    const cell = fields(value)
    const source = text(cell.source)
    const id = string(cell.id) ? 'id-' + cell.id : sourceKey(source ?? '')
    const n = seen.get(id) ?? 0
    seen.set(id, n + 1)
    const base = { key: id + ':' + n, at: index + 1 }
    if (source !== undefined) {
      switch (cell.cell_type) {
        case 'raw':
          return { ...base, kind: 'raw', source }
        case 'markdown': {
          const attachments = new Map<string, Picture>()
          for (const [name, data] of Object.entries(fields(cell.attachments))) {
            const picture = pictureOf(fields(data))
            if (picture) attachments.set(name, picture)
          }
          return { ...base, kind: 'markdown', source, attachments }
        }
        case 'code': {
          const count = cell.execution_count
          return { ...base, kind: 'code', source, count: typeof count === 'number' && Number.isSafeInteger(count) ? count : undefined, outputs: outputs(cell.outputs) }
        }
      }
    }
    return { ...base, kind: 'broken' }
  })
}

export function openNotebook(input: string): Opened {
  let file: Fields
  try {
    file = fields(JSON.parse(input.replace(/^\uFEFF/, '')))
  } catch {
    return { kind: 'unreadable', why: 'not-json' }
  }
  const version = file.nbformat
  if (typeof version === 'number' && Number.isInteger(version) && version > 0 && version < 4) return { kind: 'old-format', version }
  if (version !== 4 || !Array.isArray(file.cells)) return { kind: 'unreadable', why: 'not-a-notebook' }
  const meta = fields(file.metadata)
  const language = string(fields(meta.language_info).name) || string(fields(meta.kernelspec).language) || 'python'
  return { kind: 'notebook', notebook: { language: language.toLowerCase(), cells: readCells(file.cells) } }
}
