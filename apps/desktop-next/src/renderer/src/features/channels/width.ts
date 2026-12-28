import { useState } from 'react'
import { readJson, writeJson } from '@/services/persist'

/** The thread's width, kept on this device (crates/nexus-desktop-values/src/pane_resize.rs). */
export const THREAD = { min: 360, usual: 440, max: 720 }

export function useThreadWidth(): [number, (width: number) => void] {
  const [width, setWidth] = useState(() => readJson('thread-width', THREAD.usual, (v): v is number => typeof v === 'number'))
  return [
    width,
    (next) => {
      setWidth(next)
      writeJson('thread-width', next)
    },
  ]
}
