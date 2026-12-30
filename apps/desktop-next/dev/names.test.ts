import { execFileSync } from 'node:child_process'
import { join } from 'node:path'
import { expect, it } from 'vitest'

// A Mac and Windows take `Chat.tsx` and `chat.ts` for one name, and `./Chat` then finds the wrong file: the app did not
// build there, and Linux said nothing.
it('has no two files in one folder whose names differ only by capital letters', () => {
  const seen = new Map<string, string>()
  const same: string[] = []
  for (const file of execFileSync('git', ['ls-files', '--cached', '--others', '--exclude-standard'], { cwd: join(import.meta.dirname, '..'), encoding: 'utf8' }).split('\n').filter(Boolean)) {
    const name = file.replace(/\.[^./]+$/, '')
    const other = seen.get(name.toLowerCase())
    if (other && other !== name) same.push(`${other} and ${name}`)
    seen.set(name.toLowerCase(), name)
  }
  expect(same).toEqual([])
})
