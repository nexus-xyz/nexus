import { ghostOf, motion } from './motion'

// How the microphone turns into the voice and its Stop, and back. They are of another width: the room grows from its
// right edge, the old one fades in it, and the button with `data-morph` goes from its old place to its new one.

const shapeIn = (box: HTMLElement) => box.querySelector<HTMLElement>(':scope > :not([data-ghost])')
const markIn = (box: HTMLElement) => shapeIn(box)?.querySelector<HTMLElement>('[data-morph]')

/** Takes the old one's picture before it goes. Call what it answers when the new one is there. */
export function morph(box: HTMLElement): (() => void) | undefined {
  const old = shapeIn(box)
  if (!old) return
  const ghost = ghostOf(old)
  // The copy of a canvas is empty.
  const drawn = old.querySelectorAll('canvas')
  ghost.querySelectorAll('canvas').forEach((one, n) => drawn[n]!.width && one.getContext('2d')?.drawImage(drawn[n]!, 0, 0))
  // One that is still on its way goes on from where it is.
  const width = box.offsetWidth
  const from = markIn(box)?.getBoundingClientRect().right
  return () => {
    box.getAnimations().forEach((one) => one.cancel())
    box.querySelectorAll(':scope > [data-ghost]').forEach((one) => one.remove())
    const move = motion('move', box)
    const swap = motion('swap', box)
    shapeIn(box)?.animate([{ opacity: 0 }, { opacity: 1 }], swap)
    if (!move.duration) return
    const mark = markIn(box)
    if (mark && from !== undefined) mark.animate([{ translate: `${from - mark.getBoundingClientRect().right}px` }, { translate: '0' }], move)
    box.animate([{ width: `${width}px`, overflow: 'clip' }, { width: `${box.offsetWidth}px`, overflow: 'clip' }], move)
    ghost.classList.add('absolute', 'right-0')
    box.append(ghost)
    const gone = () => ghost.remove()
    ghost.animate([{ opacity: 1 }, { opacity: 0 }], { ...swap, fill: 'forwards' }).finished.then(gone, gone)
  }
}
