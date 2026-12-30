import { type PageTheme, recolour } from './theme'

/** What is drawn, to be recoloured. */
export const pixels = (canvas: HTMLCanvasElement) => canvas.getContext('2d')?.getImageData(0, 0, canvas.width, canvas.height)

/** Puts `image` on the canvas, and lets go of its bytes: a page has megabytes of them, and pages fly by. */
export function putPixels(canvas: HTMLCanvasElement, image: ImageData) {
  canvas.getContext('2d')?.putImageData(image, 0, 0)
  image.data.buffer.transfer(0)
}

/** Puts a drawn page on the theme's paper, here and now. The graphics card has no part in it: see `pages.css`. */
export function paint(canvas: HTMLCanvasElement, theme: PageTheme): void {
  if (theme === 'light' || !canvas.width || !canvas.height) return
  const image = pixels(canvas)
  if (!image) return
  recolour(theme, image.data)
  putPixels(canvas, image)
}
