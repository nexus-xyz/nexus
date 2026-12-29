import { expect, it } from 'vitest'
import type { FilmNote } from './notes'
import { noteText, where } from './notesText'

const note: FilmNote = {
  id: 'n1', composition: 'Launch', revision: '12345678', scene: 'Models', version: 3, from: 582, to: null, fps: 30,
  area: null, element: { text: 'Opus 5.6', selector: 'h1', source: { component: 'ModelRow', file: 'src/ui.tsx', line: 84, column: 1 } },
  text: 'make this bigger', state: 'waiting',
}

it('quotes the picked element and gives its precise address', () => {
  expect(noteText(note, '.nexus/video/notes/n1.png')).toBe([
    'On the video `Launch` at 0:19.4 (frame 582), scene "Models", version 3:',
    'Element: "Opus 5.6" in `ModelRow`, src/ui.tsx:84. Picture: .nexus/video/notes/n1.png',
    '',
    'make this bigger',
  ].join('\n'))
})

it('keeps text from the film short and on its own line without shortening the person’s words', () => {
  const text = 'keep\nthis'.repeat(100)
  const output = noteText({ ...note, text, composition: 'A`\nB', scene: '"\nscene', element: { ...note.element!, text: 'x'.repeat(600) } }, null)
  expect(output.split('\n')[0]).toContain('A′ B')
  expect(output.split('\n')[1]!.length).toBeLessThan(180)
  expect(output.endsWith('\n\n' + text)).toBe(true)
  expect(output).not.toContain('Picture:')
})

it('describes half-open stretches and an area without inventing a source', () => {
  const target = { ...note, from: 1799, to: 1803, element: null, area: { x: 0, y: 0.25, width: 0.4, height: 0.5 } }
  expect(where(target)).toBe('1:00.0–1:00.1 (frames 1799–1802)')
  expect(noteText(target, null)).toContain('Area: 0% from left, 25% from top, 40% × 50%.')
})
