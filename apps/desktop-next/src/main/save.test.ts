import { mkdtemp, readdir, readFile } from 'node:fs/promises'
import { readFileSync, readdirSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { pickSave, saveFile, saveName, saveText } from './save'

describe('saving a file', () => {
  it('writes the text where the person says, and nothing when they close the dialog', async () => {
    const folder = await mkdtemp(join(tmpdir(), 'nexus-save-'))
    expect(await saveText({ name: 'fix.md', text: '# Hi' }, folder, async () => ({ canceled: true }))).toBe(false)
    expect(await readdir(folder)).toEqual([])
    expect(await saveText({ name: 'fix.md', text: '# Hi' }, folder, async ({ defaultPath }) => ({ canceled: false, filePath: defaultPath }))).toBe(true)
    expect(await readFile(join(folder, 'fix.md'), 'utf8')).toBe('# Hi')
  })

  it('says where to write a file, and writes nothing itself', async () => {
    const folder = await mkdtemp(join(tmpdir(), 'nexus-save-'))
    expect(await pickSave({ name: '../notes.md' }, folder, async () => ({ canceled: true }))).toBe(null)
    expect(await pickSave({ name: '../notes.md' }, folder, async ({ defaultPath, properties }) => ({ canceled: !properties?.includes('showOverwriteConfirmation'), filePath: defaultPath }))).toBe(join(folder, 'notes.md'))
    expect(await readdir(folder)).toEqual([])
  })

  it('offers only a plain name of a text file', () => {
    expect(saveName('../../.bashrc')).toBe('bashrc.txt')
    expect(saveName('C:\\x\\run.exe')).toBe('run.exe.txt')
    expect(saveName('notes.md')).toBe('notes.md')
    expect(saveName(7)).toBe('nexus.txt')
  })

  it('saves a posted file under its own plain name', async () => {
    const folder = await mkdtemp(join(tmpdir(), 'nexus-save-'))
    const data = Buffer.from([0, 1, 2]).toString('base64')
    expect(await saveFile({ name: '../../.trace\u202egz.log', data }, folder, async ({ defaultPath }) => ({ canceled: false, filePath: defaultPath }))).toBe(true)
    expect([...(await readFile(join(folder, 'tracegz.log')))]).toEqual([0, 1, 2])
  })

  // The desktop app cancels every download of its own pages, so a link with `download` does nothing there.
  it('is the only way the page saves a file', () => {
    const root = join(__dirname, '../renderer/src')
    const bad = readdirSync(root, { recursive: true, encoding: 'utf8' })
      .filter((file) => /\.tsx?$/.test(file) && !file.startsWith(join('services', 'platform')))
      .filter((file) => /\.download\s*=|<a[^>]*\sdownload[=\s>]/.test(readFileSync(join(root, file), 'utf8')))
    expect(bad).toEqual([])
  })
})
