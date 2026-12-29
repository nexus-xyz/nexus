import type { PageTheme } from './theme'
import { shade } from './themeGl'

export interface Request {
  id: number
  theme: PageTheme
  bitmap: ImageBitmap
}
export interface Reply {
  id: number
  bitmap?: ImageBitmap
}

self.onmessage = ({ data: { id, theme, bitmap } }: MessageEvent<Request>) => {
  try {
    const drawn = shade(bitmap, theme, (canvas) => {
      const result = canvas.transferToImageBitmap()
      self.postMessage({ id, bitmap: result } satisfies Reply, { transfer: [result] })
    })
    if (!drawn) self.postMessage({ id } satisfies Reply)
  } finally {
    bitmap.close()
  }
}
