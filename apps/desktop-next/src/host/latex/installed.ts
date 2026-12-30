import { noCompiler } from '@shared/latexUnavailable'
import { onDemand } from './onDemand'
import { packagesOf } from './packages'
import type { LatexService } from './service'

/** Even cleaning the output store must wait for an installed compiler. */
export function installedLatex(root: string, start: (shipped: string) => Promise<LatexService>) {
  const shipped = process.env.NEXUS_ELECTRON_LATEX ?? ''
  const load = onDemand(() => start(shipped))
  const packages = packagesOf(shipped, root)
  return async () => packages.program() ? load() : noCompiler
}
