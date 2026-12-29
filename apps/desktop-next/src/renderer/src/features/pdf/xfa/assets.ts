const assets = import.meta.glob<string>([
  '../../../../../../node_modules/pdfjs-dist/cmaps/*.bcmap',
  '../../../../../../node_modules/pdfjs-dist/standard_fonts/*.{ttf,pfb}',
  '../../../../../../node_modules/pdfjs-dist/wasm/{jbig2,openjpeg,qcms_bg}.wasm',
], { query: '?url&inline', import: 'default', eager: true, exhaustive: true })
const byName = new Map(Object.entries(assets).map(([path, data]) => [path.split('/').pop(), data]))

export class BundledAssets {
  async fetch({ filename }: { filename: string }) {
    const data = byName.get(filename)
    if (!data?.startsWith('data:')) throw new Error('Missing PDF asset')
    return Uint8Array.from(atob(data.slice(data.indexOf(',') + 1)), (char) => char.charCodeAt(0))
  }
}
