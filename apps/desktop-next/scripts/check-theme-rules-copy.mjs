// Fails when src/shared/nexus-kit/theme-rules is not what `npm run core:sync` would copy from packages/kit/src/theme-rules
// in this checkout: a file that differs, is missing, or is left over. It only reads; run `npm run core:sync` to fix it.
// It walks the imports the way scripts/sync-core-client.mjs does.
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const app = dirname(dirname(fileURLToPath(import.meta.url)))
const kit = join(app, '..', '..', 'packages', 'kit', 'src')
const copy = join(app, 'src', 'shared', 'nexus-kit')

const files = new Set()
const add = (file) => {
  if (files.has(file)) return
  files.add(file)
  for (const [, path] of readFileSync(file, 'utf8').matchAll(/from "(\.[^"]+)"/g)) add(`${resolve(dirname(file), path)}.ts`)
}
add(join(kit, 'theme-rules', 'index.ts'))

const wrong = []
for (const file of files) {
  const name = relative(kit, file)
  const there = join(copy, name)
  if (!existsSync(there)) wrong.push(`missing: ${name}`)
  else if (!readFileSync(there).equals(readFileSync(file))) wrong.push(`differs: ${name}`)
}
const expected = new Set([...files].map((file) => relative(kit, file)))
for (const name of readdirSync(join(copy, 'theme-rules'))) {
  if (!expected.has(join('theme-rules', name))) wrong.push(`left over: ${join('theme-rules', name)}`)
}

if (wrong.length) {
  console.error(`src/shared/nexus-kit/theme-rules is not a copy of packages/kit/src/theme-rules. Run \`npm run core:sync\`.\n${wrong.join('\n')}`)
  process.exit(1)
}
console.log(`the theme rules' ${files.size} files match packages/kit/src/theme-rules`)
