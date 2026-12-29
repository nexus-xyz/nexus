import { ImageKind, OPS, type PDFPageProxy } from 'pdfjs-dist'
import { pathData, textRuns } from './vectorData'

const svg = 'http://www.w3.org/2000/svg'
type Font = { loadedName: string; fontMatrix?: number[]; vertical?: boolean; isType3Font?: boolean }
type Image = { width: number; height: number; bitmap?: ImageBitmap; data: Uint8Array; kind: number }

function resource<T>(page: PDFPageProxy, id: string, common = false) {
  const pool = common || id.startsWith('g_') ? page.commonObjs : page.objs
  return new Promise<T>((resolve, reject) => pool.get(id, resolve, reject))
}

function imageCanvas({ width, height, bitmap, data, kind }: Image) {
  const canvas = document.createElement('canvas')
  canvas.width = width
  canvas.height = height
  const ctx = canvas.getContext('2d')!
  if (bitmap) ctx.drawImage(bitmap, 0, 0)
  else {
    const pixels = ctx.createImageData(width, height)
    if (kind === ImageKind.RGBA_32BPP) pixels.data.set(data)
    else {
      for (let i = 0; i < width * height; i++) {
        if (kind === ImageKind.RGB_24BPP) pixels.data.set(data.subarray(i * 3, i * 3 + 3), i * 4)
        else {
          const x = i % width
          const byte = data[Math.floor(i / width) * Math.ceil(width / 8) + (x >> 3)]!
          pixels.data.fill(byte & (128 >> (x % 8)) ? 255 : 0, i * 4, i * 4 + 3)
        }
        pixels.data[i * 4 + 3] = 255
      }
    }
    ctx.putImageData(pixels, 0, 0)
  }
  return canvas
}

// Keep HTML and paths in PDF paint order within a single SVG.
export async function vectorPage(page: PDFPageProxy, scale: number) {
  const view = page.getViewport({ scale })
  const root = document.createElementNS(svg, 'svg')
  root.setAttribute('width', String(view.width))
  root.setAttribute('height', String(view.height))
  root.style.display = 'block'
  const { fnArray, argsArray } = await page.getOperatorList()
  let s = {
    matrix: new DOMMatrix(view.transform), text: new DOMMatrix(), x: 0, y: 0, line: 0,
    size: 0, family: '', unit: 0.001, char: 0, word: 0, horizontal: 1, rise: 0, leading: 0,
    fill: 'black', stroke: 'black', width: 1, mode: 0,
  }
  const stack: (typeof s)[] = []
  const skipped = new Set<number>()
  function place(node: HTMLElement, matrix: DOMMatrix, width: number, height: number) {
    const box = document.createElementNS(svg, 'foreignObject')
    box.setAttribute('transform', matrix.toString())
    box.setAttribute('width', String(width))
    box.setAttribute('height', String(height))
    box.style.overflow = 'visible'
    box.append(node)
    root.append(box)
  }
  for (const [i, op] of fnArray.entries()) {
    const a = argsArray[i] ?? []
    switch (op) {
      case OPS.save:
      case OPS.paintFormXObjectBegin:
        stack.push({ ...s })
        if (a[0]) s.matrix = s.matrix.multiply(new DOMMatrix(a[0]))
        break
      case OPS.restore:
      case OPS.paintFormXObjectEnd:
        s = stack.pop() ?? s
        break
      case OPS.transform: s.matrix = s.matrix.multiply(new DOMMatrix(a)); break
      case OPS.setFillRGBColor: s.fill = a[0]; break
      case OPS.setStrokeRGBColor: s.stroke = a[0]; break
      case OPS.setLineWidth: s.width = a[0]; break
      case OPS.constructPath: {
        const [paint, [data]] = a
        if (!data || paint === OPS.endPath) break
        const path = document.createElementNS(svg, 'path')
        const close = [OPS.closeStroke, OPS.closeFillStroke, OPS.closeEOFillStroke].includes(paint)
        path.setAttribute('d', pathData(data) + (close ? 'Z' : ''))
        path.setAttribute('transform', s.matrix.toString())
        path.setAttribute('fill', [OPS.stroke, OPS.closeStroke].includes(paint) ? 'none' : s.fill)
        if ([OPS.eoFill, OPS.eoFillStroke, OPS.closeEOFillStroke].includes(paint)) path.setAttribute('fill-rule', 'evenodd')
        if (![OPS.fill, OPS.eoFill].includes(paint)) {
          path.setAttribute('stroke', s.stroke)
          path.setAttribute('stroke-width', String(s.width))
        }
        root.append(path)
        break
      }
      case OPS.beginText:
      case OPS.setTextMatrix:
        s.text = new DOMMatrix(a[0])
        s.x = s.y = s.line = 0
        break
      case OPS.setFont: {
        const font = await resource<Font>(page, a[0], true)
        if (font.vertical || font.isType3Font) skipped.add(op)
        s.family = font.loadedName || 'sans-serif'
        s.size = a[1]
        s.unit = font.fontMatrix?.[0] ?? 0.001
        break
      }
      case OPS.setCharSpacing: s.char = a[0]; break
      case OPS.setWordSpacing: s.word = a[0]; break
      case OPS.setHScale: s.horizontal = a[0] / 100; break
      case OPS.setTextRise: s.rise = a[0]; break
      case OPS.setTextRenderingMode: s.mode = a[0]; break
      case OPS.setLeading: s.leading = -a[0]; break
      case OPS.nextLine: s.x = s.line; s.y += s.leading; break
      case OPS.moveText:
      case OPS.setLeadingMoveText:
        if (op === OPS.setLeadingMoveText) s.leading = a[1]
        s.x = s.line += a[0]
        s.y += a[1]
        break
      case OPS.showText: {
        const { runs, advance } = textRuns(a[0], s)
        if (s.mode !== 0 && s.mode !== 3) skipped.add(op)
        if (s.mode !== 3 && s.size) {
          const matrix = s.matrix.multiply(s.text).translate(s.x, s.y + s.rise).scale(1, -Math.sign(s.size))
          const line = document.createElement('div')
          for (const run of runs) {
            const span = document.createElement('span')
            span.textContent = run.text
            span.style.cssText = 'position:absolute;top:0;white-space:pre;font-kerning:none;font-variant-ligatures:none;text-box:trim-end text alphabetic;transform-origin:left bottom'
            span.style.fontFamily = s.family
            span.style.fontSize = Math.abs(s.size) + 'px'
            span.style.color = s.fill
            span.style.left = run.x + 'px'
            span.style.transform = 'translateY(-100%) scaleX(' + s.horizontal * Math.sign(s.size) + ')'
            line.append(span)
          }
          place(line, matrix, Math.max(1, Math.abs(advance)), Math.abs(s.size))
        }
        s.x += advance
        break
      }
      case OPS.paintImageXObject:
      case OPS.paintInlineImageXObject: {
        const image = op === OPS.paintImageXObject ? await resource<Image>(page, a[0]) : a[0]
        if (!image) { skipped.add(op); break }
        const { width, height } = image
        place(imageCanvas(image), s.matrix.translate(0, 1).scale(1 / width, -1 / height), width, height)
        break
      }
      case OPS.dependency:
      case OPS.endText:
      case OPS.beginMarkedContent:
      case OPS.beginMarkedContentProps:
      case OPS.endMarkedContent: break
      default: skipped.add(op)
    }
  }
  return { root, skipped: [...skipped], text: !!root.querySelector('span') }
}
