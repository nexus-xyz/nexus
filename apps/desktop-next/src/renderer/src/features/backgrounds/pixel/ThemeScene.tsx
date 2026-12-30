import { useMemo, useState } from 'react'
import { Behind } from '../Behind'
import type { Choice } from '../choice'
import { useArtMark } from '../mark'
import { useSceneImages } from './images'
import { PixelScene } from './PixelScene'
import { readScene, shownBehind } from './scene'

/**
 * The worn theme's scene behind New session, once its images are there. A background that is no pixel scene, an image
 * Gateway doesn't have and a scene this computer can't draw all show the device's own art instead.
 */
export function ThemeScene({ background, choice }: { background: unknown; choice: Choice }) {
  const scene = useMemo(() => readScene(background), [background])
  const images = useSceneImages(scene)
  const pictures = useMemo(() => (images.scene && images.mask ? { scene: images.scene, mask: images.mask } : null), [images.scene, images.mask])
  // A scene this computer couldn't draw: the device's own art for as long as the theme stays the same.
  const [broken, setBroken] = useState<unknown>(null)
  const shown = shownBehind(choice, scene && broken === scene ? 'failed' : images.state)
  useArtMark(shown?.kind === 'scene' ? 'scene' : shown?.art)
  if (!shown) return null
  const drawn = shown.kind === 'scene' && scene && pictures ? { scene, images: pictures } : null
  return (
    <Behind
      art={shown.kind === 'art' ? shown.art : null}
      scene={drawn ? (moving) => <PixelScene scene={drawn.scene} images={drawn.images} moving={moving} failed={() => setBroken(drawn.scene)} /> : undefined}
      strength={choice.strength}
      motion={choice.motion}
      coloured={choice.coloured}
    />
  )
}
