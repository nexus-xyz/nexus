import { type SyntheticEvent, useState } from 'react'
import { put } from '../layout'

// A row is drawn again each time it comes back into the list, and a picture has no height until it is decoded. The
// row would shrink and grow again, and move what is on screen.
const heights = new Map<string, number>()
export const PICTURES = 500

/** Names a picture without holding its bytes. */
export const mark = (data: string) => data.length + ':' + data.slice(-64)

export const heldHeight = (name: string) => heights.get(name)

/** For an `img`: the height it had the last time, until it has loaded. */
export function useHeldHeight(name: string) {
  const [height, setHeight] = useState(() => heights.get(name))
  return {
    style: height ? { minHeight: height } : undefined,
    onLoad(event: SyntheticEvent<HTMLImageElement>) {
      const image = event.currentTarget
      image.style.minHeight = ''
      put(heights, name, image.offsetHeight, PICTURES)
      setHeight(undefined)
    },
  }
}
