import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

/** A PDF of `pages` pages, each with a line of its own, as base64. `words` are on the page they are keyed by. */
export function pdfOf(pages: number, words: Record<number, string> = {}, rotation = 0): string {
  const objects = ['<< /Type /Catalog /Pages 2 0 R >>', `<< /Type /Pages /Count ${pages} /Kids [${Array.from({ length: pages }, (_, i) => `${4 + i * 2} 0 R`).join(' ')}] >>`, '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>']
  for (let page = 1; page <= pages; page++) {
    const stream = `BT /F1 18 Tf 30 120 Td (Handbook, page ${page}. ${words[page] ?? ''}) Tj ET`
    objects.push(`<< /Type /Page /Parent 2 0 R ${rotation ? `/Rotate ${rotation} ` : ''}/MediaBox [0 0 420 200] /Resources << /Font << /F1 3 0 R >> >> /Contents ${4 + (page - 1) * 2 + 1} 0 R >>`, `<< /Length ${stream.length} >>\nstream\n${stream}\nendstream`)
  }
  return whole(objects)
}

function whole(objects: readonly string[], more = ''): string {
  let file = '%PDF-1.4\n'
  const at = objects.map((object, i) => {
    const from = file.length
    file += `${i + 1} 0 obj\n${object}\nendobj\n`
    return from
  })
  const table = file.length
  file += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${at.map((from) => `${String(from).padStart(10, '0')} 00000 n \n`).join('')}trailer\n<< /Size ${objects.length + 1} /Root 1 0 R ${more} >>\nstartxref\n${table}\n%%EOF\n`
  return Buffer.from(file, 'latin1').toString('base64')
}

const WORDS =
  'A network learns by small steps. Each step looks at a few examples, measures how far the answer is from the wanted one, and moves the weights a little the other way. The loss falls quickly at first and then slowly, and the art is in knowing when to stop. A step that is too long jumps over the valley, and one that is too short never leaves the hill. We pick the length of the step by trying a few on a small part of the data, and keep the longest one that does not shake.'.split(' ')

const MARKS = [
  '<< /Type /Annot /Subtype /Highlight /Rect [72 634 470 649] /QuadPoints [72 649 470 649 72 634 470 634] /C [0.4 0.8 0.95] /T (Ada Example) /Contents (Ask about this) /M (D:20260304050607Z) >>',
  '<< /Type /Annot /Subtype /FreeText /Rect [380 690 520 740] /DA (/Helv 11 Tf 0 g) /C [0.45 0.85 0.7] /Contents (Read again before Monday) >>',
  '<< /Type /Annot /Subtype /Text /Rect [540 500 560 520] /C [1 0.7 0.4] /Contents (A comment) >>',
  '<< /Type /Annot /Subtype /Ink /Rect [70 395 300 420] /BS << /W 2 >> /C [0 0 0] /InkList [[72 400 120 412 180 398 240 412 296 402]] >>',
  '<< /Type /Annot /Subtype /Square /Rect [400 100 500 150] /C [1 0 0] >>',
]
/**
 * A book of `pages` pages as base64, made up: two pages before page 1 with roman numbers, contents, a title and an author,
 * running heads, a word broken between pages 1 and 2, a figure with pale fills on page 2, a link to it and one to the web.
 * `marked`: another app left a highlight with words, a text box, a comment and a drawing on page 1.
 */
export function bookOf(pages: number, marked = false): string {
  const objects: string[] = []
  const add = (object: string) => objects.push(object)
  const stream = (text: string) => `<< /Length ${text.length} >>\nstream\n${text}\nendstream`
  const page = (n: number) => 10 + n * 2
  const kids = Array.from({ length: pages }, (_, n) => `${page(n)} 0 R`).join(' ')
  const chapters = Math.max(1, Math.floor((pages - 2) / 20))
  const links = page(pages)
  const outline = links + 2
  add(`<< /Type /Catalog /Pages 2 0 R /Outlines ${outline} 0 R /PageLabels << /Nums [0 << /S /r >> 2 << /S /D >>] >> >>`)
  add(`<< /Type /Pages /Count ${pages} /Kids [${kids}] >>`)
  add('<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>')
  add('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>')
  add('<< /Title (Small Steps: How Networks Learn) /Author (Ada Example and Sam Sample) >>')
  while (objects.length < 9) add('null')
  for (let n = 0; n < pages; n++) {
    const number = n - 1
    const chapter = Math.min(Math.floor(Math.max(number - 1, 0) / 20) + 1, chapters)
    const text = (font: string, size: number, x: number, y: number, words: string) => `BT /${font} ${size} Tf ${x} ${y} Td (${words}) Tj ET\n`
    let drawn = ''
    if (n === 0) drawn = text('F2', 28, 72, 560, 'Small Steps') + text('F1', 14, 72, 530, 'How networks learn') + text('F1', 11, 72, 480, 'See Figure 1.1, or read more at example.com.')
    else {
      drawn = n === 1 ? text('F2', 18, 72, 700, 'Preface') : text('F1', 9, 72, 750, `${number}     ${chapter} Learning by steps`) + (number % 20 === 1 ? text('F2', 18, 72, 700, `Chapter ${chapter}`) : '')
      let at = n * 7
      let y = 670
      const line = (words: string) => {
        drawn += text('F1', 11, 72, y, words)
        y -= 16
      }
      if (number === 2) {
        drawn += '0.86 0.93 1 rg 72 560 220 120 re f 1 0.9 0.82 rg 300 560 220 120 re f 0.1 0.3 0.85 rg 100 580 30 70 re f 150 580 30 40 re f 0.8 0.15 0.15 rg 330 580 30 60 re f 380 580 30 85 re f\n'
        drawn += text('F1', 9, 72, 540, 'Figure 1.1  The loss after one step, and after two.')
        y = 510
        line('work is large at the start of the training and small at its end.')
      }
      while (y > 90) {
        let words = ''
        while (words.length < 84) words += `${WORDS[at++ % WORDS.length]} `
        line(words.trim())
      }
      if (number === 1) line('The step that moves the weights of a net-')
      drawn += text('F1', 9, 300, 40, String(number < 1 ? 'ii' : number))
    }
    add(`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents ${page(n) + 1} 0 R${n === 0 ? ` /Annots [${links} 0 R ${links + 1} 0 R]` : n === 2 && marked ? ` /Annots [${MARKS.join(' ')}]` : ''} >>`)
    add(stream(drawn))
  }
  add(`<< /Type /Annot /Subtype /Link /Border [0 0 0] /Rect [90 476 146 492] /Dest [${page(3)} 0 R /XYZ 72 552 0] >>`)
  add('<< /Type /Annot /Subtype /Link /Border [0 0 0] /Rect [224 476 288 492] /A << /S /URI /URI (https://example.com/small-steps) >> >>')
  // Each chapter has two sections. All are folded but the first.
  const item = (chapter: number) => outline + 2 + chapter * 3
  add(`<< /Type /Outlines /First ${outline + 1} 0 R /Last ${item(chapters - 1)} 0 R /Count ${chapters + 1} >>`)
  add(`<< /Title (Preface) /Parent ${outline} 0 R /Next ${item(0)} 0 R /Dest [${page(1)} 0 R /Fit] >>`)
  for (let chapter = 0; chapter < chapters; chapter++) {
    const [own, first] = [item(chapter), chapter * 20 + 2]
    const near = `/Prev ${chapter ? item(chapter - 1) : outline + 1} 0 R${chapter + 1 < chapters ? ` /Next ${item(chapter + 1)} 0 R` : ''}`
    const to = (n: number) => page(Math.min(first + n, pages - 1))
    add(`<< /Title (${chapter + 1}  Learning by steps) /Parent ${outline} 0 R ${near} /First ${own + 1} 0 R /Last ${own + 2} 0 R /Count ${chapter ? -2 : 2} /Dest [${to(0)} 0 R /XYZ 72 720 0] >>`)
    add(`<< /Title (${chapter + 1}.1  The length of a step) /Parent ${own} 0 R /Next ${own + 2} 0 R /Dest [${to(1)} 0 R /XYZ 72 520 0] >>`)
    add(`<< /Title (${chapter + 1}.2  When to stop) /Parent ${own} 0 R /Prev ${own + 1} 0 R /Dest [${to(4)} 0 R /Fit] >>`)
  }
  return whole(objects, '/Info 5 0 R')
}

/** `pdfOf(1)`, locked once with `qpdf --encrypt user owner 256`: the password is "user". */
export const LOCKED = 'JVBERi0xLjcKJb/3ov4KMSAwIG9iago8PCAvRXh0ZW5zaW9ucyA8PCAvQURCRSA8PCAvQmFzZVZlcnNpb24gLzEuNyAvRXh0ZW5zaW9uTGV2ZWwgOCA+PiA+PiAvUGFnZXMgMiAwIFIgL1R5cGUgL0NhdGFsb2cgPj4KZW5kb2JqCjIgMCBvYmoKPDwgL0NvdW50IDEgL0tpZHMgWyAzIDAgUiBdIC9UeXBlIC9QYWdlcyA+PgplbmRvYmoKMyAwIG9iago8PCAvQ29udGVudHMgNCAwIFIgL01lZGlhQm94IFsgMCAwIDQyMCAyMDAgXSAvUGFyZW50IDIgMCBSIC9SZXNvdXJjZXMgPDwgL0ZvbnQgPDwgL0YxIDUgMCBSID4+ID4+IC9UeXBlIC9QYWdlID4+CmVuZG9iago0IDAgb2JqCjw8IC9MZW5ndGggODAgL0ZpbHRlciAvRmxhdGVEZWNvZGUgPj4Kc3RyZWFtCj+HDotDQYWgkFqYIheud/Tf13SIogQPFedW2FGwqP3/oQRrv2vMBQA81ptP6mnlPToQ9NVV9Csq6emgWYKJ4fXNpAOaAXT2zFxLj1tqVwJbZW5kc3RyZWFtCmVuZG9iago1IDAgb2JqCjw8IC9CYXNlRm9udCAvSGVsdmV0aWNhIC9TdWJ0eXBlIC9UeXBlMSAvVHlwZSAvRm9udCA+PgplbmRvYmoKNiAwIG9iago8PCAvQ0YgPDwgL1N0ZENGIDw8IC9BdXRoRXZlbnQgL0RvY09wZW4gL0NGTSAvQUVTVjMgL0xlbmd0aCAzMiA+PiA+PiAvRmlsdGVyIC9TdGFuZGFyZCAvTGVuZ3RoIDI1NiAvTyA8NzUwZTdkMGM0YjYzMjUxZTdkYjc5OWUwNmUwZGQzNjdkNDAyNDBhMTgwNDM1M2ZjYWE5NGM3M2JlZTFhZDQ0M2NmODNkMDJkMzNiZWUxMTBlZDRlYTE5ZjlhZDA3ZGZmPiAvT0UgPDNiNGU1YzQwYTE5YTE5YWViZjYyNjJmOTVjZTQxYWE4N2Q4MjUyYTEyMzRlOTRmNTNmYjYwNDJjZTgzMWEwODI+IC9QIC00IC9QZXJtcyA8ZmRiMTY5ZWQ0ZGMwMmU4MjcwNmExNDE5ODRjZjkzNzk+IC9SIDYgL1N0bUYgL1N0ZENGIC9TdHJGIC9TdGRDRiAvVSA8ZWNjZjNlMTFlNjUwM2EyYzRjNzRjOWM0MGEyY2E4NzQ5OWU3ZjgxNzViZTdjYjYwMThiNDE3YjRhMWZlM2IxOTYwMDEyZmY1MTlkODhiNjU4OWRkYjg2NzczNDE3MjU3PiAvVUUgPDM5OGZmMWMyYzJkZmUwYjMzZjZkYjE4ZTRkZjg2N2ZlMmEzNWQyOTg5MTQyOWY1ZDhkMzYxYmVlY2FiMmIyNWQ+IC9WIDUgPj4KZW5kb2JqCnhyZWYKMCA3CjAwMDAwMDAwMDAgNjU1MzUgZiAKMDAwMDAwMDAxNSAwMDAwMCBuIAowMDAwMDAwMTMwIDAwMDAwIG4gCjAwMDAwMDAxODkgMDAwMDAgbiAKMDAwMDAwMDMxNyAwMDAwMCBuIAowMDAwMDAwNDY3IDAwMDAwIG4gCjAwMDAwMDA1MzcgMDAwMDAgbiAKdHJhaWxlciA8PCAvUm9vdCAxIDAgUiAvU2l6ZSA3IC9JRCBbPDYwZmZhMmUwZGU4ZDc4NmQ5Y2UxYjJiOWFlZDlmNjUxPjw2MGZmYTJlMGRlOGQ3ODZkOWNlMWIyYjlhZWQ5ZjY1MT5dIC9FbmNyeXB0IDYgMCBSID4+CnN0YXJ0eHJlZgoxMDg0CiUlRU9GCg=='
/** The first half of a book, as a download that stopped leaves it. */
export const halfOf = (base64: string) => Buffer.from(base64, 'base64').subarray(0, Buffer.from(base64, 'base64').length / 2).toString('base64')

/** The PDFs of a folder of this computer (`FAKE_PDFS`), to look at real ones: forms, scans, long books. */
export function ownPdfs(folder = process.env.FAKE_PDFS): Record<string, { base64: string }> {
  if (!folder) return {}
  const names = readdirSync(folder).filter((name) => name.endsWith('.pdf'))
  return Object.fromEntries(names.map((name) => [`docs/${name}`, { base64: readFileSync(join(folder, name)).toString('base64') }]))
}
