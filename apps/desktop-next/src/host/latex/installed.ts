import { noCompiler } from '@shared/latexUnavailable'
import { packagesOf } from './packages'
import type { LatexService } from './service'

/** Even cleaning the output store must wait for an installed compiler. */
export function installedLatex(shipped: string, root: string, start: () => Promise<LatexService>) {
  const packages = packagesOf(shipped, root)
  return async () => packages.program() ? start() : noCompiler
}
