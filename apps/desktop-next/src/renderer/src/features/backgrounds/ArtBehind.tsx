import { Suspense, useLayoutEffect, useMemo, useState } from 'react'
import { chosenPalette } from '@/features/appearance'
import { defaultInterface } from '@/models/interface'
import { part } from '@/models/registry'
import { shownBehind, useChoice } from './choice'
import { useSceneImages } from './pixel/images'
import { sceneOf } from './pixel/scene'

const Behind = part(() => import('./Behind').then((m) => m.Behind))
const PixelScene = part(() => import('./pixel/PixelScene').then((m) => m.PixelScene))

/**
 * The art behind New session: the worn colour theme's scene while the person keeps it on, else the device's own art.
 * With neither there is nothing: no picture, no worker and no clock.
 */
export function ArtBehind() {
  const { pick, strength, motion, coloured, themeScene } = useChoice()
  const theme = chosenPalette((s) => s.current)
  const scene = useMemo(() => (defaultInterface ? null : sceneOf(theme)), [theme])
  const images = useSceneImages(themeScene ? scene : null)
  const pictures = useMemo(() => (images.scene && images.mask ? { scene: images.scene, mask: images.mask } : null), [images.scene, images.mask])
  // A scene this computer couldn't draw: the device's own art for as long as the theme stays the same.
  const [broken, setBroken] = useState<unknown>(null)
  const state = scene && broken === scene ? 'failed' : images.state
  const shown = defaultInterface ? null : shownBehind({ pick, themeScene }, state)
  const name = shown?.kind === 'scene' ? 'scene' : shown?.art
  // What lies on the art says so: see `in-data-art` in the chips and the rows.
  useLayoutEffect(() => {
    if (!name) return
    const root = document.documentElement
    root.dataset.art = name
    return () => void delete root.dataset.art
  }, [name])
  if (!shown) return null
  const drawn = shown.kind === 'scene' && scene && pictures ? { scene, images: pictures } : null
  return (
    <Suspense>
      <Behind
        art={shown.kind === 'art' ? shown.art : null}
        scene={drawn ? (moving) => <PixelScene scene={drawn.scene} images={drawn.images} moving={moving} failed={() => setBroken(drawn.scene)} /> : undefined}
        strength={strength}
        motion={motion}
        coloured={coloured}
      />
    </Suspense>
  )
}
