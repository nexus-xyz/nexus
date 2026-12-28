import { describe, expect, it, vi } from 'vitest'
import { contextItems } from './context-menu'

vi.mock('electron', () => ({ app: {}, clipboard: {}, Menu: {}, net: {}, protocol: {}, session: {}, shell: {} }))

const does = { open: vi.fn(), copy: vi.fn(), replace: vi.fn(), learn: vi.fn() }
const at = { linkURL: '', isEditable: false, selectionText: '', misspelledWord: '', dictionarySuggestions: [], editFlags: { canCut: false, canCopy: false, canPaste: true } as never }
const words = (params: object) => contextItems({ ...at, ...params }, does).map((item) => item.label ?? item.role ?? '—')

describe('the right-click menu', () => {
  it('offers what the place allows, and nothing on plain ground', () => {
    expect(words({})).toEqual([])
    expect(words({ linkURL: 'https://example.com/a' })).toEqual(['Open link', 'Copy link'])
    expect(words({ linkURL: 'app://nexus/index.html#/session/x' })).toEqual([])
    expect(words({ selectionText: 'some words' })).toEqual(['copy'])
    expect(words({ isEditable: true, misspelledWord: 'teh', dictionarySuggestions: ['the'] })).toEqual(['the', 'Add to dictionary', '—', 'cut', 'copy', 'paste', 'selectAll'])
  })
})
