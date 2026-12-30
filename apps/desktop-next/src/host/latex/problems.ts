import { dirname, relative, resolve, sep } from 'node:path'
import type { LatexProblem, LatexTrouble } from '@shared/contract/latex'
import { fileIn, isInside } from '../code/place'
import { sourceText, uncomment } from './inputs'
import { sourceOf, type Tree } from './tree'

function packageLine(text: string, name: string) {
  const source = uncomment(text)
  for (const match of source.matchAll(/\\(?:usepackage|RequirePackage)\s*(?:\[[^\]]*\]\s*)?\{([^}]*)\}/g)) {
    if (match[1]!.split(',').some((part) => part.trim() + '.sty' === name)) return source.slice(0, match.index).split('\n').length
  }
}

function outside(path: string) {
  return `Nexus can't read “${path}” because it's outside this project. Move it into the project.`
}

function explain(message: string, missing?: string, context?: string) {
  if (/pdfLaTeX not detected|requires? pdf(?:la)?tex/i.test(message)) {
    return 'This document class needs pdfLaTeX. Compile it with pdfLaTeX or choose a class that supports XeLaTeX.'
  }
  if (missing?.endsWith('.sty')) return `Package “${missing.slice(0, -4)}” not found`
  if (missing) return `Image or file “${missing}” not found`
  if (message.startsWith('Undefined control sequence')) {
    const command = context?.match(/\\(?:[a-zA-Z@]+|.)/g)?.at(-1)
    return command ? 'Unknown command ' + command : 'Unknown command'
  }
  if (message.startsWith('Missing $ inserted')) return 'Math needs $…$ around it'
  const mismatch = /(\\begin\{[^}]+\})(?: on input line \d+)? ended by (\\end\{[^}]+\})/.exec(message)
  return mismatch ? mismatch[1] + ' is closed by ' + mismatch[2] : message
}

// TeX splits the excerpt immediately after the offending command.
function excerpt(context: string, rest: string) {
  const before = context.replace(/^l\.\d+\s*/, '')
  if (!before.startsWith('...') && !rest.endsWith('...')) return
  return before.replace(/^\.\.\.[^\\\s]*\s+/, '…') + rest.trimStart().replace(/\.\.\.$/, '…')
}

const limit = 200

