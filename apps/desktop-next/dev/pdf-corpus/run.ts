import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import * as docs from './checks-doc'
import * as texts from './checks-text'
import { Ctx, type Entry_, fail, type Outcome, skip } from './ctx'

// The cross-corpus runner of the PDF reader: every feature on every PDF of a folder of real documents, so no feature is
// fitted to one book. Each feature runs the reader's own functions on a PDF and is judged against what poppler and qpdf
// say of the same file, made without the reader's code. The environment narrows and steers a run (see corpus.test.ts).

type Check = (ctx: Ctx) => Outcome | Promise<Outcome>
/** The features, in the order the table and the JSON list them: the ids of the board's columns. */
export const FEATURES: readonly (readonly [string, Check])[] = [
  ['open', texts.open],
  ['text', texts.text],
  ['select', texts.select],
  ['copy', texts.copy],
  ['hyphen', texts.hyphen],
  ['labels', docs.labels],
  ['outline', docs.outline],
  ['find', texts.find],
  ['links', docs.links],
  ['cite', texts.cite],
  ['anchors', texts.anchors],
  ['save', docs.save],
  ['import', docs.importMarks],
  ['tiles', docs.tiles],
  ['zoom', docs.zoom],
  ['theme', docs.theme],
]

/** Features that the Electron reader does not have at all: they are `skip`, "not in this app", and not a pass. */
export const NOT_IN_THIS_APP = ['tiles']

export interface Report {
  entry: Entry_
  pages: number
  results: { feature: string; outcome: Outcome; ms: number }[]
}

const seconds = (name: string, otherwise: number) => (Number(process.env[name]) > 0 ? Number(process.env[name]) : otherwise)
const list = (name: string) =>
  (process.env[name] ?? '')
    .split(',')
    .map((part) => part.trim())
    .filter(Boolean)

/** One check in a time limit, with what it throws as its `fail`. A hang in a loop of plain code cannot be stopped, only one that awaits. */
async function isolated(check: Check, ctx: Ctx, within: number): Promise<Outcome> {
  let timer: ReturnType<typeof setTimeout> | undefined
  try {
    return await Promise.race([Promise.resolve().then(() => check(ctx)), new Promise<Outcome>((done) => (timer = setTimeout(() => done(fail(`took longer than ${within / 1000} s`)), within)))])
  } catch (error) {
    return fail(`threw: ${error instanceof Error ? (error.stack ?? error.message).split('\n').slice(0, 2).join(' ') : String(error)}`)
  } finally {
    clearTimeout(timer)
  }
}

/** Every feature (or the `only` ones) on one PDF. */
export async function runPdf(entry: Entry_, only: readonly string[], say: (line: string) => void = () => {}): Promise<Report> {
  const [perFeature, budget] = [seconds('PDF_FEATURE_SECS', 240) * 1000, seconds('PDF_BUDGET_SECS', 1500) * 1000]
  const started = Date.now()
  const wanted = FEATURES.filter(([name]) => !only.length || only.includes(name))
  let ctx: Ctx
  try {
    ctx = await Ctx.open(entry.path)
  } catch (error) {
    const why = error instanceof Error ? error.message : String(error)
    return { entry, pages: 0, results: wanted.map(([feature]) => ({ feature, outcome: feature === 'open' ? fail(why) : skip('the PDF did not open'), ms: 0 })) }
  }
  const results: Report['results'] = []
  try {
    for (const [feature, check] of wanted) {
      const left = budget - (Date.now() - started)
      const began = Date.now()
      const outcome = feature === 'tiles' || left > 0 ? await isolated(check, ctx, Math.min(perFeature, Math.max(left, 1000))) : fail(`not run: the ${budget / 1000} s budget for this PDF was used up`)
      const ms = Date.now() - began
      say(`  ${entry.id} ${feature}: ${outcome.verdict} (${ms} ms)`)
      results.push({ feature, outcome, ms })
    }
  } finally {
    ctx.close()
  }
  return { entry, pages: ctx.pages, results }
}

