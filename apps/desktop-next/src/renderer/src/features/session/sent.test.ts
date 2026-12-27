import { describe, expect, it } from 'vitest'
import { splitSent } from './sent'

const NOTE = "Attached files (on this session's computer):"

describe('splitSent', () => {
  it('takes the note off the words', () => {
    expect(splitSent(`Read it\n\n${NOTE}\n- "a \\"b\\".pdf": "/tmp/x/1-a.pdf"`)).toEqual({ text: 'Read it', files: [{ name: 'a "b".pdf', path: '/tmp/x/1-a.pdf' }] })
  })
  it('keeps words that only look like it', () => {
    for (const text of [`Why does it say ${NOTE}`, `${NOTE}\n- not a file`, `x\n\n${NOTE}`]) expect(splitSent(text)).toEqual({ text, files: [] })
  })
})
