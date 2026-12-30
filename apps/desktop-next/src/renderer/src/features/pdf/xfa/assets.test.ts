import { expect, it } from 'vitest'
import { BundledAssets } from './assets'

it('reads bundled fonts, character maps and decoders without fetching a URL', async () => {
  const assets = new BundledAssets()
  for (const filename of ['LiberationSans-Regular.ttf', 'Adobe-Japan1-0.bcmap', 'openjpeg.wasm']) {
    const bytes = await assets.fetch({ filename })
    expect(bytes.byteLength).toBeGreaterThan(0)
  }
  await expect(assets.fetch({ filename: 'https://example.org/font.ttf' })).rejects.toThrow()
})
