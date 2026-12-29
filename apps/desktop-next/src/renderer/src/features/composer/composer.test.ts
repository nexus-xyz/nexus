import { describe, expect, it } from 'vitest'
import { cloudRefusal, cloudStop, MAX_FILE, refusal } from './files'
import { ownCommand } from './commands'
import { mentionable, ownerAndName } from './projectFiles'
import { complete, foldersOf, recall, wordAt } from './words'

describe('the word at the caret', () => {
  it('is a command only at the start', () => {
    expect(wordAt('/com', 4)).toMatchObject({ kind: '/', query: 'com' })
    expect(wordAt('see /com', 8)).toBeUndefined()
  })
  it('is a mention after a space, and completes with a space', () => {
    const word = wordAt('look at @src/lo please', 15)!
    expect(word).toMatchObject({ kind: '@', query: 'src/lo' })
    expect(complete('look at @src/lo please', word, '@src/login.ts')).toEqual({ text: 'look at @src/login.ts please', caret: 22 })
    expect(wordAt('a@b.com', 7)).toBeUndefined()
  })
})

it("offers a project's files where the new session finds them", () => {
  const matches = [
    { path: 'backend/src/main.rs', cloudPath: 'api/src/main.rs', tracked: true },
    { path: 'web/src/draft.ts', cloudPath: 'web/src/draft.ts' },
    { path: 'notes.md' },
  ]
  expect(mentionable(matches, false)).toEqual(['backend/src/main.rs', 'web/src/draft.ts', 'notes.md'])
  // A cloud machine clones what git tracks, into the repository's own folder.
  expect(mentionable(matches, true)).toEqual(['api/src/main.rs'])
  expect(ownerAndName(['github.com/acme/web', 'gitlab.com/acme/api'])).toEqual(['acme/web'])
})

it('offers the folders on the way, and goes into one', () => {
  expect(foldersOf(['src/auth/login.ts', 'src/app.ts', 'docs/auth.md'], 'au')).toEqual(['src/auth/'])
  expect(foldersOf(['src/auth/login.ts', 'src/app.ts'], 'src')).toEqual(['src/', 'src/auth/'])
  expect(complete('look at @sr', wordAt('look at @sr', 11)!, '@src/', false)).toEqual({ text: 'look at @src/', caret: 13 })
})

it('reads a command of its own, and leaves a sentence that starts like one', () => {
  expect(ownCommand('/clear')).toEqual({ name: 'clear', words: '' })
  expect(ownCommand('/rename The oven ')).toEqual({ name: 'rename', words: 'The oven' })
  expect(ownCommand('/btw is it hot?')).toEqual({ name: 'side', words: 'is it hot?' })
  expect(ownCommand('/model of the oven')).toBeUndefined()
  expect(ownCommand('/release-notes')).toBeUndefined()
})

it('walks the history and comes back to what was typed', () => {
  const up = recall(['one', 'two'], { at: -1, own: '' }, 'draft', true)!
  expect(up.text).toBe('two')
  const older = recall(['one', 'two'], up.recall, up.text, true)!
  expect(older.text).toBe('one')
  expect(recall(['one', 'two'], older.recall, older.text, true)).toBeUndefined()
  const down = recall(['one', 'two'], up.recall, 'two', false)!
  expect(down.text).toBe('draft')
})

it('refuses files over the limits, in words', () => {
  expect(refusal({ name: 'a.zip', size: MAX_FILE + 1 }, [])).toBe('a.zip is over 100 MB.')
  expect(refusal({ name: 'a', size: 1 }, Array.from({ length: 10 }, () => ({ size: 1 })))).toContain('up to 10')
  expect(refusal({ name: 'a', size: 1 }, [])).toBeUndefined()
})

it('says at each file why a cloud session cannot take it', () => {
  const file = (name: string, type = '', size = 100) => ({ name, type, size })
  expect(cloudRefusal(file('plan.pdf', 'application/pdf'))).toBe("PDFs don't work in cloud sessions yet")
  // Some systems give no type.
  expect(cloudRefusal(file('Plan.PDF'))).toBe("PDFs don't work in cloud sessions yet")
  expect(cloudRefusal(file('a.zip', 'application/zip'))).toMatch('This kind of file')
  expect(cloudRefusal(file('logo.svg', 'image/svg+xml'))).toMatch('This kind of file')
  expect(cloudRefusal(file('a.csv', 'text/csv', 6 * 1024 * 1024))).toMatch('Over 5 MB')
  for (const good of [file('a.csv', 'text/csv'), file('notes.md'), file('book.xlsx'), file('a.png', 'image/png')]) expect(cloudRefusal(good)).toBeUndefined()
})

it('holds a message to a cloud session until its files can go', () => {
  const picture = { name: 'a.png', type: 'image/png', size: 100 }
  const table = { name: 'a.csv', type: 'text/csv', size: 100 }
  const pdf = { name: 'a.pdf', type: 'application/pdf', size: 100 }
  expect(cloudStop([...Array(8).fill(picture), table])).toBeUndefined()
  expect(cloudStop(Array(9).fill(picture))).toMatch('up to 8 images')
  expect(cloudStop(Array(9).fill(table))).toMatch('up to 8 files')
  expect(cloudStop(Array(5).fill({ ...picture, size: 4.5 * 1024 * 1024 }))).toMatch('over 20 MB')
  expect(cloudStop([pdf])).toBe('Remove the file to send your message.')
  expect(cloudStop([pdf, table])).toBe('Remove the file marked in red to send your message.')
  expect(cloudStop([pdf, table, pdf])).toBe('Remove the files marked in red to send your message.')
  expect(cloudStop([])).toBeUndefined()
})