const escape = (text: string) => text.replaceAll('\n', ' ')

/** The JSON of one PDF: `{pdf, kind, layout, pages, results: {feature: {result, detail, ms}}}`. */
export const jsonOf = ({ entry, pages, results }: Report) => ({
  pdf: entry.id,
  kind: entry.kind,
  layout: entry.layout,
  pages,
  results: Object.fromEntries(results.map(({ feature, outcome, ms }) => [feature, { result: outcome.verdict, detail: escape(outcome.detail), ms }])),
})

/** The table, PDF by feature, then every non-pass's detail, then the counts by kind. */
export function table(reports: readonly Report[]): string {
  const width = Math.max(3, ...reports.map(({ entry }) => entry.id.length))
  const cell = (verdict: Outcome['verdict'] | undefined) => (verdict === 'pass' ? 'pass' : verdict === 'fail' ? 'FAIL' : verdict === 'skip' ? 'skip' : '-')
  const out = [`${'pdf'.padEnd(width)} ${FEATURES.map(([name]) => name.padStart(7)).join(' ')}`]
  for (const { entry, results } of reports) out.push(`${entry.id.padEnd(width)} ${FEATURES.map(([name]) => cell(results.find((one) => one.feature === name)?.outcome.verdict).padStart(7)).join(' ')}`)
  out.push('')
  for (const { entry, results } of reports) for (const { feature, outcome, ms } of results) if (outcome.verdict !== 'pass') out.push(`${entry.id} ${outcome.verdict} ${feature} (${ms} ms): ${escape(outcome.detail)}`)
  const kinds = new Map<string, [number, number, number]>()
  for (const { entry, results } of reports)
    for (const { outcome } of results) {
      const counts = kinds.get(entry.kind) ?? [0, 0, 0]
      counts[outcome.verdict === 'pass' ? 0 : outcome.verdict === 'fail' ? 1 : 2]++
      kinds.set(entry.kind, counts)
    }
  out.push('')
  const all = [0, 0, 0]
  for (const [kind, counts] of [...kinds].sort(([a], [b]) => a.localeCompare(b))) {
    out.push(`${kind}: ${counts[0]} pass, ${counts[1]} fail, ${counts[2]} skip`)
    counts.forEach((count, at) => (all[at]! += count))
  }
  out.push(`all: ${all[0]} pass, ${all[1]} fail, ${all[2]} skip`)
  return `${out.join('\n')}\n`
}

/** The PDFs of a manifest the environment's filters keep: `PDF_ONLY` by id, `PDF_KIND` by kind. */
export function chosen(entries: readonly Entry_[]): Entry_[] {
  const [only, kind] = [list('PDF_ONLY'), process.env.PDF_KIND ?? '']
  return entries.filter((entry) => (!only.length || only.includes(entry.id)) && (!kind || entry.kind === kind))
}

/** Runs the checks over `entries`, prints the table and writes one JSON per PDF to `results`. */
export async function runAll(entries: readonly Entry_[], results: string, say: (line: string) => void = console.log): Promise<Report[]> {
  const only = list('PDF_FEATURES')
  mkdirSync(results, { recursive: true })
  const log = join(results, 'progress.log')
  const tell = (line: string) => {
    say(line)
    appendFileSync(log, `${line}\n`)
  }
  const reports: Report[] = []
  for (const entry of entries) {
    const started = Date.now()
    const report = await runPdf(entry, only, tell)
    writeFileSync(join(results, `${entry.id}.json`), JSON.stringify(jsonOf(report), null, 2))
    tell(`${entry.id} done in ${Math.round((Date.now() - started) / 1000)} s`)
    reports.push(report)
  }
  const shown = table(reports)
  writeFileSync(join(results, 'table.txt'), shown)
  say(`\n${shown}`)
  return reports
}

export const defaultResults = () => process.env.PDF_RESULTS || join(tmpdir(), 'pdf-corpus-results')
