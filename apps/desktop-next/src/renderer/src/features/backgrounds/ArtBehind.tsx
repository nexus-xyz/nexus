import { Suspense, useLayoutEffect } from 'react'
import { defaultInterface } from '@/models/interface'
import { part } from '@/models/registry'
import { artOf, useChoice } from './choice'

const Behind = part(() => import('./Behind').then((m) => m.Behind))

/** The art behind New session. With None there is nothing: no picture, no worker and no clock. */
export function ArtBehind() {
  const { pick, strength, motion, coloured } = useChoice()
  const art = defaultInterface ? undefined : artOf(pick)
  // What lies on the art says so: see `in-data-art` in the chips and the rows.
  useLayoutEffect(() => {
    if (!art) return
    const root = document.documentElement
    root.dataset.art = art
    return () => void delete root.dataset.art
  }, [art])
  return art ? (
    <Suspense>
      <Behind art={art} strength={strength} motion={motion} coloured={coloured} />
    </Suspense>
  ) : null
}
