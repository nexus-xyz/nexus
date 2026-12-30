// src/shared/nexus-kit/theme-rules is a copy of packages/kit/src/theme-rules: theme-rules/index.ts and every file it
// imports, unchanged. This fails when a file of the copy differs, is missing, or is left over. A change to the kit alone
// does not run desktop-next's tests, so the next desktop-next change finds the drift here.
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { expect, it } from 'vitest'

const app = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..')
const kit = join(app, '..', '..', 'packages', 'kit', 'src')
const copy = join(app, 'src', 'shared', 'nexus-kit')

const RESYNC = `Copy it again from the kit, in apps/desktop-next:
node -e "const fs=require('fs'),to='src/shared/nexus-kit/theme-rules';fs.rmSync(to,{recursive:true,force:true});fs.cpSync('../../packages/kit/src/theme-rules',to,{recursive:true,filter:(f)=>f.endsWith('.test.ts')===false})"`

it('the theme rules are a copy of packages/kit/src/theme-rules', () => {
  const files = new Set<string>()
  const add = (file: string) => {
    if (files.has(file)) return
    files.add(file)
    for (const [, path] of readFileSync(file, 'utf8').matchAll(/from "(\.[^"]+)"/g)) add(`${resolve(dirname(file), path!)}.ts`)
  }
  add(join(kit, 'theme-rules', 'index.ts'))

  const wrong: string[] = []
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

  expect(wrong, `src/shared/nexus-kit/theme-rules is not a copy of packages/kit/src/theme-rules.\n${RESYNC}\n`).toEqual([])
})
