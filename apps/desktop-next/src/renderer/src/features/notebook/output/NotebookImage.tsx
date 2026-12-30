import { useEffect, useRef, useState } from 'react'
import type { Picture } from '../notebook'
import { mark, useHeldHeight } from './held'
import { notShown } from './notShown'
import { Text } from './Text'

// Even an SVG is only an image. Never insert its elements into the document.
export function NotebookImage({ picture, alt, plain }: { picture: Picture; alt: string; plain?: string }) {
  const image = useRef<HTMLImageElement>(null)
  const [failed, setFailed] = useState<Picture>()
  const held = useHeldHeight(mark(picture.data))
  useEffect(() => {
    if (!image.current || picture.type !== 'image/svg+xml') return
    const url = URL.createObjectURL(new Blob([picture.data], { type: picture.type }))
    image.current.src = url
    return () => URL.revokeObjectURL(url)
  }, [picture])
  if (failed === picture) return plain ? <Text text={plain} /> : <p className="text-sm text-muted-foreground">{notShown('image')}</p>
  const src = picture.type === 'image/svg+xml' ? undefined : 'data:' + picture.type + ';base64,' + picture.data
  return <img {...held} ref={image} src={src} alt={alt} draggable={false} className="mt-1 h-auto max-w-full bg-paper" onError={() => setFailed(picture)} />
}
