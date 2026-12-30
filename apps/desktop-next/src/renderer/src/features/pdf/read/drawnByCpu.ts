/**
 * Takes a page's canvas before pdf.js does, and keeps the graphics card from drawing on it. Of a page that takes long,
 * pdf.js shows a copy, and asks for that copy's context without saying so.
 */
export function drawnByCpu(canvas: HTMLCanvasElement, alpha: boolean) {
  if (alpha) canvas.getContext('2d', { alpha, willReadFrequently: true })
  const clone = canvas.cloneNode.bind(canvas)
  canvas.cloneNode = deep => {
    const copy = clone(deep) as HTMLCanvasElement
    copy.getContext('2d', { alpha: false, willReadFrequently: true })
    return copy
  }
}
