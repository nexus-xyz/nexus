import { Component, createRef, type ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { motion } from './motion'

// One thing that takes another's place: a number that counts, "Copy" that becomes "Copied", an icon that changes. `of`
// says what it is now: the swap runs when that changes, and not when the parent draws again.
//   <Swap of={count}>{count}</Swap>

interface Props {
  of: string | number | boolean | undefined
  children: ReactNode
  className?: string
  /** It takes the room that is left in a row, and cuts what is too long, as a line of text does. */
  line?: boolean
  /** It blurs a little on the way: for a few words that say how something goes on. */
  soft?: boolean
}

export class Swap extends Component<Props> {
  private box = createRef<HTMLSpanElement>()
  override getSnapshotBeforeUpdate(before: Props) {
    return before.of !== this.props.of ? (this.box.current?.firstElementChild?.cloneNode(true) as HTMLElement | undefined) : null
  }
  /** What was there in the last picture, until the next one. */
  private was?: HTMLElement
  private frame = 0
  override componentDidUpdate(_: Props, __: unknown, was: HTMLElement | null | undefined) {
    // A hidden window draws no picture, so nothing moves in it.
    if (!was || document.hidden) return
    this.was ??= was
    // Just before the next picture: the page is measured once then, apart from the drawing (AnimatedList does the same).
    this.frame ||= requestAnimationFrame(() => {
      const was = this.was
      this.drop()
      if (was) this.swap(was)
    })
  }
  override componentWillUnmount() {
    this.drop()
  }
  private drop() {
    cancelAnimationFrame(this.frame)
    this.frame = 0
    this.was = undefined
  }
  private swap(was: HTMLElement) {
    const box = this.box.current
    const now = box?.firstElementChild
    if (!now) return
    // A swap in the middle of another starts over from the last thing: only one goes at a time.
    box.querySelectorAll('[data-ghost]').forEach((one) => one.remove())
    const travels = motion('move', box).duration > 0
    now.getAnimations().forEach((one) => one.cancel())
    const soft = travels && this.props.soft
    const blur = soft && { filter: 'blur(4px)' }
    now.animate([{ opacity: 0, ...(travels && { translate: '0 4px' }), ...blur }, { opacity: 1, ...(blur && { filter: 'blur(0px)' }) }], motion(soft ? 'blend' : 'swap', box))
    const out = motion(soft ? 'blend' : 'swap-out', box)
    if (!out.duration) return
    was.dataset.ghost = ''
    was.setAttribute('aria-hidden', 'true')
    was.style.position = 'absolute'
    if (this.props.line) was.style.maxWidth = '100%'
    // A press on it is for what took its place, such as Stop where Send was.
    was.style.pointerEvents = 'none'
    box.append(was)
    const gone = () => was.remove()
    was.animate([{ opacity: 1 }, { opacity: 0, translate: '0 -4px', ...blur }], { ...out, fill: 'forwards' }).finished.then(gone, gone)
  }
  override render() {
    const { line, className, children } = this.props
    return (
      <span ref={this.box} className={cn('relative items-center', line ? 'flex w-full min-w-0' : 'inline-flex', className)}>
        <span className={cn('items-center gap-[inherit]', line ? 'flex min-w-0' : 'inline-flex')}>{children}</span>
      </span>
    )
  }
}
