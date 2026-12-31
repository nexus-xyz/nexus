import { useMemo, useState } from 'react'
import { useSceneImages } from './images'
import { PixelScene } from './PixelScene'
import { readScene } from './scene'

/** A theme's background as it will be drawn, in a box of its own (a preview before publishing). Says so when it can't be drawn. */
export function ScenePreview({ background, moving }: { background: unknown; moving: boolean }) {
  const scene = useMemo(() => readScene(background), [background])
  const images = useSceneImages(scene)
  const pictures = useMemo(() => (images.scene && images.mask ? { scene: images.scene, mask: images.mask } : null), [images.scene, images.mask])
  const [broken, setBroken] = useState(false)
  if (broken || images.state === 'failed') return <p className="absolute inset-0 flex items-center justify-center p-4 text-center text-sm text-muted-foreground">This computer can&apos;t show the background.</p>
  return scene && pictures ? <PixelScene scene={scene} images={pictures} moving={moving} failed={() => setBroken(true)} /> : null
}
