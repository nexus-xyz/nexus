import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import type { Plugin } from 'vite'

// THIRD_PARTY_NOTICES.txt: the licences of all packages in a build. Each build writes it from what it really read, so
// nobody keeps a list. The desktop app ships it beside NOTICE (electron-builder.yml, scripts/after-pack.cjs looks), and
// the website's page has it beside boot.js. Electron's and Chromium's own come with electron-builder.

const root = import.meta.dirname
interface Package {
  license?: string
  dev?: boolean
  devOptional?: boolean
}
const lock = (JSON.parse(readFileSync(join(root, 'package-lock.json'), 'utf8')) as { packages: Record<string, Package> }).packages
/** What the app takes along as it is (`externalizeDeps`), beside what is bundled. */
const along = Object.keys(lock).filter((path) => path && !lock[path]!.dev && !lock[path]!.devOptional)
/** Its reset is in the page's CSS, and no import says so. */
const ALWAYS = ['node_modules/tailwindcss']

/** Of all builds of one run: main, preload, the page and its workers. */
const read = new Set<string>()

const LEGAL = /^(licen[cs]e|copying|notice|copyright|third[-_]?party)/i
function legalFiles(folder: string): string[] {
  return readdirSync(folder, { withFileTypes: true })
    .filter(({ name }) => name !== 'node_modules')
    .sort((a, b) => (a.name < b.name ? -1 : 1))
    .flatMap((one) => (one.isDirectory() ? legalFiles(join(folder, one.name)) : LEGAL.test(one.name) && !/\.([cm]?[jt]s|map|json)$/.test(one.name) ? [join(folder, one.name)] : []))
}
const textOf = (file: string) => readFileSync(file, 'utf8').replaceAll('\r\n', '\n').trim()

const MIT = `Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.`

/** The folder of the package that a file is in: `node_modules/a/node_modules/@b/c`. */
export function packageOf(id: string): string | undefined {
  const path = id.replaceAll('\\', '/').replace(/^\0/, '')
  return /^.*?((?:node_modules\/(?:@[^/]+\/)?[^/@][^/]*\/)+)/.exec(path.slice(Math.max(0, path.indexOf('node_modules/'))))?.[1]?.slice(0, -1)
}

export function noticesOf(packages: Iterable<string>): string {
  const rule = '='.repeat(80)
  const parts = new Map<string, string>()
  for (const path of packages) {
    const folder = join(root, path)
    // Built for another system: npm did not bring it, so it is in no build of this one.
    if (!existsSync(join(folder, 'package.json'))) continue
    const about = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8')) as { name: string; version: string; license?: string; author?: string | { name?: string }; repository?: string | { url?: string }; homepage?: string }
    const name = `${about.name} ${about.version}`
    if (parts.has(name)) continue
    const texts = [...new Set(legalFiles(folder).map(textOf))].filter(Boolean)
    const license = about.license ?? lock[path]?.license
    if (texts.length === 0) {
      if (license !== 'MIT') throw new Error(`${name} (${license ?? 'no licence named'}) has no licence text. Say in vite.notices.ts what ships for it.`)
      texts.push(`Copyright (c) ${(typeof about.author === 'string' ? about.author : about.author?.name) ?? `the authors of ${about.name}`}\n\n${MIT}`)
    }
    const source = (typeof about.repository === 'string' ? about.repository : about.repository?.url) ?? about.homepage ?? `https://www.npmjs.com/package/${about.name}`
    parts.set(name, `${rule}\n${name}\nLicence: ${license ?? 'see the text'}\nSource: ${source.replace(/^git\+/, '')}\n\n${texts.join('\n\n')}\n`)
  }
  const names = [...parts.keys()].sort((a, b) => (a < b ? -1 : 1))
  const fonts = join(root, 'src/renderer/src/ui/assets/fonts')
  return [
    `THIRD-PARTY SOFTWARE NOTICES\n\nThis app includes the npm packages below (${names.length}), under the licences that follow, and the fonts at the end.\nThe build writes this file (vite.notices.ts).\n`,
    ...names.map((name) => parts.get(name)!),
    ...readdirSync(fonts).filter((name) => name.endsWith('.txt')).sort().map((name) => `${rule}\nFont: ${name.replace(/-(OFL|LICENSE)\.txt$/, '')}\n\n${textOf(join(fonts, name))}\n`),
  ].join('\n')
}

/** `into`: a file for the desktop app, beside the builds. Without it, it is one of the build's own files. */
export function notices(into?: string): Plugin {
  return {
    name: 'nexus:notices',
    generateBundle() {
      for (const id of this.getModuleIds()) {
        const path = packageOf(id)
        if (path) read.add(path)
      }
      const text = noticesOf([...read, ...ALWAYS, ...(into ? along : [])])
      if (into) {
        mkdirSync(dirname(resolve(root, into)), { recursive: true })
        writeFileSync(resolve(root, into), text)
      } else this.emitFile({ type: 'asset', fileName: 'THIRD_PARTY_NOTICES.txt', source: text })
    },
  }
}

/** For a worker's build: it is read before the page's own is written. */
export const noticesOfWorker = (): Plugin => ({
  name: 'nexus:notices-worker',
  generateBundle() {
    for (const id of this.getModuleIds()) {
      const path = packageOf(id)
      if (path) read.add(path)
    }
  },
})
