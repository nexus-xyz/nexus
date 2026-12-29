import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import type { FilmNote } from '@/models/film/notes'
import { noteText } from '@/models/film/notesText'
import { VideoNotes } from './VideoNotes'

const one: FilmNote = {
  id: 'one', composition: 'Example', revision: 'abcd1234', from: 180, to: null, fps: 30,
  area: null, element: null, text: 'Hold this title…', state: 'waiting',
}
const sent: FilmNote = { ...one, id: 'sent', text: 'Already sent', state: 'sent' }
const done: FilmNote = { ...one, id: 'done', text: 'Finished', state: 'done' }

function draw(...notes: FilmNote[]) {
  return renderToStaticMarkup(createElement(VideoNotes, { session: 'session', notes })).replace(/<[^>]*>/g, '')
}

it('explains how to send only the waiting notes and keeps frame numbers in the agent message', () => {
  const two = { ...one, id: 'two', from: 210, to: 240, text: 'Fade out' }
  expect(draw(sent, one, done, two)).toBe('2 video notes. Send your message to include them.0:06.0: Hold this title…0:07.0–0:08.0: Fade out')
  expect(noteText(one, null)).toContain('0:06.0 (frame 180)')
  expect(noteText(two, null)).toContain('0:07.0–0:08.0 (frames 210–239)')
})

it('uses the singular for one waiting note and hides the instructions after sending', () => {
  expect(draw(one, sent)).toContain('1 video note. Send your message to include it.')
  expect(draw(sent, done)).toBe('')
})
