import { ghostOf, fadeOut, motion, travels } from './motion'

// Send on New session: the message box goes to the foot of the session, and the words go from the box to their place as
// a message. Both pages are drawn as they are at rest, and only transforms bring them there.

const shown = () => document.querySelector<HTMLElement>('[data-view]:not([inert])')
/** Where the first letter of a box stands. */
function letterOf(node: HTMLElement) {
  const { left, top } = node.getBoundingClientRect()
  const { paddingLeft, paddingTop } = getComputedStyle(node)
  return { x: left + parseFloat(paddingLeft), y: top + parseFloat(paddingTop) }
}
/** Pages that need this long to be there are there with no motion, in frames and in ms: a hidden window draws none. */
const FRAMES = 6
const LATE = 300

/** Call it before the view changes. */
export function takeOff() {
  const page = shown()
  const box = page?.querySelector<HTMLElement>('[data-shell]')
  const field = box?.querySelector<HTMLElement>('textarea')
  // A hidden window draws no frames.
  if (!page || !box || !field || document.hidden || !travels()) return
  const [from, letter] = [box.getBoundingClientRect(), letterOf(field)]
  // What stood over the box fades where it was: it is not part of the session.
  const title = page.querySelector<HTMLElement>('[data-title]')
  if (title) {
    const { left, top, width, height } = title.getBoundingClientRect()
    const ghost = ghostOf(title)
    Object.assign(ghost.style, { position: 'fixed', margin: '0', left: `${left}px`, top: `${top}px`, width: `${width}px`, height: `${height}px` })
    document.body.append(ghost)
    fadeOut(ghost, 'quick')
  }
  let left = FRAMES
  const pressed = performance.now()
  const land = () => {
    if (performance.now() - pressed > LATE) return
    const page = shown()
    const said = page?.querySelector<HTMLElement>('[data-said]')
    const shell = page?.querySelector<HTMLElement>('[data-shell]')
    if (!page || !said || !shell || shell === box) return void (--left > 0 && requestAnimationFrame(land))
    const to = shell.getBoundingClientRect()
    shell.animate([{ translate: `${from.left - to.left}px ${from.top - to.top}px` }, { translate: '0px 0px' }], motion('panel'))
    // A notice that comes over the box meanwhile is passed, not covered with.
    Object.assign(shell.style, { position: 'relative', zIndex: '1' })
    // What it says while it is empty comes a little after the words left.
    shell.querySelector('textarea')?.animate([{ opacity: 0 }, { opacity: 1 }], motion('quick'))
    const at = letterOf(said)
    // The words go over the box, not under it.
    const list = said.closest<HTMLElement>('[data-list]')
    if (list) list.style.zIndex = '2'
    // They were there all along: the line does not come in as a new one.
    for (let one = said.parentElement; one && one !== list; one = one.parentElement) one.getAnimations().forEach((its) => its.cancel())
    const flight = said.animate([{ translate: `${letter.x - at.x}px ${letter.y - at.y}px` }, { translate: '0px 0px' }], motion('panel'))
    const landed = () => {
      list?.style.removeProperty('z-index')
      for (const name of ['position', 'z-index']) shell.style.removeProperty(name)
    }
    flight.finished.then(landed, landed)
  }
  requestAnimationFrame(land)
}
