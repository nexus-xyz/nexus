import { expect, test } from 'vitest'
import { editorFor, isAway, quotable } from './editors'

test('the first installed editor in the list opens the folder', () => {
  const has = (...files: string[]) => (file: string) => files.includes(file)
  expect(editorFor('/w', 'linux', '/usr/bin:/opt/bin', has('/usr/bin/zed', '/opt/bin/code'))).toEqual({ command: '/opt/bin/code', args: ['/w'] })
  expect(editorFor('/w', 'darwin', '', has('/Applications/Zed.app'))).toEqual({ command: 'open', args: ['-a', 'Zed', '/w'] })
  expect(editorFor('/w', 'linux', '/usr/bin', has())).toBeUndefined()
})

test('a path that a Windows shell would read stays out of it', () => {
  expect(quotable('C:\\Users\\Ana Maria\\work (1)\\a.ts')).toBe(true)
  for (const path of ['C:\\a" & calc & "', 'C:\\%USERNAME%', 'C:\\a\nb']) expect(quotable(path), path).toBe(false)
})

test('a path on another computer is not opened; a folder of WSL is here', () => {
  for (const path of ['\\\\evil.example\\share\\a.pdf', '//evil.example/share/a.pdf', '\\/evil.example\\a.pdf', '\\\\?\\UNC\\evil.example\\a.pdf', '\\\\wsl.localhost.evil.example\\a.pdf']) expect(isAway(path), path).toBe(true)
  for (const path of ['C:\\work\\a.pdf', '/work/a.pdf', '\\\\wsl$\\Ubuntu\\home\\a.pdf', '\\\\wsl.localhost\\Ubuntu\\home\\a.pdf']) expect(isAway(path), path).toBe(false)
})
