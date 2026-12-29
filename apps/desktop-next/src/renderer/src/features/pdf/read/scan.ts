import type { OPS as Operations, PDFPageProxy } from 'pdfjs-dist'

/** Only blank text pages need the (potentially large) drawing instructions. */
export async function drawsImage(page: PDFPageProxy, ops?: typeof Operations) {
  const { fnArray } = await page.getOperatorList()
  if (!fnArray.length) return false
  const OPS = ops ?? (await import('pdfjs-dist')).OPS
  const images = new Set([OPS.paintImageXObject, OPS.paintInlineImageXObject, OPS.paintInlineImageXObjectGroup,
    OPS.paintImageXObjectRepeat, OPS.paintImageMaskXObject, OPS.paintImageMaskXObjectGroup, OPS.paintImageMaskXObjectRepeat])
  return fnArray.some(op => images.has(op))
}
