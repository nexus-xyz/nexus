// What pdf.js needs for some files: tables of old Asian encodings, stand-ins for the fonts a PDF may leave out, and
// the readers of scans. They come with the app, and each loads when a file asks for it.

const urls = import.meta.glob<string>(['../../../../node_modules/pdfjs-dist/cmaps/*.bcmap', '../../../../node_modules/pdfjs-dist/standard_fonts/*.{pfb,ttf}', '../../../../node_modules/pdfjs-dist/wasm/*.wasm'], { query: '?url&no-inline', import: 'default' })
const byName = new Map(Object.entries(urls).map(([path, url]) => [path.slice(path.lastIndexOf('/') + 1), url]))

export class Assets {
  async fetch({ filename }: { filename: string }): Promise<Uint8Array> {
    const url = byName.get(filename)
    if (!url) throw new Error(`No ${filename} in the app.`)
    const answer = await fetch(await url())
    if (!answer.ok) throw new Error(`${filename} did not load.`)
    return new Uint8Array(await answer.arrayBuffer())
  }
}
