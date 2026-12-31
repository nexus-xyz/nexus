import { describe, expect, it } from 'vitest'
import { isComposition, isFromPage, isScene, MOST_ITEMS } from '../../shared/film/messages'
import { MOST_TEXT, readHtmlFilm } from './html'

const film = (body: string, root = 'data-width="1280" data-height="720" data-duration="6"') =>
  `<!doctype html><div id="root" data-composition-id="proof" ${root}>${body}</div>`
function read(source: string) {
  const result = readHtmlFilm(source)
  if ('problem' in result) throw Error(result.problem.text)
  return result
}
const problem = (source: string) => (readHtmlFilm(source) as { problem: { text: string; line: number } }).problem
const spans = (body: string) => read(film(body)).clips.map(({ id, from, to }) => [id, from, to])

describe('an HTML film', () => {
  it('gives the clips and sounds with their frames and layers', () => {
    const found = read(film(`
      <h1 id="title" data-start="0" data-duration="3" data-track-index="0">Hello</h1>
      <div id="shape" data-start="1" data-duration="5" data-track-index="1"></div>
      <img id="picture" data-start="3" data-duration="3" data-track-index="0" src="logo.png">
      <audio id="beep" data-start="2" data-duration="1" data-track-index="2" data-volume="0.5" src="beep.wav"></audio>
      <script>document.body.innerHTML = '<p data-start="1" data-duration="1">'</script>`))
    expect(found.film).toEqual({ id: 'proof', width: 1280, height: 720, fps: 30, duration: 180 })
    expect(found.clips).toEqual([
      { id: 'title', name: 'title', from: 0, to: 90, layer: 0 },
      { id: 'shape', name: 'shape', from: 30, to: 180, layer: 1 },
      { id: 'picture', name: 'picture', from: 90, to: 180, layer: 0 },
    ])
    expect(found.sounds).toEqual([{ id: 'beep', name: 'beep', track: 'effects', from: 60, to: 90, volume: 0.5 }])
  })

  it.each([['60', 60], ['30000/1001', 30000 / 1001], ['29.97', 30], ['0', 30], ['1000', 30]])('reads a frame rate of %s', (written, fps) => {
    expect(read(film('', `data-width="1" data-height="1" data-duration="1" data-fps="${written}"`)).film.fps).toBe(fps)
  })

  it('takes a start that is no time as the runtime does, and keeps every clip inside the film', () => {
    expect(spans(`<i id="a" data-start="-1" data-duration="1"></i><i id="b" data-start="1e999" data-duration="1"></i>
      <i id="c" data-start="nobody + 2" data-duration="1"></i><i id="d" data-start="5" data-duration="1e300"></i>
      <i id="e" data-start="9" data-duration="1"></i><i id="f" data-start="1" data-end="2"></i>`))
      .toEqual([['a', 0, 30], ['b', 0, 30], ['c', 0, 30], ['d', 150, 180], ['f', 30, 60]])
  })

  it('names the clips it cannot time, and why', () => {
    const found = read(film(`<i id="a" data-start="0" data-duration="1"></i><i id="b" data-start="a + 0.5" data-duration="1"></i>
      <i id="c" data-start="a" data-duration="1"></i><audio id="d" data-start="1"></audio><i id="e" data-start="1" data-duration="NaN"></i>`))
    expect(found.untimed).toEqual([{ id: 'b', why: 'depends' }, { id: 'c', why: 'depends' }, { id: 'd', why: 'no-length' }, { id: 'e', why: 'no-length' }])
    expect(found.sounds).toEqual([])
  })

  it('lists as a scene only what stands directly in the film', () => {
    const found = read(film(`
      <div id="one" data-label="Opening" data-start="2" data-duration="2">
        <video id="shot" data-start="2" data-duration="9" data-has-audio="true"></video></div>
      <div><video id="alone" data-start="0" data-duration="1"></video></div>`))
    expect(found.clips.map(({ id, name }) => [id, name])).toEqual([['one', 'Opening'], ['alone', 'alone']])
    // The recording's start is a time of the film, and its scene cuts it.
    expect(found.sounds).toEqual([{ id: 'shot', name: 'shot', track: 'effects', from: 60, to: 120, volume: 1 }])
  })

  it('counts a sound in an inner composition from that composition, and cuts it there', () => {
    const found = read(film(`<div id="scene" data-composition-id="inner" data-start="2" data-duration="2">
      <audio id="a" data-start="1" data-duration="9"></audio></div>`))
    expect(found.sounds.map(({ from, to }) => [from, to])).toEqual([[90, 120]])
  })

  it('gives every other clip of the same id one of its own', () => {
    const one = (id: string) => `<i id="${id}" data-start="0" data-duration="1"></i>`
    expect(spans(['a', 'a#2', 'a', 'a'].map(one).join('')).map(([id]) => id)).toEqual(['a', 'a#2', 'a#3', 'a#4'])
  })

  it.each([
    ['no film', '<p>hello</p>', 'no film'],
    ['no width', film('', 'data-height="720" data-duration="6"'), 'width or height'],
    ['a height that is no number', film('', 'data-width="1" data-height="tall" data-duration="6"'), 'width or height'],
    ['no length', film('', 'data-width="1" data-height="1"'), 'length'],
    ['an endless length', film('', 'data-width="1" data-height="1" data-duration="1e999"'), 'length'],
  ])('reports %s', (_name, source, text) => expect(problem(source).text).toContain(text))

  it.each(['<div data-st', '<div id="a" data-start="1', '<!-- half a comm'])('reports a file cut at %s', (end) => {
    expect(problem(film('\n\n') .replace('</div>', end))).toEqual({ text: 'The film file ends in the middle of a tag.', line: 3 })
  })

  it.each([
    ['is too large', 'x'.repeat(MOST_TEXT + 1), 'too large'],
    ['is very deep', '<div>'.repeat(100_000), 'too many elements'],
    ['has a great many elements', '<br>'.repeat(200_000), 'too many elements'],
    ['has a great many attributes', `<div ${Array.from({ length: 100_000 }, (_, n) => 'a' + n).join(' ')}>`, 'too many attributes'],
    ['has too many clips', film('<i data-start="0" data-duration="1"></i>'.repeat(MOST_ITEMS + 1)), 'too many clips'],
  ])('refuses a file that %s', (_name, source, text) => expect(problem(source).text).toContain(text))

  it('returns nothing a window would refuse', () => {
    const long = 'n'.repeat(5_000)
    const found = read(film(`<i id="${long}" data-label="${long}" data-start="0" data-duration="1" data-track-index="-3"></i>` +
      '<audio data-start="0" data-duration="1" data-volume="1e9"></audio>'.repeat(MOST_ITEMS - 1),
    'data-width="1280" data-height="720" data-duration="6"'))
    expect(isComposition(found.film)).toBe(true)
    expect(isFromPage({ kind: 'seen', revision: 'a'.repeat(8), scenes: found.clips, sounds: found.sounds })).toBe(true)
  })
})

describe('the layer of a scene', () => {
  const scene = { id: 'a', name: 'a', from: 0, to: 1 }
  it('may be absent, as in a saved version', () => expect(isScene(scene)).toBe(true))
  it.each([[0, true], [999, true], [-1, false], [1.5, false], [1_000, false], [undefined, false], ['1', false]])('%s is allowed: %s', (layer, allowed) => {
    expect(isScene({ ...scene, layer })).toBe(allowed)
  })
})
