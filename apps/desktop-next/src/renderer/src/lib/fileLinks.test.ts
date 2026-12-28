import { expect, test } from 'vitest'
import { codeReference, fileLinks, fileReference, mentions } from './fileLinks'

test('a link names a file on the computer, with its line, or nothing', () => {
  expect(fileReference('src/a.ts')).toEqual({ path: 'src/a.ts', line: undefined })
  expect(fileReference('./src/a.ts#L12')).toEqual({ path: 'src/a.ts', line: 12 })
  expect(fileReference('main.rs:12:3')).toEqual({ path: 'main.rs', line: 12 })
  expect(fileReference('file:///tmp/my%20notes.md')).toEqual({ path: '/tmp/my notes.md', line: undefined })
  for (const no of ['https://example.com/a.ts', 'mailto:a@b.c', '#top', '//server/share', 'http://127.0.0.1:8765', '127.0.0.1:8765', 'a.ts?raw']) expect(fileReference(no), no).toBeUndefined()
})

test('code is not a link', () => {
  const text = 'See [login](src/auth/login.ts:4) and `[no](no.ts)`.\n\n```md\n[no](fenced.ts)\n```\n![shot](<out/a picture.png> "title")'
  expect(fileLinks(text).map(({ path }) => path)).toEqual(['src/auth/login.ts', 'out/a picture.png'])
})

test('a code span is a file only when it reads as a path', () => {
  expect(codeReference('src/a.ts:12')).toEqual({ path: 'src/a.ts', line: 12 })
  expect(codeReference('README.md')).toBeDefined()
  for (const no of ['self.files', 'foo.bar()', 'cargo test.rs', 'const a = b.ts', 'npm', 'v1.2']) expect(codeReference(no), no).toBeUndefined()
})

test('a file named with "@" is found in the person\'s words, and nothing else is', () => {
  const named = (text: string) => mentions(text).flatMap((part) => (typeof part === 'string' ? [] : [part.file.path]))
  expect(named('Look at @src/app.ts, then @"my notes.md".')).toEqual(['src/app.ts', 'my notes.md'])
  expect(named('(@./README.md)')).toEqual(['README.md'])
  for (const none of ['ask @ana about it', 'mail ana@acme.com', 'all of @src/auth/', 'npm i @scope/pack']) expect(named(none)).toEqual([])
  expect(mentions('See @a.ts now').map((part) => (typeof part === 'string' ? part : part.text)).join('')).toBe('See @a.ts now')
})
