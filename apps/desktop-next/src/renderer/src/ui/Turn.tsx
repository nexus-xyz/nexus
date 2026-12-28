import { Component, createRef, type ReactNode, type RefObject } from 'react'
import { motion, unnamed } from './motion'

// A part of the window that turns to a place one step further in, such as Settings, and back. What comes covers what was
// there at once, and its contents come to rest over a few pixels: from the right on the way in, from the left on the way
// back. Nothing fades, so there is no moment with an empty window and none with two texts through each other.
//   <Turn deep={inSettings}>
//     <div inert={inSettings}>…</div>
//     {inSettings && <div>…</div>}
//   </Turn>
// One child at a time is not `inert`: that one is shown, and takes every press and key from the first moment. While its
// code still loads (`data-coming` in it), a picture of what was there stays over it. That is the old part itself, as React
// left it, so nothing in it is drawn again.

/** How far the contents move. */
const FAR = 8
/** The old one stays this long while the new one still loads. After that an empty place is the truth. */
const LOADS_MS = 250
/** After a change the window is at rest by now, and what makes the browser look at a whole side again costs no frame of it. */
export const RESTS_MS = 300

/** A side that goes, as it was in the last picture. */
interface Old {
  node: HTMLElement
  boxes: HTMLElement[]
  look: Partial<CSSStyleDeclaration>
  /** React takes these away with the part. */
  scrolled: (readonly [HTMLElement, number])[]
  move: ReturnType<typeof motion>
  /** Set by `keep`. */
  gone?(): void
}

/** What moves: a child that only groups others has no box of its own. */
const boxes = (node: HTMLElement) => (node.classList.contains('contents') ? ([...node.children] as HTMLElement[]) : [node])
const loads = (node: HTMLElement | undefined) => !!node?.querySelector('[data-coming]')

/** The old sides of this change that are not back in sight yet. */
const waiting = new Set<() => void>()
/**
 * The first in each `Turn`, so that it hears of a change before the parts that measure themselves. React has just hidden the
 * old side or taken it away. If the browser reads anything before it is back, it throws its layout away and makes it again:
 * that alone held the page for 30 ms.
 */
class First extends Component<{ deep: boolean }> {
  override componentDidUpdate() {
    for (const keep of waiting) keep()
    waiting.clear()
  }
  override render() {
    return null
  }
}

export class Turn extends Component<{ deep: boolean; at?: RefObject<HTMLDivElement | null>; className?: string; children: ReactNode }> {
  private box = this.props.at ?? createRef<HTMLDivElement>()
  private leaving?: { end(): void }
  /** The moves of the side that comes. */
  private coming: Animation[] = []

  private shown = () => ([...(this.box.current?.children ?? [])] as HTMLElement[]).find((one) => !one.inert)

  // All that is read of the page is read here, where nothing has changed yet.
  override getSnapshotBeforeUpdate(before: { deep: boolean }): Old | null {
    const node = before.deep !== this.props.deep && !document.hidden ? this.shown() : undefined
    if (!node) return null
    const all = boxes(node)
    const first = all[0]
    if (!first) return null
    // One of them can lie over the others, such as a button in a corner: it does not say how far down they go.
    const top = first.offsetTop
    const foot = Math.max(...all.map((one) => one.offsetTop + one.offsetHeight))
    const old: Old = {
      node,
      boxes: all,
      look: { flexDirection: first === node ? getComputedStyle(node).flexDirection : 'column', top: `${top}px`, left: `${first.offsetLeft}px`, width: `${first.offsetWidth}px`, height: `${foot - top}px` },
      scrolled: [...node.querySelectorAll<HTMLElement>('.scroll-y')].flatMap((one) => (one.scrollTop ? [[one, one.scrollTop] as const] : [])),
      move: motion('turn'),
    }
    waiting.add(() => this.keep(old))
    return old
  }

  /** Puts the old side back over the new one, if that is not here yet. Nothing here may read the page's sizes. */
  private keep(old: Old) {
    const { node } = old
    // The one that was leaving can be the one that comes now.
    this.leaving?.end()
    for (const move of this.coming.splice(0)) move.cancel()
    // What was there does not arrive again, now or when it comes back (tokens.css).
    node.dataset.back = ''
    if (!loads(this.shown())) return
    const kept = node.isConnected
    // React hides what it keeps, and once more when it has drawn it for the last time.
    const hidden = kept ? old.boxes.filter((one) => one.style.display === 'none') : []
    const show = () => hidden.forEach((one) => one.style.display === 'none' && one.style.removeProperty('display'))
    show()
    const hides = new MutationObserver(show)
    for (const one of hidden) hides.observe(one, { attributes: true, attributeFilter: ['style'] })
    Object.assign(node.style, { position: 'absolute', display: 'flex', pointerEvents: 'none', ...old.look })
    if (!kept) {
      unnamed(node)
      this.box.current!.append(node)
      for (const [one, top] of old.scrolled) one.scrollTop = top
    }
    old.gone = () => {
      hides.disconnect()
      if (!kept) return node.remove()
      node.removeAttribute('style')
      // It can be the one that is shown by now.
      if (node.inert) for (const one of hidden) one.style.setProperty('display', 'none', 'important')
    }
  }

  override componentDidUpdate(before: { deep: boolean }, _: unknown, old: Old | null) {
    if (before.deep === this.props.deep) return
    const now = this.shown()
    if (now && 'back' in now.dataset) setTimeout(() => now.inert || delete now.dataset.back, RESTS_MS)
    if (!old || !now || now === old.node) return old?.gone?.()
    const { gone, move } = old
    const go = () => {
      const far = this.props.deep ? FAR : -FAR
      if (move.duration) for (const one of boxes(now)) this.coming.push(one.animate([{ translate: `${far}px` }, { translate: '0px' }], move))
    }
    // After all of React's change, and before the next picture.
    if (!gone) return queueMicrotask(go)
    const end = () => {
      if (this.leaving !== leaving) return
      this.leaving = undefined
      watch.disconnect()
      clearTimeout(late)
      gone()
    }
    const leaving = (this.leaving = { end })
    const come = () => (end(), go())
    const watch = new MutationObserver(() => loads(now) || come())
    watch.observe(now, { childList: true, subtree: true })
    const late = setTimeout(come, LOADS_MS)
  }

  override componentWillUnmount() {
    this.leaving?.end()
  }

  override render() {
    return (
      <div ref={this.box} className={this.props.className}>
        <First deep={this.props.deep} />
        {this.props.children}
      </div>
    )
  }
}
