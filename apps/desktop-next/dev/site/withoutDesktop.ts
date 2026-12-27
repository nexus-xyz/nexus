import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join, relative, resolve } from 'node:path'
import type { Plugin } from 'vite'

// The website's page has no code of the installed app (docs/WEB.md, "The build"). A feature with an `index.web.ts` gives
// the website that file in place of its folder. The dev page's samples and Electron's side of the platform go too. What
// gets in by another way stops the build.

const src = resolve(import.meta.dirname, '../../src/renderer/src')
const features = join(src, 'features')
const only = readdirSync(features).filter((name) => existsSync(join(features, name, 'index.web.ts')))

/** Samples of the dev page: on the website they would be somebody's made-up work. */
const isStub = (file: string) => /\/services\/platform\/(?:\w+Sample|electron)\.ts$/.test(file)
const namesOf = (code: string) => [...code.matchAll(/^export (?:async )?(?:const|function) (\w+)/gm)].map(([, name]) => name!)
const stub = (code: string) =>
  `const only = () => { throw new Error('Only the installed app does this.') }\nexport { ${namesOf(code)
    .map((name) => `only as ${name}`)
    .join(', ')} }`

export function withoutDesktop(): Plugin {
  return {
    name: 'nexus:without-desktop',
    enforce: 'pre',
    async resolveId(id, importer, options) {
      const found = await this.resolve(id, importer, { ...options, skipSelf: true })
      if (!found) return null
      const [name, file] = relative(features, found.id).split('/')
      const inside = importer && relative(features, importer).split('/')[0] === name
      return name && only.includes(name) && !inside && /^(?:index|register|settingsPages)\.ts$/.test(file ?? '') ? join(features, name, 'index.web.ts') : found
    },
    load: (id) => (isStub(id) ? stub(readFileSync(id, 'utf8')) : null),
    generateBundle(_options, bundle) {
      /** What a feature's own web file asks for is meant for the website, and so on down. */
      const meant = new Set<string>()
      const follow = (id: string) => {
        if (meant.has(id)) return
        meant.add(id)
        const info = this.getModuleInfo(id)
        for (const next of [...(info?.importedIds ?? []), ...(info?.dynamicallyImportedIds ?? [])]) if (next.startsWith(features)) follow(next)
      }
      for (const name of only) follow(join(features, name, 'index.web.ts'))
      const wrong = Object.values(bundle)
        .flatMap((file) => (file.type === 'chunk' ? Object.entries(file.modules) : []))
        // What nothing uses is named here too, with nothing left of it.
        .filter(([, { renderedLength }]) => renderedLength > 0)
        .map(([id]) => id.split('?')[0]!)
        .filter((id) => only.some((name) => id.startsWith(join(features, name, '/'))) && !meant.has(id))
      if (wrong.length) this.error(`The website's page got code of the installed app:\n  ${[...new Set(wrong)].map((id) => relative(src, id)).join('\n  ')}\nReach it through the feature's index.ts, and give the website its own answer in index.web.ts.`)
    },
  }
}
