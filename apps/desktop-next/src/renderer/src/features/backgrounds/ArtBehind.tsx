import { Suspense } from 'react'
import { defaultInterface } from '@/models/interface'
import { part } from '@/models/registry'
import { artOf, useChoice, useThemeBackground } from './choice'
import { useArtMark } from './mark'

const Behind = part(() => import('./Behind').then((m) => m.Behind))
// Read only when the worn theme has a background: the scene, its images and its renderer.
const ThemeScene = part(() => import('./pixel/ThemeScene').then((m) => m.ThemeScene))

/**
 * The art behind New session: the worn colour theme's scene while the person keeps it on, else the device's own art.
 * With neither there is nothing: no picture, no worker and no clock.
 */
export function ArtBehind() {
  const choice = useChoice()
  const background = useThemeBackground((s) => s.background)
  const scene = !defaultInterface && choice.themeScene && background !== undefined
  const art = defaultInterface || scene ? undefined : artOf(choice.pick)
  useArtMark(art)
  if (scene)
    return (
      <Suspense>
        <ThemeScene background={background} choice={choice} />
      </Suspense>
    )
  return art ? (
    <Suspense>
      <Behind art={art} strength={choice.strength} motion={choice.motion} coloured={choice.coloured} />
    </Suspense>
  ) : null
}
