import { recolour } from '../../src/renderer/src/features/pdf/read/theme'
import { replacePage, shade } from '../../src/renderer/src/features/pdf/read/themeGl'

/** Run in Electron so a missing WebGL context cannot silently select the slow path. */
export function checkTheme() {
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = 5
  const context = canvas.getContext('2d')!
  const image = context.createImageData(5, 5)
  image.data.fill(255)
  // A red centre, four antialiased edges and a separate pale fill.
  image.data.set([204, 39, 39, 255], 12 * 4)
  for (const pixel of [0, 7, 11, 13, 17]) image.data.set([242, 201, 201, 255], pixel * 4)
  context.putImageData(image, 0, 0)
  recolour('dark', image.data, canvas.width)
  if (!shade(canvas, 'dark', (result) => replacePage(canvas, result))) throw new Error('WebGL did not draw the page')
  const actual = context.getImageData(0, 0, 5, 5).data
  let worst = 0
  for (const [i, value] of actual.entries()) {
    const delta = Math.abs(value - image.data[i]!)
    worst = Math.max(worst, delta)
    // The slow path quantizes each colour channel to six bits.
    if (delta > 5) throw new Error(`Pixel ${Math.floor(i / 4)}, channel ${i % 4}: WebGL gave ${value}, expected ${image.data[i]}`)
  }
  return { pixels: actual.length / 4, worst }
}
