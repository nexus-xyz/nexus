import { useLayoutEffect } from 'react'

// Motion that CSS cannot do alone: what React has already taken out of the page, and what changes place. Durations and
// curves are the named ones of tokens.css, so reduced motion holds here too.

export type Motion = 'press' | 'hover' | 'pop' | 'pop-out' | 'quick' | 'move' | 'reveal' | 'reveal-out' | 'flow' | 'blend' | 'panel' | 'panel-out' | 'turn' | 'swap' | 'swap-out' | 'toast-out'

/** `element.animate(frames, motion('move'))`: the duration and curve as tokens.css has them now. */
export function motion(name: Motion, at: Element = document.documentElement): { duration: number; easing: string } {
  const [, time, unit, easing] = /^\s*([\d.]+)(ms|s)\s+(.+)$/s.exec(getComputedStyle(at).getPropertyValue(`--${name}`)) ?? []
  return { duration: Number(time ?? 0) * (unit === 's' ? 1000 : 1), easing: easing?.trim() ?? 'linear' }
}

/** A ring that comes and goes around what has to be looked at. Nothing moves, so it holds with reduced motion too. */
export function draw(element: Element) {
  if (!element.childElementCount) return
  const none = { outline: '2px solid transparent', outlineOffset: '2px' }
  element.animate([none, { ...none, outlineColor: 'var(--color-primary)', offset: 0.2 }, { ...none, outlineColor: 'var(--color-primary)', offset: 0.7 }, none], { duration: 900 })
}

/** Whether things travel, or only fade. */
export const travels = () => motion('move').duration > 0

/** Makes an element that React took away a picture only: nothing finds it, reads it or presses it. */
export function unnamed(ghost: HTMLElement) {
  for (const one of [ghost, ...ghost.querySelectorAll<HTMLElement>('*')]) for (const name of ['id', 'role', 'aria-label', 'aria-labelledby', 'data-state', 'data-session', 'data-needs', 'data-away', 'data-view', 'draggable', 'autofocus', 'name']) one.removeAttribute(name)
  ghost.setAttribute('aria-hidden', 'true')
  ghost.dataset.ghost = ''
  ghost.inert = true
}

/** Such a picture of an element that stays, or that goes later. */
export function ghostOf(node: HTMLElement) {
  const ghost = node.cloneNode(true) as HTMLElement
  unnamed(ghost)
  // What it looks like is set by the animation from here on, not by its classes.
  ghost.style.transition = 'none'
  ghost.style.pointerEvents = 'none'
  return ghost
}

export const fadeOut = (ghost: HTMLElement, name: Motion, frame: Keyframe = {}, from = 1) => {
  const how = motion(name, ghost)
  const away = ghost.animate([{ opacity: from }, { opacity: 0, ...frame }], { ...how, fill: 'forwards' })
  // A hidden window runs no animation, and one that is stopped never finishes: it goes all the same.
  const gone = () => ghost.remove()
  away.finished.then(gone, gone)
  setTimeout(gone, Number(how.duration) + 500)
}

/**
 * Something that is unmounted to close it still leaves as what Radix closes does. For a part with a fixed or absolute
 * place. `how` is where it goes, besides away.
 */
