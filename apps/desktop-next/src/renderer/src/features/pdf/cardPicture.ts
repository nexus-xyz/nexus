import type { Card, Hue } from '@shared/pdfNotes'
import { pathOf } from './read/ink'
import { RGB } from './read/marks'

/** Pixels a point: sharp on paper too. */
const SHARP = 3
const [TYPE, LINE, ROOM] = [11, 1.35, 7]

/** The lines a card's words break into. */
export function linesOf(text: string, width: number, measure: (words: string) => number): string[] {
  return text.split('\n').flatMap((line) => {
    const lines = ['']
    for (const word of line.match(/\s+|\S+/g) ?? []) {
      if (measure(lines.at(-1)! + word.trimEnd()) <= width) lines[lines.length - 1] += word
      else {
        if (lines.at(-1)) lines.push('')
        // A word wider than the card breaks where it must.
        for (const letter of word.trimStart()) {
          if (lines.at(-1) && measure(lines.at(-1)! + letter) > width) lines.push('')
          lines[lines.length - 1] += letter
        }
      }
    }
    return lines
  })
}

/** A card as it lies on the page, for apps that know no cards. */
export function cardPicture({ text, size, ink }: Card, hue: Hue): ImageBitmap {
  const canvas = new OffscreenCanvas(Math.ceil(size[0] * SHARP), Math.ceil(size[1] * SHARP))
  const draw = canvas.getContext('2d')!
  draw.scale(SHARP, SHARP)
  draw.fillStyle = `rgb(${RGB[hue].join()})`
  draw.fillRect(0, 0, ...size)
  draw.fillStyle = draw.strokeStyle = '#111113'
  draw.font = `${TYPE}px ${getComputedStyle(document.body).fontFamily}`
  draw.textBaseline = 'middle'
  linesOf(text, size[0] - ROOM * 2, (words) => draw.measureText(words).width).forEach((line, n) => draw.fillText(line, ROOM, ROOM + (n + 0.5) * TYPE * LINE))
  draw.lineWidth = ink.width
  draw.lineCap = draw.lineJoin = 'round'
  for (const stroke of ink.strokes) draw.stroke(new Path2D(pathOf(stroke)))
  return canvas.transferToImageBitmap()
}
