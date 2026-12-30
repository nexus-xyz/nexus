import type { LatexState, LatexTrouble, Params, Result } from '@shared/contract'
import { noCompiler } from '@shared/latexUnavailable'

type Push = (event: 'latex.state', state: LatexState) => void

// Only the picture runner supplies a PDF. A browser has no local compiler.
let current: LatexState | undefined
const scenario = () => import.meta.env.VITE_NEXUS_FAKE && new URLSearchParams(location.search).get('latex')
const troubles: LatexTrouble[] = ['main-gone', 'offline', 'too-long', 'too-big', 'no-compiler', 'biber', 'pdftex', 'crashed']

export async function open({ path, main }: Params<'latex.open'>, push: Push): Promise<Result<'latex.open'>> {
  const name = scenario()
  if (!name) return noCompiler.open()
  if (name === 'choose-main' && !main) return { trouble: name, mains: ['article.tex', 'supplement.tex'] }
  if (name === 'no-main' || name === 'untrusted') return { trouble: name }
  current = { doc: 'example', main: main ?? path, phase: 'compiling', run: 1, problems: [] }
  if (name === 'packages') Object.assign(current, { phase: 'packages', packages: 34 })
  if (name === 'waiting') current.phase = 'waiting'
  const opened = current
  if (!['waiting', 'compiling', 'packages'].includes(name)) setTimeout(() => {
    if (current !== opened) return
    const trouble = troubles.find((t) => t === name)
    const error = name === 'failed' || name === 'last-good'
    const warning = name === 'warnings' || name === 'expanded'
    current = {
      ...opened, phase: 'idle', took: 1200, trouble,
      outcome: name === 'stopped' ? 'stopped' : error || trouble ? 'failed' : 'ok',
      pdf: ['ok', 'last-good', 'warnings', 'offline', 'main-gone', 'swap', 'stopped', 'shared', 'expanded'].includes(name) ? { rev: 1, size: 0, made: Date.now() } : undefined,
      problems: error || warning ? [{ severity: warning ? 'warning' : 'error', path, line: 4, message: warning ? 'Reference undefined' : 'Unknown command \\citpe' }] : [],
    }
    push('latex.state', current)
  }, 0)
  return { view: 'sample', state: opened }
}

export async function keep(params: Params<'latex.keep'>, _push: Push): Promise<Result<'latex.keep'>> {
  return current ? [] : params.views
}

export async function close(_params: Params<'latex.close'>, _push: Push): Promise<Result<'latex.close'>> {
  current = undefined
}

export async function compile(_params: Params<'latex.compile'>, push: Push): Promise<Result<'latex.compile'>> {
  if (!scenario()) return noCompiler.compile()
  if (!current) return
  current = { ...current, phase: 'idle', outcome: 'ok', run: current.run + 1, pdf: { rev: current.run + 1, size: 0, made: Date.now() } }
  push('latex.state', current)
}

export async function cancel(_params: Params<'latex.cancel'>, push: Push): Promise<Result<'latex.cancel'>> {
  if (!scenario()) return noCompiler.cancel()
  if (current) push('latex.state', current = { ...current, phase: 'idle', outcome: 'stopped' })
}

export async function pdf({ rev }: Params<'latex.pdf'>, _push: Push): Promise<Result<'latex.pdf'>> {
  if (!scenario()) return noCompiler.pdf()
  return new Uint8Array(await (await fetch(`/latex-example.pdf?rev=${rev}`)).arrayBuffer())
}

export async function toPdf(_params: Params<'latex.toPdf'>, _push: Push): Promise<Result<'latex.toPdf'>> {
  if (!scenario()) return noCompiler.toPdf()
  return { page: 1, x: 72, y: 122, width: 180, height: 14 }
}

export async function toSource(_params: Params<'latex.toSource'>, _push: Push): Promise<Result<'latex.toSource'>> {
  if (!scenario()) return noCompiler.toSource()
  return { path: 'main.tex', line: 4 }
}
