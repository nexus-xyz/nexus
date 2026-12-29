import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, test } from 'vitest'
import { Playback } from '@/models/film/playback'
import { isOpen } from '@/models/film/store'
import { sampleFilm } from '@/services/platform/filmSample'
import { Empty } from './Empty'
import { Stage } from './Stage'
import { Timeline } from './Timeline'
import { Status, Toolbar } from './Toolbar'

function screen(shot: string) {
  const state = sampleFilm('preview', shot)
  const content = isOpen(state) ? createElement(Stage, { film: state }) : createElement(Empty, { state })
  return renderToStaticMarkup(createElement('div', null, createElement(Toolbar, { state }), createElement(Status, { state }), content))
}

test('consent explains local execution and unavailable projects offer no execution or export', () => {
  const ask = screen('ask')
  expect(ask).toContain('file and network access')
  expect(ask).toContain('Play the films in “Films”?')
  expect(ask).toContain('Playing a film runs this project&#x27;s code on this computer.')
  for (const shot of ['cloud', 'untrusted', 'no-project', 'no-film', 'missing', 'unsupported', 'loading']) {
    const html = screen(shot)
    expect(html).not.toContain('file and network access')
    expect(html).not.toContain('Export MP4')
    expect(html).not.toContain('video-stage')
  }
  expect(screen('missing')).toContain('@remotion/cli')
  expect(screen('unsupported')).toContain('webpack')
})

test('a failed edit leaves the stage mounted and offers recovery', () => {
  for (const shot of ['build-error', 'run-error']) {
    const html = screen(shot)
    expect(html).toContain('role="alert"')
    expect(html).toContain('video-stage')
    expect(html).toContain('Reload')
  }
  expect(screen('build-error')).toContain('src/Orbit.tsx:42:8')
})

test('only the current cut offers export and only an active job can be cancelled', () => {
  expect(screen('version')).not.toContain('Export MP4')
  expect(screen('paused')).toContain('Export MP4')
  expect(screen('exporting')).toContain('Cancel export')
  expect(screen('export-done')).toContain('out/Orbit.mp4')
  expect(screen('export-failed')).not.toContain('Cancel export')
  expect(screen('export-failed')).toContain('Free up space')
})

test('errors explain the old picture and offer to draft a fix before export', () => {
  for (const shot of ['build-error', 'run-error']) {
    const html = screen(shot)
    expect(html).toContain('Ask the agent to fix it')
    expect(html).toContain('Showing the last version that worked.')
    expect(html).toContain('Fix the error to export')
  }
})

test('blocked projects offer the relevant next step', () => {
  expect(screen('untrusted')).toContain('Trust this folder…')
  for (const shot of ['no-project', 'no-film']) expect(screen(shot)).toContain('Ask the agent to make a film')
  expect(screen('no-film')).toContain('This Remotion project has no films yet.')
  expect(screen('missing')).toContain('This project needs these packages: remotion, @remotion/cli.')
  expect(screen('missing')).toContain('Ask the agent to install them')
  expect(screen('unsupported')).toContain('Ask the agent about it')
})

test('waiting and earlier notes have visible, named controls', () => {
  const film = sampleFilm('preview', 'paused')
  if (!isOpen(film)) throw new Error('Expected an open film')
  const note = { id: 'a', revision: 'older', composition: film.open.id, from: 180, to: null, state: 'waiting' as const, area: null, element: null, text: 'Hold this title' }
  const playback = new Playback(film.revision, film.open)
  const html = renderToStaticMarkup(createElement(Timeline, { film, playback, ref: null, notes: [note] }))
  expect(html).toContain('1 note waiting')
  expect(html).toContain('Waiting note at 0:06.0. Hold this title')
  expect(html).toContain('Earlier version')
})

test('a preview explains how to return and only a restorable version offers restore', () => {
  expect(screen('version')).toContain('Viewing Version 2. Your files are unchanged.')
  expect(screen('version')).toContain('Back to current')
  expect(screen('version')).not.toContain('Restore version…')
  expect(screen('restore')).toContain('Restore version…')
})

test('all sound tracks, position and selection remain available in a narrow timeline', () => {
  const film = sampleFilm('preview', 'paused')
  if (!isOpen(film)) throw new Error('Expected an open film')
  const playback = new Playback(film.revision, film.open)
  playback.range({ from: 180, to: 192 })
  const html = renderToStaticMarkup(createElement(Timeline, { film, playback, ref: null, notes: [] }))
  for (const label of ['Music', 'Voice', 'Effects', 'Position']) expect(html).toContain('aria-label="' + label + '"')
  expect(html).toContain('role="slider"')
  expect(html).toContain('aria-valuetext="0:00.0 of 0:18.0"')
  expect(html).toContain('0:06.0 to 0:06.4')
  expect(html).toContain('Clear selection')
})

test('export reports progress once and gives both outcomes an action and dismissal', () => {
  const html = screen('exporting')
  expect(html).toContain('role="progressbar"')
  expect(html).toContain('aria-valuenow="42"')
  expect(html).not.toContain('role="status"')
  expect(screen('export-done')).toContain('Show in folder')
  expect(screen('export-failed')).toContain('Try again')
  for (const state of ['export-done', 'export-failed']) expect(screen(state)).toContain('Dismiss')
})

test('a failed first build gives a single explanation', () => {
  const state = { ...sampleFilm('preview', 'build-error'), open: null, revision: null }
  expect(renderToStaticMarkup(createElement(Empty, { state }))).toBe('')
})

test('the sample notice shows the affected file alongside the running stage', () => {
  expect(screen('notice')).toContain('src/Orbit.tsx')
  expect(screen('notice')).toContain('video-stage')
  expect(screen('paused')).not.toContain('Dismiss notice')
})
