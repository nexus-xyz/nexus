type Box = [number, number, number, number]
interface Word {
  text: string
  box: Box
}
export interface OcrLine extends Word {
  words: Word[]
  confidence: number
}
export interface OcrImage {
  key: string
  page: number
  width: number
  height: number
  png: Uint8Array
}

export const MAX_LINES = 20_000
const unit = (n: number) => Number.isFinite(n) && n >= 0 && n <= 1
function word(value: Word) {
  const box = value?.box
  return typeof value?.text === 'string' && Array.isArray(box) && box.length === 4 && box.every(unit) && box[0] <= box[2] && box[1] <= box[3]
}

export function validLines(lines: unknown): lines is OcrLine[] {
  return Array.isArray(lines) && lines.length <= MAX_LINES && lines.every((line: OcrLine) =>
    word(line) && unit(line.confidence) && Array.isArray(line.words) && line.words.every(word))
}
