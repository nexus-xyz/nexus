import type { WebFrameMain } from 'electron'
import code from '@shared/page-pointing.js?raw'

// "Comment on a part of the page": the frame of an open artifact gets the app's script that says which part of a doc
// or a site was pressed. Only this script, only in a frame of the page that asks, and only when a person asked.

const plain = (address: string) => address.split('#')[0]

/** False: there is no such frame, or it took no script. */
export async function pointIn(page: Pick<WebFrameMain, 'frames'> | null, address: unknown): Promise<boolean> {
  if (typeof address !== 'string' || !address.startsWith('https://')) return false
  const frame = page?.frames.find(({ url }) => plain(url) === plain(address))
  if (!frame) return false
  return frame.executeJavaScript(code).then(
    () => true,
    () => false,
  )
}
