import { randomUUID } from 'node:crypto'
import { lstat, readFile } from 'node:fs/promises'
import { join, parse, relative, sep } from 'node:path'
import type { LatexApi, LatexState } from '@shared/contract/latex'
import { type Engine, fileIn, folderOf, isInside } from '../code/place'
import { auxiliary, unchanged } from './auxiliary'
import { type Guard, guardOf } from './guard'
import { inputsOf } from './inputs'
import { mainOf } from './mains'
import { type Packages, packagesOf } from './packages'
import { compile, type Verdict } from './run'
import { type Good, idOf, remove, Store } from './store'
import { inputsIn, toPdf, toSource } from './synctex'
import { insideOf, sourceOf, treeOf } from './tree'
import { changed, InputWatch, stamps, type Stamps } from './watch'

interface Parts {
  engine: Engine
  push(state: LatexState): void
  root: string
  shipped: string
  timeoutMs?: number
  guard?: Guard
  packages?: Packages
}

interface Doc {
  folder: string
  main: string
  place: string
  state: LatexState
  good?: Good
  watch: InputWatch
  inputs: Stamps
  job?: AbortController
  timer?: NodeJS.Timeout
  sent: number
}

const display = (folder: string, file: string) => relative(folder, file).split(sep).join('/')
const failure = (trouble: LatexState['trouble']): Verdict => ({ ok: false, trouble, problems: [] })

async function sources(folder: string, main: string, good?: Good) {
  const files = new Set([main, ...await inputsOf(folder, main)])
  if (good) {
    for (const name of await inputsIn(good.sync).catch(() => [])) files.add(sourceOf(good.tree, name))
  }
  return [...files].filter(file => isInside(folder, file))
}

export class LatexService {
  private store: Store
  private packages: Packages
  private ready: Promise<Guard>
  private docs = new Map<string, Doc>()
  private loading = new Map<string, Promise<Doc>>()
  private views = new Map<string, { doc: Doc; timer: NodeJS.Timeout }>()
  private waiting = new Set<Doc>()
  private running = new Set<string>()
  private stopped = false

  constructor(private parts: Parts) {
    this.store = new Store(parts.root)
    this.packages = parts.packages ?? packagesOf(parts.shipped, parts.root)
    this.ready = this.store.clean().then(() => parts.guard ?? guardOf(process.platform))
  }

  async open({ place, path, main }: LatexApi['latex.open']['params']): Promise<LatexApi['latex.open']['result']> {
    const guard = await this.ready
    const folder = await folderOf(this.parts.engine, place)
    if (guard.needs === 'trust' && await this.parts.engine.trusted(place) !== true) return { trouble: 'untrusted' }
    const file = await fileIn(folder, path).catch(() => undefined)
    if (!file) return { trouble: 'main-gone' }
    const choice = main ? await fileIn(folder, main).catch(() => undefined) : undefined
    if (main && !choice) return { trouble: 'main-gone' }
    const kept = await this.store.choice(folder, file, choice)
    const found = choice ? { main: choice } : await mainOf(folder, file, kept)
    if ('mains' in found) {
      const mains = found.mains.filter(name => isInside(folder, name)).map(name => display(folder, name))
      return mains.length ? { trouble: 'choose-main', mains } : { trouble: 'no-main' }
    }
    const source = await fileIn(folder, found.main).catch(() => undefined)
    if (!source) return { trouble: 'main-gone' }
    const id = idOf(folder, source)
    let doc = this.docs.get(id)
    if (!doc) {
      let pending = this.loading.get(id)
      if (!pending) {
        pending = this.load(folder, source, place, id).finally(() => this.loading.delete(id))
        this.loading.set(id, pending)
      }
      doc = await pending
    }
    if (this.stopped) throw new Error('Compiler stopped')
    const view = randomUUID()
    this.views.set(view, { doc, timer: setTimeout(() => this.drop(view), 150000).unref() })
    if (!this.docs.has(id)) {
      this.docs.set(id, doc)
      doc.watch.start(doc.inputs)
      if (!doc.state.outcome) this.request(doc)
    }
    return { view, state: { ...doc.state } }
  }

  private async load(folder: string, main: string, place: string, id: string): Promise<Doc> {
    const good = await this.store.load(folder, main)
    const inputs = await stamps(await sources(folder, main, good))
    const current = good?.started && !changed(good.inputs, inputs)
    const doc: Doc = {
      folder, main, place, good, inputs, sent: 0,
      state: { doc: id, main: display(folder, main), run: 0, phase: 'idle', problems: [], pdf: good?.pdf, outcome: current ? 'ok' : undefined },
      watch: new InputWatch(() => this.request(doc), main),
    }
    return doc
  }

