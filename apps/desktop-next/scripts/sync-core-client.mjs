// Copies what this app shares with the rest of this repository, unchanged:
// - the core protocol's TypeScript client, its session store and session view model → src/shared/nexus-kit
// - the colour theme and layout rules (packages/kit/src/theme-rules)              → src/shared/nexus-kit/theme-rules
// - the fixtures that src/shared/view-models must pass                          → src/shared/view-models/fixtures
// They come from this checkout, or from the one that NEXUS_REPO names. The commit it is at is also the one that the
// engine is then built from, so sync from a commit that is on main.
//
// `node scripts/sync-core-client.mjs theme-rules` copies only the theme rules. The engine has no part in them, so its
// commit stays.
import { execFileSync } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const app = dirname(dirname(fileURLToPath(import.meta.url)))
const root = process.env.NEXUS_REPO ?? join(app, '..', '..')
const kit = join(root, 'packages', 'kit', 'src')
if (!existsSync(join(kit, 'protocol', 'session.ts'))) throw new Error(`no core client in ${root}; set NEXUS_REPO`)

/** The entry files, and every file they import. A `.js` one (generated, such as the theme rules' glue) comes with its `.d.ts`. */
const files = new Set()
const add = (file) => {
  if (files.has(file)) return
  files.add(file)
  if (file.endsWith('.js')) return void (existsSync(file.replace(/\.js$/, '.d.ts')) && files.add(file.replace(/\.js$/, '.d.ts')))
  for (const [, path] of readFileSync(file, 'utf8').matchAll(/from "(\.[^"]+)"/g)) add(path.endsWith('.js') ? resolve(dirname(file), path) : `${resolve(dirname(file), path)}.ts`)
}
const onlyRules = process.argv[2] === 'theme-rules'
if (!onlyRules) for (const entry of ['client', 'session-store', 'session', 'limit', 'waiting', 'tool-words', 'steps']) add(join(kit, 'protocol', `${entry}.ts`))
add(join(kit, 'theme-rules', 'index.ts'))

const to = join(app, 'src', 'shared', 'nexus-kit')
rmSync(onlyRules ? join(to, 'theme-rules') : to, { recursive: true, force: true })
for (const file of files) {
  const copy = join(to, relative(kit, file))
  mkdirSync(dirname(copy), { recursive: true })
  cpSync(file, copy)
}
if (onlyRules) {
  console.log(`copied the theme rules (${files.size} files)`)
  process.exit(0)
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
