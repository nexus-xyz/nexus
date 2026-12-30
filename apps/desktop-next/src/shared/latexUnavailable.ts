import type { LatexApi } from './contract/latex'

function unavailable(): never {
  throw new Error('No LaTeX compiler is installed.')
}

export const noCompiler = {
  open: () => ({ trouble: 'no-compiler' } as const),
  keep: ({ views }: LatexApi['latex.keep']['params']) => views,
  close: () => undefined,
  compile: unavailable,
  cancel: unavailable,
  pdf: unavailable,
  toPdf: unavailable,
  toSource: unavailable,
}