  async keep({ views }: LatexApi['latex.keep']['params']) {
    return views.filter(view => !this.views.get(view)?.timer.refresh())
  }

  async close({ view }: LatexApi['latex.close']['params']) {
    this.drop(view)
  }

  private drop(view: string) {
    const lease = this.views.get(view)
    if (!lease) return
    clearTimeout(lease.timer)
    this.views.delete(view)
    const { doc } = lease
    if ([...this.views.values()].some(other => other.doc === doc)) return
    this.docs.delete(doc.state.doc)
    this.waiting.delete(doc)
    doc.watch.close()
    clearTimeout(doc.timer)
    doc.job?.abort()
  }

  private lookup(id: string) {
    const doc = this.docs.get(id)
    if (!doc) throw new Error('Document is not open')
    return doc
  }

  async compile({ doc }: LatexApi['latex.compile']['params']) {
    this.request(this.lookup(doc))
  }

  async cancel({ doc }: LatexApi['latex.cancel']['params']) {
    const item = this.lookup(doc)
    if (item.state.phase === 'idle') return
    const queued = this.waiting.delete(item)
    item.job?.abort()
    if (queued) {
      // Consume the save that queued this run so the watch won't request it again.
      item.watch.close()
      const run = item.state.run
      const current = await stamps(item.inputs.keys())
      if (this.docs.get(doc) !== item || item.state.run !== run || this.waiting.has(item)) return
      item.inputs = current
    }
    // A cancellation can arrive before the new baseline has installed its watch.
    item.watch.start(item.inputs)
    this.update(item, { phase: 'idle', outcome: 'stopped', packages: undefined, trouble: undefined })
  }

  private update(doc: Doc, fields: Partial<LatexState>) {
    Object.assign(doc.state, fields)
    const send = () => {
      doc.timer = undefined
      doc.sent = Date.now()
      this.parts.push({ ...doc.state })
    }
    const wait = doc.sent + 100 - Date.now()
    if (doc.state.phase === 'idle' || wait <= 0) {
      clearTimeout(doc.timer)
      send()
    } else doc.timer ??= setTimeout(send, wait)
  }

  private request(doc: Doc) {
    if (this.docs.get(doc.state.doc) !== doc) return
    doc.job?.abort()
    this.waiting.add(doc)
    this.drain()
    if (this.waiting.has(doc)) this.update(doc, { phase: 'waiting' })
  }

  private drain() {
    for (const doc of this.waiting) {
      if (this.running.size >= 2) break
      const id = doc.state.doc
      if (this.running.has(id)) continue
      this.waiting.delete(doc)
      this.running.add(id)
      // Ignore pending checks from the previous run while collecting the new baseline.
      doc.watch.close()
      const job = new AbortController()
      doc.job = job
      const started = Date.now()
      this.update(doc, { phase: 'compiling', run: doc.state.run + 1, packages: undefined, trouble: undefined })
      // One clock covers preparation, package downloads, all retries and publication.
      const deadline = new AbortController()
      const timer = setTimeout(() => deadline.abort(), this.parts.timeoutMs ?? 600_000)
      const signal = AbortSignal.any([job.signal, deadline.signal])
      const expired = new Promise<Verdict>(resolve => {
        deadline.signal.addEventListener('abort', () => resolve(failure('too-long')), { once: true })
      })
      void Promise.race([this.build(doc, signal, started), expired]).catch(() => failure('crashed')).then(result => {
        if (job.signal.aborted) return
        this.update(doc, {
          phase: 'idle', outcome: result.ok ? 'ok' : 'failed', trouble: result.trouble,
          problems: result.problems, packages: undefined, pdf: doc.good?.pdf, took: Date.now() - started,
        })
      }).finally(() => {
        clearTimeout(timer)
        doc.job = undefined
        this.running.delete(id)
        this.drain()
      })
    }
  }

