import { describe, expect, it } from 'vitest'
import { baseName, linkTitle, type MentionToken, mentionTokens, pathMention, sessionMention } from './mentionTokens'

const named = (text: string) => mentionTokens(text).flatMap((one) => (one.kind === 'text' ? [] : [one.kind === 'session' ? `session ${one.id} ${one.title}` : `${one.kind} ${one.path}`]))

describe('the mentions of a message', () => {
  it('finds sessions, files and folders, and gives the whole text back', () => {
    const text = 'Compare [Add a dark theme](session:cs_dark) with @src/auth/login.ts, then @"my notes.md" and (@./docs/).'
    expect(named(text)).toEqual(['session cs_dark Add a dark theme', 'file src/auth/login.ts', 'file my notes.md', 'folder docs/'])
    expect(mentionTokens(text).map((one: MentionToken) => one.text).join('')).toBe(text)
  })

  it('leaves people, packages, addresses, other links and code alone', () => {
    for (const none of ['ask @ana about it', 'mail ana@acme.com', 'npm i @scope/pack', 'see [the docs](https://example.com)', 'run `[x](session:cs_1) @a.ts`', 'a lone @/', 'not@a.ts']) expect(named(none), none).toEqual([])
  })

  it('keeps a full stop after a path out of it', () => {
    expect(named('Look at @a.ts.')).toEqual(['file a.ts'])
  })

  it('reads a link with an empty title as a session still', () => {
    expect(named('[ ](session:cs_1)')).toEqual(['session cs_1 session'])
  })
})

describe('what the composer writes', () => {
  it('makes a title that a link can carry', () => {
    expect(linkTitle('Fix [auth] (again)\\ now')).toBe('Fix auth again now')
    expect(linkTitle('  \n ')).toBe('session')
    const long = linkTitle('a'.repeat(80))
    expect([...long]).toHaveLength(60)
    expect(long.endsWith('…')).toBe(true)
  })

  it('reads back what it wrote', () => {
    expect(named(`${sessionMention('cs_2', 'Ship [it]')} and ${pathMention('my notes/a b.md')}`)).toEqual(['session cs_2 Ship it', 'file my notes/a b.md'])
  })
})

it('names a path by its last part', () => {
  expect(baseName('src/auth/login.ts')).toBe('login.ts')
  expect(baseName('src/auth/')).toBe('auth/')
})
