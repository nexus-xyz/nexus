import type * as React from 'react'
import type * as Client from 'react-dom/client'
import type { FilmSource } from '../../shared/contract/film'

export interface Player {
  play(): void
  pause(): void
  seekTo(frame: number): void
  isPlaying(): boolean
  setVolume(volume: number): void
  mute(): void
  unmute(): void
  addEventListener(event: string, fn: () => void): void
  removeEventListener(event: string, fn: () => void): void
}

type Component = React.ComponentType<Record<string, unknown>>
export interface Libraries {
  react: typeof React
  'react-dom/client': typeof Client
  '@remotion/player': { Player: Component; Thumbnail: Component }
  remotion: {
    useCurrentFrame(): number
    Sequence: Component
    Html5Audio: Component
    Audio: Component
    Internals: { SequenceContext: React.Context<{ cumulatedFrom: number; relativeFrom: number; durationInFrames: number } | null> }
  }
}

export interface Module {
  default: Component
  props: Record<string, unknown>
  vendor: string
  css: string | null
  sources: FilmSource[]
  listen(fn: (type: unknown, site: string, key: unknown) => unknown): () => void
}

export interface Settings {
  rate: number
  muted: boolean
  volume: number
  playing: boolean
  range: { from: number; to: number } | null
}
