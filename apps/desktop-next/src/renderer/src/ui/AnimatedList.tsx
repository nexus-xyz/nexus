import { Children, Component, createRef, type ElementType, type HTMLAttributes, isValidElement, type ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { motion, type Places, placesOf, settle } from './motion'

// A list whose rows arrive, leave and change place in view. Each child is one element with a `key`.
//   <AnimatedList as="ul">{rows.map((row) => <li key={row.id}>…</li>)}</AnimatedList>
// It measures only when the keys change, moves with `translate` alone, and does nothing for more than 80 rows. Not for a
// list with virtual rows, and not for a transcript.
//
// What its children hold can change their height too, and then the ones below move: `of` says what they hold, in a word
// that changes when it does. `still` is for a change that the person types, such as a search. `from`: where the rows come
// from, in a word. When that is another, all of them are there at once: a list that arrives is no change of a list. `ground`: what the list lies
// on, a colour of tokens.css. With it a row that goes up past another covers it, and their words never cross.

type Props = HTMLAttributes<HTMLElement> & { as?: ElementType; of?: string; still?: boolean; from?: string; ground?: string; children: ReactNode }

/** With more room than this made or taken, such as by "Show 40 more", the rest is there at once: it would fly over the new rows. */
const NEAR = 160

const keysOf = (children: ReactNode) => Children.toArray(children).map((one) => (isValidElement(one) ? one.key : '')).join('\n')

/** The rows that went up past another are solid and on top until they are there, with the fill that they have. */
function cover(list: HTMLElement, before: Places, ground: string) {
  const move = motion('move', list)
  if (!move.duration) return
  const rows = [...placesOf(list)].flatMap(([row, now]) => (before.has(row) ? [{ row, was: before.get(row)!.top, now: now.top }] : []))
  for (const { row, was, now } of rows) {
    if (!rows.some((other) => other.was < was && other.now > now)) continue
    const fill = getComputedStyle(row).backgroundColor
    const solid = { zIndex: 1, backgroundColor: ground, backgroundImage: `linear-gradient(${fill}, ${fill})` }
    row.animate([solid, solid], move)
  }
}

// A class: only `getSnapshotBeforeUpdate` sees the page as it was just before React changes it.
export class AnimatedList extends Component<Props> {
  private list = createRef<HTMLElement>()
  /** What waits for the next picture: where the rows were in the last one, and whether only their heights changed since. */
  private waits?: { places: Places; heights: boolean }
  /** Only the heights changed, not which children there are. */
  private heights = false
  private frame = 0
  override getSnapshotBeforeUpdate(before: Props): Places | null {
    const { children, of, still, from } = this.props
    // What was on its way to be moved is part of another list now.
    if (before.from !== from || still) this.drop()
    if (!this.list.current || still || before.still || before.from !== from || before.children === children) return null
    const same = keysOf(before.children) === keysOf(children)
    if (same && before.of === of) return null
    this.heights = same
    return placesOf(this.list.current)
  }
  override componentDidUpdate(_: Props, __: unknown, places: Places | null) {
    // A hidden window draws no picture, so nothing moves in it.
    if (!places || !this.list.current || document.hidden) return
    this.waits = { places: this.waits?.places ?? places, heights: this.heights && (this.waits?.heights ?? true) }
    // Just before the next picture, so nobody sees a row at its new place first. The page is measured once then, apart
    // from the drawing, and not again for each change that comes until then.
    this.frame ||= requestAnimationFrame(() => {
      const [list, waits] = [this.list.current, this.waits]
      this.drop()
      if (!list || !waits) return
      settle(list, waits.places, { most: waits.heights ? NEAR : undefined })
      if (this.props.ground) cover(list, waits.places, this.props.ground)
    })
  }
  override componentWillUnmount() {
    this.drop()
  }
  private drop() {
    cancelAnimationFrame(this.frame)
    this.frame = 0
    this.waits = undefined
  }
  override render() {
    const { as: As = 'div', of, still, from, ground, className, children, ...rest } = this.props
    return (
      <As ref={this.list} className={cn('relative', className)} {...rest}>
        {children}
      </As>
    )
  }
}
