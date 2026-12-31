import { GatewayError } from '../../gateway'
import { defineRest } from '../api'
import { num, obj, str } from '../read'
import type { Choices } from '../colours'

const path = '/v1/theme'
function choices(value: unknown): Choices {
  const data = obj(value)
  if (typeof data.version !== 'number' || !Number.isSafeInteger(data.version) || !str(data.selected) || !Array.isArray(data.imported))
    throw new Error('Refresh to check your themes.')
  return { selected: str(data.selected), version: data.version, imported: data.imported }
}

const code = (error: unknown) => (error instanceof GatewayError ? error.code : null)
const status = (error: unknown) => (error instanceof GatewayError ? error.status : -1)

/** Gateway's refusals of a background's picture (`POST /v1/profile/assets`), in the words the page shows. */
const UPLOAD: Record<string, string> = {
  invalid_asset: "This file isn't a whole PNG picture. Choose another one.",
  unsupported_asset_type: 'Choose a PNG picture.',
  asset_size_out_of_range: 'A background is 64×64 to 512×288 pixels. Choose a smaller or cleaner picture.',
  request_too_large: 'This picture is over 1 MB. Choose a smaller or simpler one.',
  catalog_assets_full: 'You have uploaded as many pictures as Nexus keeps for you.',
  person_required: 'Sign in with your own account to publish a background.',
  no_personal_org: 'Your account has no profile to publish from yet.',
}
function uploading(error: unknown) {
  const words = UPLOAD[code(error) ?? '']
  return words ? new Error(words, { cause: error }) : error
}

/** Base64 as bytes. */
function bytesOf(base64: string): Uint8Array {
  const text = atob(base64)
  const bytes = new Uint8Array(text.length)
  for (let at = 0; at < text.length; at++) bytes[at] = text.charCodeAt(at)
  return bytes
}

export default defineRest<'colours'>({
  'colours.read': (_, rest) => rest.get(path).then(choices).catch(() => null),
  'colours.save': async ({ selected, imported, version }, rest) =>
    choices(await rest.put(path, { selected, imported }, { 'if-match': `"${version}"` })),
  'colours.publish': async (asked, rest) => {
    const publish = async (item: typeof asked) => {
      try {
        return obj(await rest.post('/v1/profile/items', { ...item, visibility: 'public', kind: 'theme' }))
      } catch (error) {
        // Published before under this name: this is its next version.
        if (status(error) !== 409) throw error
        const { title, summary, manifest } = item
        return obj(await rest.patch(`/v1/profile/items/${encodeURIComponent(item.slug)}`, { title, summary, manifest }))
      }
    }
    let item = asked
    let saved
    try {
      try {
        saved = await publish(item)
      } catch (error) {
        // A name Gateway keeps for its own pages.
        if (code(error) !== 'catalog_slug_reserved') throw error
        item = { ...item, slug: `${item.slug.slice(0, 42)}-theme` }
        saved = await publish(item)
      }
    } catch (error) {
      if (code(error) === 'catalog_asset_unknown') throw new Error("Nexus doesn't have this theme's background pictures. Add the background again, then publish.", { cause: error })
      throw error
    }
    if (saved.slug !== item.slug) throw new Error('Check your published themes.')
    return { handle: str(saved.handle), slug: item.slug }
  },
  'colours.asset': async ({ png }, rest) => {
    let answer
    try {
      answer = obj(await rest.upload('/v1/profile/assets', bytesOf(png), 'image/png'))
    } catch (error) {
      // A Gateway that keeps no pictures yet: the caller keeps them on this computer.
      if (status(error) === 404 && !UPLOAD[code(error) ?? '']) return null
      throw uploading(error)
    }
    const [asset, width, height] = [str(answer.asset), num(answer.width), num(answer.height)]
    if (!/^sha256:[0-9a-f]{64}$/.test(asset) || !width || !height) throw new Error("Nexus didn't keep the picture. Try again.")
    return { asset: asset as `sha256:${string}`, width, height }
  },
})