  private async build(doc: Doc, signal: AbortSignal, started: number): Promise<Verdict> {
    const { folder, main } = doc
    const guard = await this.ready
    const before = await stamps(doc.inputs.keys())
    signal.throwIfAborted()
    doc.inputs = before
    doc.watch.start(before)
    if (!before.get(main) || await fileIn(folder, main).catch(() => null) !== main) return failure('main-gone')
    if (guard.needs === 'trust' && await this.parts.engine.trusted(doc.place) !== true) return failure('untrusted')
    try {
      await this.packages.ready()
    } catch {
      return failure('no-compiler')
    }
    const program = this.packages.program()
    if (!program) return failure('no-compiler')
    const recipe = await this.packages.recipe(main)
    const scan = await sources(folder, main)
    const fresh = await stamps(scan.filter(file => !before.has(file)))
    signal.throwIfAborted()
    for (const [file, value] of fresh) before.set(file, value)
    doc.watch.start(before)
    let last = doc.good?.out
    let original: Verdict | undefined
    for (;;) {
      signal.throwIfAborted()
      const cwd = await this.store.begin(doc.state.doc)
      try {
        const tree = await treeOf({ folder, main, inside: join(cwd, 'in'), last, withoutBib: !!original, beside: recipe.beside })
        const result = await compile({
          guard, packages: this.packages, program, tree, args: recipe.args, cwd, signal,
          progress: packages => {
            if (!signal.aborted) this.update(doc, { phase: 'packages', packages })
          },
        })
        signal.throwIfAborted()
        if (last && tree.reused?.size) {
          const retry = result.ok
            ? !await unchanged(last, tree.reused, join(cwd, 'out'))
            : !result.trouble || result.trouble === 'crashed'
          if (retry) {
            last = undefined
            continue
          }
        }
        if (!result.ok) {
          if (original) return original
          if (result.bibtexPanic) {
            const { dir, name } = parse(main)
            const list = await lstat(join(dir, name + '.bbl')).catch(() => null)
            if (!list?.isFile()) return result
            original = result
            last = undefined
            continue
          }
          return result
        }
        if (original) result.problems.unshift({
          severity: 'warning',
          message: 'BibTeX stopped. Nexus used the saved reference list, which may be out of date.',
        })
        // Collect the new inputs before publishing. A save during the scan still cancels this run.
        const files = new Set(scan)
        const sync = join(cwd, 'out', parse(main).name + '.synctex.gz')
        for (const name of await inputsIn(sync).catch(() => [])) {
          const file = sourceOf(tree, name)
          if (isInside(folder, file)) files.add(file)
        }
        const next = await stamps([...files].filter(file => !before.has(file)))
        // Only SyncTeX knew about these files. A save since the start may have missed this PDF.
        const missed = [...next].some(([file, stamp]) =>
          stamp ? Number(stamp.split(':')[1]) >= started : !auxiliary.test(file))
        for (const file of files) if (before.has(file)) next.set(file, before.get(file)!)
        signal.throwIfAborted()
        if (missed) {
          // An input discovered on every pass must not restart the deadline.
          for (const [file, stamp] of next) before.set(file, stamp)
          doc.watch.start(before)
          this.update(doc, { phase: 'compiling', run: doc.state.run + 1, packages: undefined })
          continue
        }
        const old = doc.good
        const good = await this.store.publish(cwd, tree, main, started, (old?.pdf.rev ?? 0) + 1, () => !signal.aborted, next)
        if (good) {
          doc.good = good
          if (old) void remove(old.cwd)
          doc.inputs = next
          doc.watch.start(next)
        }
        return result
      } catch (error) {
        if (original) return original
        throw error
      } finally {
        if (doc.good?.cwd !== cwd) await remove(cwd)
      }
    }
  }

  async pdf({ doc, rev }: LatexApi['latex.pdf']['params']) {
    const item = this.lookup(doc)
    const good = item.good
    if (good?.pdf.rev !== rev) return null
    const bytes = await readFile(good.file).catch(() => null)
    return item.good === good ? bytes : null
  }

  async toPdf({ doc, path, line }: LatexApi['latex.toPdf']['params']) {
    const { folder, good } = this.lookup(doc)
    if (!good) return null
    return toPdf(good.sync, insideOf(good.tree, await fileIn(folder, path)), line).catch(() => null)
  }

  async toSource({ doc, page, x, y }: LatexApi['latex.toSource']['params']) {
    const { folder, good } = this.lookup(doc)
    if (!good) return null
    const hit = await toSource(good.sync, page, x, y).catch(() => null)
    if (!hit) return null
    const file = await fileIn(folder, sourceOf(good.tree, hit.source)).catch(() => null)
    return file ? { path: display(folder, file), line: hit.line } : null
  }

  stopNow() {
    this.stopped = true
    for (const view of this.views.keys()) this.drop(view)
  }
}