export function useLeave(find: () => HTMLElement | null | undefined, name: Motion = 'pop-out', how: Keyframe = {}) {
  useLayoutEffect(() => {
    const node = find()
    if (!node) return
    const parent = node.parentElement
    return () => {
      if (node.dataset.state === 'closed') return // Radix has shown it out already.
      const from = Number(getComputedStyle(node).opacity)
      queueMicrotask(() => {
        // Still there: only its effects stopped, as in a view that is kept.
        if (node.isConnected || !parent?.isConnected || !motion(name).duration) return
        const ghost = ghostOf(node)
        parent.append(ghost)
        fadeOut(ghost, name, how, from)
      })
    }
    // `find` and `how` are written where they are used, and say the same each time.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [name])
}

/** More than this in one list, and it changes at once: each move is a layer to draw. */
const MANY = 80

/** Where the rows of a list were. `settle` after a change moves each from there to its new place. */
export type Places = Map<HTMLElement, { top: number; left: number; width: number; height: number }>

export function placesOf(list: HTMLElement, fixed = false): Places {
  const places: Places = new Map()
  if (list.childElementCount > MANY) return places
  // `offsetTop` is the place without the moves that still run, and those add up with the next.
  const [y, x] = fixed ? [list.offsetTop, list.offsetLeft] : [0, 0]
  for (const one of list.children) if (one instanceof HTMLElement && !('ghost' in one.dataset)) places.set(one, { top: y + one.offsetTop, left: x + one.offsetLeft, width: one.offsetWidth, height: one.offsetHeight })
  return places
}

/** Whether a place in `list` is within what its scrolling box shows, or half as much again around it. A move that nobody sees costs as much as any other. */
function inSight(list: HTMLElement): (place: { top: number; height: number }) => boolean {
  const view = list.closest('.scroll-y')?.getBoundingClientRect()
  if (!view) return () => true
  const from = view.top - list.getBoundingClientRect().top
  return ({ top, height }) => top + height > from - view.height / 2 && top < from + view.height * 1.5
}

/** Moves what stayed, fades in what is new, and shows out what went. `fixed`: the list itself grows from its foot. `most`: what would move further is there at once. */
export function settle(list: HTMLElement, before: Places, { fixed = false, most = Infinity } = {}) {
  if (before.size === 0) return
  const after = placesOf(list, fixed)
  // Another list in the same place, such as another project's: no motion.
  if (after.size === 0 ? before.size > 3 : ![...after.keys()].some((one) => before.has(one))) return
  const move = travels()
  const seen = inSight(list)
  const [moving, coming] = [motion('move', list), motion('pop', list)]
  for (const [row, now] of after) {
    const was = before.get(row)
    if (!seen(now) && !(was && seen(was))) continue
    if (!was) {
      row.animate([{ opacity: 0, ...(move && { translate: '0 -6px' }) }, { opacity: 1 }], coming)
      continue
    }
    const [x, y] = [was.left - now.left, was.top - now.top]
    // `add`: a second change on the way does not throw away the first, so a row never jumps.
    if (move && (x || y) && Math.abs(y) <= most) row.animate([{ translate: `${x}px ${y}px` }, { translate: '0px 0px' }], { ...moving, composite: 'add' })
  }
  const [y, x] = fixed ? [list.offsetTop, list.offsetLeft] : [0, 0]
  for (const [row, was] of before) {
    if (row.isConnected || !move || !seen(was)) continue
    const ghost = ghostOf(row)
    Object.assign(ghost.style, { position: 'absolute', margin: '0', top: `${was.top - y}px`, left: `${was.left - x}px`, width: `${was.width}px`, height: `${was.height}px` })
    list.append(ghost)
    fadeOut(ghost, 'swap-out')
  }
}

/** Slides an element from `x`, `y` px away to where it is now. A second one on the way adds up with the first. */
export function slideFrom(element: HTMLElement | null, x: number, y = 0, name: Motion = 'panel') {
  if (element && travels()) element.animate([{ translate: `${x}px ${y}px` }, { translate: '0px 0px' }], { ...motion(name), composite: 'add' })
}

/** What slides over text on the same ground covers it on the way, and is as clear as before at the end. */
export function coverWhile(element: HTMLElement | null, comes: boolean) {
  if (!element || !travels()) return
  const cover = 'var(--color-cover)'
  element.animate([{ background: cover }, { background: cover, offset: 0.7 }, { background: comes ? 'transparent' : cover }], motion(comes ? 'panel' : 'panel-out'))
}

/** What takes the place of another at once: it fades in, from `x`, `y` px away where things travel. `seen`: how much of it
 *  shows at once, for what must not leave a box empty while the computer is slow. */
export function comeFrom(element: HTMLElement, x: number, y = 0, seen = 0) {
  element.animate([{ opacity: seen, ...(travels() && { translate: `${x}px ${y}px` }) }, { opacity: 1 }], motion('pop'))
}

/** A box whose content is another now: it goes from the height it had to the one it has, also when more comes on the way.
 *  The box says `interpolate-size: allow-keywords`. */
export function growFrom(element: HTMLElement, height: number, name: Motion = 'panel') {
  if (!travels() || height === element.offsetHeight) return
  element.animate([{ height: `${height}px` }, { height: 'auto' }], motion(name))
}

/** Slides an element that closes `x` px away, then says so. Where nothing travels it fades. Answers how to take it back: that says how far it was. */
export function slideAway(element: HTMLElement, x: number, gone: () => void, name: Motion = 'panel-out'): () => number {
  const frames = travels() ? [{ translate: '0px 0px' }, { translate: `${x}px 0px` }] : [{ opacity: 1 }, { opacity: 0 }]
  const away = element.animate(frames, { ...motion(name), fill: 'forwards' })
  let back = false
  const end = () => void (back || gone())
  // A hidden window runs no animation.
  if (document.hidden) away.finish()
  away.finished.then(end, end)
  return () => {
    back = true
    const far = Number.parseFloat(getComputedStyle(element).translate) || 0
    away.cancel()
    return far
  }
}

/**
 * A row of a long list that something above it moved: it goes from `y` px away to where it is. It is solid on the way, so
 * what came in between shows as it uncovers it.
 */
export function glideFrom(row: HTMLElement, y: number) {
  if (!travels()) return
  slideFrom(row, 0, y, 'reveal')
  const ground = { backgroundColor: 'var(--color-cover)', boxShadow: '-24px 0 var(--color-cover), 24px 0 var(--color-cover)' }
  row.animate([ground, ground], motion('reveal', row))
}

/**
 * The bars of a page that slides from `x` px away (`slideFrom`), when its width changed by `by` px too. A bar has things
 * at both ends: here each end goes from where it was. Without `x` the page goes as its middle does.
 */
export function stretchFrom(bars: Iterable<HTMLElement>, by: number, name: Motion = 'panel', x = -by / 2) {
  if (!travels()) return
  const [from, to] = [{ marginLeft: `${-x}px`, marginRight: `${by + x}px` }, { marginLeft: '0px', marginRight: '0px' }]
  for (const bar of bars) bar.animate([from, to], { ...motion(name), composite: 'add' })
}

/** A drawing of lines draws itself, one line after the other from the outside in. Where nothing travels it only fades in. */
export function drawIn(box: HTMLElement) {
  if (!travels()) return comeFrom(box, 0)
  const { duration, easing } = motion('panel')
  ;[...box.querySelectorAll('path')].forEach((path, at) => {
    const length = path.getTotalLength()
    path.animate([{ strokeDasharray: `0 ${length}` }, { strokeDasharray: `${length} 0` }], { duration: duration * 3, delay: at * 45, easing, fill: 'backwards' })
  })
}

/** An element comes to its place from where `row` is, in a bow. Answers whether it flew: where nothing travels it fades in. */
export async function flyFrom(element: HTMLElement, row: Element, delay = 0): Promise<boolean> {
  if (!travels() || document.hidden) return (comeFrom(element, 0), false)
  const [from, to] = [row.getBoundingClientRect(), element.getBoundingClientRect()]
  const [x, y] = [from.left + from.width / 2 - to.left - to.width / 2, from.top + from.height / 2 - to.top - to.height / 2]
  const { duration, easing } = motion('panel')
  // Up first and then to its side: a straight line looks like a thing that is pulled.
  const frames = [
    { translate: `${x}px ${y}px`, scale: 1, opacity: 1 },
    { translate: `${x * 0.62}px ${y * 0.3}px`, scale: 1.25, opacity: 1, offset: 0.45 },
    { translate: '0px 0px', scale: 1, opacity: 1 },
  ]
  try {
    await element.animate(frames, { duration: duration * 2, delay, easing, fill: 'backwards' }).finished
    return true
  } catch {
    return false
  }
}
