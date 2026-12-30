import type { LatexApi } from '@shared/contract'
import type { Handlers } from './types'

export const latexHandlers: Handlers<keyof LatexApi> = {
  'latex.open': async (params, context) => (await context.latex()).open(params),
  'latex.keep': async (params, context) => (await context.latex()).keep(params),
  'latex.close': async (params, context) => (await context.latex()).close(params),
  'latex.compile': async (params, context) => (await context.latex()).compile(params),
  'latex.cancel': async (params, context) => (await context.latex()).cancel(params),
  'latex.pdf': async (params, context) => (await context.latex()).pdf(params),
  'latex.toPdf': async (params, context) => (await context.latex()).toPdf(params),
  'latex.toSource': async (params, context) => (await context.latex()).toSource(params),
}
