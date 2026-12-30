import { type PageTheme, recolour } from './theme'

export interface Request {
  id: number
  theme: PageTheme
  image: ImageData
}
export interface Reply {
  id: number
  image: ImageData
}

self.onmessage = ({ data: { id, theme, image } }: MessageEvent<Request>) => {
  recolour(theme, image.data)
  self.postMessage({ id, image } satisfies Reply, { transfer: [image.data.buffer] })
}
