import { describe, expect, test } from 'vitest'
import { cleanPrompt, isNexusLink, MAX_LINK, MAX_PROMPT, readLink, repoOf, showHidden } from './links'

// The cases of the Rust tests in crates/nexus-desktop-core/src/{links,prompt_link,install_link}.rs.

test('keeps only its own links of a reasonable size', () => {
  expect(isNexusLink('nexus://new?prompt=Fix%20the%20build')).toBe(true)
  expect(isNexusLink('NEXUS://new')).toBe(true)
  for (const text of ['https://nexus.xyz/new?prompt=x', 'nexusx://new', 'new?prompt=x', `nexus://new?prompt=${'a'.repeat(MAX_LINK)}`]) expect(isNexusLink(text)).toBe(false)
})

test('reads a new link', () => {
  expect(readLink('nexus://new?prompt=Fix%20the%20build&repo=Acme/nexus&agent=codex&model=gpt-5.5')).toEqual({ kind: 'new', prompt: 'Fix the build', repo: 'github.com/acme/nexus', agent: 'codex', model: 'gpt-5.5', notes: [] })
  expect(readLink('nexus:///new?prompt=a').kind).toBe('new')
  expect(readLink('nexus://new?prompt=a+b%2Bc')).toMatchObject({ prompt: 'a b+c' })
})

test('says what it did not use', () => {
  const link = readLink('nexus://new?prompt=do%E2%80%8Bthis&repo=/etc&agent=rm&model=%20-x')
  expect(link).toMatchObject({ kind: 'new', prompt: 'dothis', repo: null, agent: null, model: null })
  expect(link.kind === 'new' && link.notes).toHaveLength(4)
})

test('refuses every other address', () => {
  for (const link of ['nexus://a/key', 'nexus://new/more', 'nexus://user@new', 'nexus://settings/agents?install=codex', 'nexus://settings/agents#x', 'nexus://open?path=/settings', 'nexus://open/session', 'nexus://user@settings/agents', 'nexus://settings/%61gents', 'nexus://settings', 'nexus://install/maya', 'nexus://install/maya/a/b', 'nexus://install/%2e%2e/x', 'nexus:javascript:alert(1)', 'nexus://'])
    expect(readLink(link).kind, link).toBe('refused')
  expect(readLink('NEXUS://settings/agents')).toEqual({ kind: 'agents' })
  expect(readLink('nexus://open')).toEqual({ kind: 'open' })
})

test('reads an item to install, and who shared it', () => {
  expect(readLink('nexus://install/maya/review-kit?ref=Sam')).toEqual({ kind: 'install', handle: 'maya', item: 'review-kit', referrer: 'sam' })
  expect(readLink('nexus://install/maya/review-kit?ref=a%20b')).toMatchObject({ kind: 'install', referrer: null })
})

describe('prompts', () => {
  test('lose hidden characters, and keep emoji', () => {
    expect(cleanPrompt('do\u200Bthis \u{1F469}\u200D\u{1F4BB}')).toEqual({ text: 'dothis \u{1F469}\u200D\u{1F4BB}', hidden: true, cut: false })
    expect(cleanPrompt('a\r\nb\u2028c\td')).toEqual({ text: 'a\nb\nc\td', hidden: false, cut: false })
    expect(cleanPrompt('x\u{E0041}\u202Ey').text).toBe('xy')
  })
  test('have a longest size', () => {
    const { text, cut } = cleanPrompt('😀'.repeat(MAX_PROMPT + 1))
    expect([...text]).toHaveLength(MAX_PROMPT)
    expect(cut).toBe(true)
  })
})

test('reads repositories however they are written', () => {
  for (const text of ['git@github.com:o/n.git', 'https://github.com/o/n/pull/7', 'o/n', 'https://www.github.com/O/N']) expect(repoOf(text), text).toBe('github.com/o/n')
  expect(repoOf('gitlab.com/g/s/n')).toBe('gitlab.com/g/s/n')
  for (const text of ['/home/me/repo', 'name', '../a/b', 'file:///a/b', 'o/..']) expect(repoOf(text), text).toBeNull()
})

// The cases of the desktop app (crates/nexus-session-types/src/hidden_chars.rs).
test.each([
  ['rm \u202Etxt.sh', 'rm ⟨U+202E⟩txt.sh'],
  ['a\u200Bb\u0007c\u{E0041}d\uE000', 'a⟨U+200B⟩b⟨U+0007⟩c⟨U+E0041⟩d⟨U+E000⟩'],
  ['a\u2028b\u2065c\uFFF0d\u{1D173}e\u{E0200}', 'a⟨U+2028⟩b⟨U+2065⟩c⟨U+FFF0⟩d⟨U+1D173⟩e⟨U+E0200⟩'],
  // A return moves the line's start, so it can cover what came before.
  ['one\rtwo\r\n', 'one⟨U+000D⟩two\n'],
  ['a\u200Db', 'a⟨U+200D⟩b'],
  ['\tone\ntwo é 漢', '\tone\ntwo é 漢'],
  ['👩\u200D💻 ❤\uFE0F\u200D🔥 👩🏽\u200D💻', '👩\u200D💻 ❤\uFE0F\u200D🔥 👩🏽\u200D💻'],
])('writes hidden characters out, and leaves what shows: %j', (text, shown) => expect(showHidden(text)).toBe(shown))
