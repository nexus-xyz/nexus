import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, test } from 'vitest'
import { Playback } from '@/models/film/playback'
import type { OpenFilm } from '@/models/film/store'
import { Timeline } from './Timeline'

const composition = { id: 'Film', width: 1920, height: 1080, duration: 540, fps: 30 }
const film: OpenFilm = {
  session: 'preview',
  none: null,
  projects: [],
  project: null,
  compositions: [composition],
  open: composition,
  revision: 'current',
  building: false,
  problem: null,
  timeline: {
    source: 'file',
    scenes: [],
    sounds: [
      { id: 'music', name: 'Music cue', track: 'music', from: 0, to: 120, volume: 1 },
      { id: 'voice', name: 'Voice cue', track: 'voice', from: 60, to: 120, volume: 1 },
      { id: 'effects', name: 'Sound effect', track: 'effects', from: 120, to: 150, volume: 1 },
    ],
  },
  versions: [],
  showing: null,
  exporting: null,
  noExport: null,
}

test('waiting and earlier notes have visible, named controls', () => {
  const note = { id: 'a', revision: 'older', composition: film.open.id, from: 180, to: null, state: 'waiting' as const, area: null, element: null, text: 'Hold this title' }
  const playback = new Playback(film.revision, film.open)
  const html = renderToStaticMarkup(createElement(Timeline, { film, playback, ref: null, notes: [note] }))
  expect(html).toContain('1 note waiting')
  expect(html).toContain('Waiting note at 0:06.0. Hold this title')
  expect(html).toContain('Earlier version')
})

test('all sound tracks, position and selection remain available in a narrow timeline', () => {
  const playback = new Playback(film.revision, film.open)
  playback.range({ from: 180, to: 192 })
  const html = renderToStaticMarkup(createElement(Timeline, { film, playback, ref: null, notes: [] }))
  for (const label of ['Music', 'Voice', 'Effects', 'Position']) expect(html).toContain('aria-label="' + label + '"')
  expect(html).toContain('role="slider"')
  expect(html).toContain('aria-valuetext="0:00.0 of 0:18.0"')
  expect(html).toContain('0:06.0 to 0:06.4')
  expect(html).toContain('Clear selection')
})
