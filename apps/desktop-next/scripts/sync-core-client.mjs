// Copies what this app shares with the rest of this repository, unchanged:
// - the core protocol's TypeScript client, its session store and session view model → src/shared/nexus-kit
// - the rules for colour themes                                                  → src/shared/nexus-kit/theme-rules
// - the fixtures that src/shared/view-models must pass                          → src/shared/view-models/fixtures
// They come from this checkout, or from the one that NEXUS_REPO names. The commit it is at is also the one that the
// engine is then built from, so sync from a commit that is on main.
import { execFileSync } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const app = dirname(dirname(fileURLToPath(import.meta.url)))
const root = process.env.NEXUS_REPO ?? join(app, '..', '..')
const kit = join(root, 'packages', 'kit', 'src')
if (!existsSync(join(kit, 'protocol', 'session.ts'))) throw new Error(`no core client in ${root}; set NEXUS_REPO`)

/** The entry files, and every file they import. */
const files = new Set()
const add = (file) => {
  if (files.has(file)) return
  files.add(file)
  for (const [, path] of readFileSync(file, 'utf8').matchAll(/from "(\.[^"]+)"/g)) add(`${resolve(dirname(file), path)}.ts`)
}
for (const entry of ['client', 'session-store', 'session', 'limit', 'waiting', 'tool-words', 'steps']) add(join(kit, 'protocol', `${entry}.ts`))
for (const name of readdirSync(join(kit, 'theme-rules'))) if (!name.endsWith('.test.ts')) add(join(kit, 'theme-rules', name))

const to = join(app, 'src', 'shared', 'nexus-kit')
rmSync(to, { recursive: true, force: true })
for (const file of files) {
  const copy = join(to, relative(kit, file))
  mkdirSync(dirname(copy), { recursive: true })
  cpSync(file, copy)
}
cpSync(join(root, 'LICENSE'), join(to, 'LICENSE'))

const fixtures = join(app, 'src', 'shared', 'view-models', 'fixtures')
rmSync(fixtures, { recursive: true, force: true })
cpSync(join(root, 'crates', 'nexus-view-models', 'fixtures'), fixtures, { recursive: true })
cpSync(join(root, 'crates', 'nexus-session-types', 'fixtures', 'reply-reveal.json'), join(fixtures, 'reply-reveal.json'))

const commit = execFileSync('git', ['-C', root, 'rev-parse', 'HEAD'], { encoding: 'utf8' }).trim()
const note = `in https://github.com/nexus-xyz/nexus at ${commit}.\nDo not change it here. Run \`npm run core:sync\`.\n`
writeFileSync(join(to, 'README.md'), `# The core protocol's TypeScript client\n\nA copy of \`packages/kit/src\` ${note}`)
writeFileSync(join(fixtures, 'SOURCE.md'), `A copy of \`crates/nexus-view-models/fixtures\` ${note}`)
console.log(`copied ${files.size} files and the fixtures at ${commit}`)
