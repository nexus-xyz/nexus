import * as React from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import type { FilmSound } from '../../shared/contract/film'
import { observations } from './seen'
import type { Libraries } from './types'

it('distinguishes equal names by source and keyed ancestors across overlapping remounts', async () => {
  const SequenceContext = React.createContext({ cumulatedFrom: 0, relativeFrom: 5, durationInFrames: 10 })
  const Sequence = ({ children }: React.PropsWithChildren) => children
  const Audio = () => null
  const libraries = {
    react: { ...React, useLayoutEffect: (run: () => void) => run() },
    remotion: { Sequence, Audio, Internals: { SequenceContext } },
  } as unknown as Libraries
  let sounds: FilmSound[] = []
  const observe = observations(libraries, 100, (_, next) => { sounds = next })
  async function mount(key: string, src: string) {
    const group = observe(Sequence, 'scene', key) as typeof Sequence
    const clip = observe(Audio, 'sound', null) as React.ComponentType<{ src: string }>
    renderToStaticMarkup(React.createElement(group, { key }, React.createElement(clip, { src })))
    await Promise.resolve()
  }
  await mount('a', 'one/clip.wav')
  await mount('a', 'one/clip.wav')
  expect(sounds).toHaveLength(1)
  await mount('b', 'one/clip.wav')
  await mount('a', 'two/clip.wav')
  expect(new Set(sounds.map((sound) => sound.id)).size).toBe(3)
  expect(sounds.every((sound) => sound.from === 5 && sound.to === 15)).toBe(true)
})
