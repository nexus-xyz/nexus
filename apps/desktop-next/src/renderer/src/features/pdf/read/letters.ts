let frame: HTMLIFrameElement | undefined

/**
 * Where the letters of PDFs are kept: an empty document, only for its fonts. A font that is added to the page's own document
 * has the browser draw every word of it again, and one book has dozens of them, found while its pages fly by (pages.css).
 */
export function letters(): Document | undefined {
  if (typeof document === 'undefined' || !document.body) return
  if (!frame?.isConnected) {
    frame = document.createElement('iframe')
    frame.setAttribute('aria-hidden', 'true')
    frame.tabIndex = -1
    frame.style.cssText = 'position: fixed; width: 0; height: 0; border: 0; visibility: hidden'
    document.body.append(frame)
  }
  return frame.contentDocument ?? undefined
}

/** A canvas writes in the fonts of the document that it is in. One that is put on the page later keeps what is drawn. */
export function lettered(canvas: HTMLCanvasElement) {
  if (!canvas.isConnected) letters()?.adoptNode(canvas)
  return canvas
}