function unresolved(message: string) {
  return /\b(Citation|Reference) [`']([^']+)'[^\n]*\bundefined\b/.exec(message)
}

function warningKey(message: string, text: string) {
  const ref = unresolved(message)
  if (ref) return ref[1] + ':' + ref[2]
  // XeTeX names the source line. The PDF writer repeats the character without a location.
  const glyph = /^(?:Missing character: .*|could not represent character .*)\((?:"|0x|U\+)([\da-fA-F]+)\) in font "?([^"!]+)/
    .exec(message)
  if (glyph) return glyph[1]!.toUpperCase() + ':' + glyph[2]
  return message.startsWith('Missing character:') ? message : text
}

function ignored(message: string) {
  // XeTeX font tracing can fill the entire list before a citation warning arrives.
  if (/^(?:Requested font ".*" at [\d.]+pt|\s*-> \S+)$/.test(message)) return true
  // The PDF writer reports these for each embedded figure, without a source location.
  if (/^Object @(?:figure|table)\.\S+ already defined\.$/.test(message)) return true
  if (message.startsWith('Trying to include PDF file with version (') && message.includes('newer than current output PDF setting')) return true
  return /^(?:(?:Over|Under)full \\[hv]box\b|warnings were issued by the TeX engine)/.test(message)
}

// Some warnings appear only in the final log. TeX wraps even the word "undefined".
function addReferences(log: string, problems: Map<string, LatexProblem>) {
  const groups = new Map<string, Set<string>>()
  const warnings = /^(?:LaTeX|Package \S+) Warning: (?:Citation|Reference) [^\r\n]*(?:\r?\n(?!(?:LaTeX|Package \S+) Warning:)[^\r\n]+){0,3}/gm
  for (const match of log.matchAll(warnings)) {
    const ref = unresolved(match[0].replace(/\r?\n/g, ''))
    if (!ref || problems.has(ref[1] + ':' + ref[2])) continue
    const kind = ref[1]!
    if (!groups.has(kind)) groups.set(kind, new Set())
    groups.get(kind)!.add(ref[2]!)
  }
  const count = [...groups.values()].reduce((sum, keys) => sum + keys.size, 0)
  const group = problems.size + count > limit
  for (const [kind, keys] of groups) {
    if (problems.size >= limit) break
    if (group && keys.size > 1) {
      const message = `${keys.size} undefined ${kind.toLowerCase()}s`
      problems.set(kind, { severity: 'warning', message, detail: [...keys].join(', ') })
    } else {
      for (const key of keys) problems.set(kind + ':' + key, { severity: 'warning', message: `Undefined ${kind.toLowerCase()} “${key}”` })
    }
  }
}

export class ProblemReader {
  private readonly problems = new Map<string, LatexProblem>()
  private readonly printed: string[] = []
  private pending?: string
  private bitmap?: string
  private missingPackageAt?: string
  private count = 0
  private reason?: LatexTrouble

  constructor(private readonly tree: Tree) {}

  // We stop before the next pass, when Tectonic has not written the log yet.
  print(line: string) {
    if (this.printed.length >= 2 * limit) return
    if (this.printed.length % 2 || /^l\.\d+\b/.test(line)) this.printed.push(line)
  }

  get errors() {
    return this.count
  }

  get trouble() {
    return this.reason
  }

  line(text: string): 'pass-over' | 'download' | 'offline' | undefined {
    const bitmap = /^warning: Tectonic unable to generate PK font "([^"]+)"/.exec(text)
    if (bitmap) this.bitmap = bitmap[1]
    if (/^note: Running external tool biber/i.test(text)) this.reason = 'biber'
    if (/^note: downloading /i.test(text)) return 'download'
    if (/failed to download|failure fetching|this bundle isn't cached, and we couldn't get it from the internet/i.test(text)) return 'offline'
    if (/^note: (?:Rerunning TeX|Running BibTeX|Running xdvipdfmx)/.test(text)) return 'pass-over'

    const match = /^(error|warning):\s*(?:([^\n]+?):(\d+):\s*)?(.*)$/.exec(text)
    if (!match) {
      if (this.pending && text.trim()) {
        const prefix = this.pending
        this.pending = undefined
        return this.line(prefix + text.trim())
      }
      return
    }
    const [, level, path, number, message = ''] = match
    const severity = level === 'error' ? 'error' : 'warning'
    this.pending = undefined
    if (!message) {
      this.pending = text + ' '
      return
    }
    if (severity === 'error') {
      this.count++
      // With continue-on-errors, one absent package also produces two errors at the next token.
      if (path && number) {
        const location = path + ':' + number
        if (/File [`'][^']+\.sty' not found/.test(message)) this.missingPackageAt = location
        else if (location === this.missingPackageAt && /^(?:Undefined control sequence|LaTeX Error: The package \. failed to load\.)$/.test(message)) return
      }
      if (/hpdftex\.def|pdfLaTeX not detected|requires? pdf(?:la)?tex/i.test(text)) this.reason = 'pdftex'
      if (this.problems.size && /^(something bad happened inside|the XeTeX engine had)/.test(message) && this.count > 1) return
    } else if (ignored(message)) return
    const key = severity === 'warning' ? warningKey(message, text) : text
    if (this.problems.has(key)) return
    if (this.problems.size >= limit) {
      if (severity === 'warning') return
      const warning = [...this.problems].find(([, p]) => p.severity === 'warning')
      if (!warning) return
      this.problems.delete(warning[0])
    }
    const problem: LatexProblem = { severity, message }
    if (path) problem.path = path
    if (number && +number > 0) problem.line = +number
    this.problems.set(key, problem)
  }

  async done(log: string | null): Promise<LatexProblem[]> {
    if (this.bitmap && [...this.problems.values()].some(p => p.severity === 'error' && p.message.includes('xdvipdfmx'))) {
      return [{
        severity: 'error',
        message: `Nexus can't use the bitmap font “${this.bitmap}”. Choose a scalable font instead.`,
        detail: [...this.problems.values()].map(p => p.message).join('\n'),
      }]
    }
    const { folder, main } = this.tree
    const files = new Map<string, Promise<string | undefined>>()
    let lastFile: string | undefined
    let sourceLines: string[] = []
    async function sourceLine(file: string, number: number) {
      if (lastFile !== file) {
        lastFile = file
        const text = await sourceText(file, 1024 * 1024, true).catch(() => '')
        sourceLines = text.split(/\r?\n/)
      }
      return uncomment(sourceLines[number - 1] ?? '').trim().slice(0, 512)
    }
    const lines = this.errors ? log?.split(/\r?\n/) ?? this.printed : undefined
    const details = new Map<string, number | undefined>()
    const locations = new Map<number, Set<string>>()
    for (const p of this.problems.values()) {
      if (p.severity !== 'error' || !p.line || !p.path) continue
      if (!locations.has(p.line)) locations.set(p.line, new Set())
      locations.get(p.line)!.add(p.path)
    }
    lines?.forEach((line, i) => {
      const key = /^l\.(\d+)\b/.exec(line)?.[1]
      if (key) details.set(key, details.has(key) ? undefined : i)
    })
    if (log && !this.errors) addReferences(log, this.problems)
    const result = new Map<string, LatexProblem>()
    for (const raw of this.problems.values()) {
      const p = { ...raw }
      const missing = /File [`']([^']+)' not found/.exec(p.message)?.[1]
      if (p.severity === 'error') {
        const index = p.line && locations.get(p.line)?.size === 1 ? details.get(String(p.line)) : undefined
        const context = index === undefined ? undefined : lines?.[index]
        const rest = index === undefined ? '' : lines?.[index + 1]?.trimEnd() ?? ''
        const snippet = context && raw.message.startsWith('Undefined control sequence') && excerpt(context, rest)
        if (snippet) {
          p.message = 'Unknown command in “' + snippet + '”'
        } else {
          p.message = explain(raw.message, missing, log ? context : undefined)
          if (log && context) p.detail = [raw.message, context, rest].join('\n').trimEnd()
          else if (p.message !== raw.message) p.detail = raw.message
        }
      }
      if (p.path) {
        const source = sourceOf(this.tree, resolve(dirname(main), p.path))
        if (!isInside(folder, source)) {
          p.message = outside(p.path)
          p.path = source
        } else {
          if (!files.has(source)) files.set(source, fileIn(folder, source).catch(() => fileIn(folder, source + '.tex').catch(() => undefined)))
          const file = await files.get(source)
          if (!file) {
            p.message = p.path + (p.line ? ':' + p.line : '') + ' — ' + p.message
            delete p.path
            delete p.line
          } else {
            p.path = relative(folder, file).split(sep).join('/')
            if (missing?.endsWith('.sty')) {
              const text = await sourceText(file, 1024 * 1024).catch(() => '')
              p.line = packageLine(text, missing) ?? p.line
            } else if (p.line && p.message === 'Unknown command') {
              // The compiler can stop before it writes the log. Use only this file's line.
              const line = await sourceLine(file, p.line)
              if (line) {
                const commands = line.match(/\\(?:[a-zA-Z@]+|.)/g)
                p.message += commands?.length === 1 ? ' ' + commands[0] : ' in “' + line + '”'
                p.detail = raw.message + '\n' + line
              }
            }
          }
        }
      }
      if (missing && !isInside(folder, sourceOf(this.tree, resolve(dirname(main), missing)))) p.message = outside(missing)
      if (p.message) result.set(JSON.stringify([p.severity, p.path, p.line, p.message]), p)
    }
    return [...result.values()].sort((a, b) => Number(a.severity === 'warning') - Number(b.severity === 'warning'))
  }
}
