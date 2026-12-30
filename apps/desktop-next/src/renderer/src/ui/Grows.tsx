import { Component, createRef, type ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { growFrom } from './motion'

// A box that takes the height of what is in it, and goes there softly when `of` changes: a card that gets one more row.
//   <Grows of={rows.length}>…</Grows>
// Any other change of its height is there at once.

interface Props {
  of: string | number
  /** It takes the place of something this high, in px, and goes on from there. */
  from?: number
  className?: string
  children: ReactNode
}

// A class: only `getSnapshotBeforeUpdate` sees the page as it was just before React changes it.
export class Grows extends Component<Props> {
  private box = createRef<HTMLDivElement>()
  override getSnapshotBeforeUpdate(before: Props): number | null {
    // On its way it goes on from the height that it has.
    return before.of !== this.props.of && this.box.current && !document.hidden ? this.box.current.offsetHeight : null
  }
  override componentDidMount() {
    if (this.props.from !== undefined && this.box.current && !document.hidden) growFrom(this.box.current, this.props.from, 'flow')
  }
  override componentDidUpdate(_: Props, __: unknown, height: number | null) {
    const box = this.box.current
    if (height === null || !box) return
    box.getAnimations().forEach((one) => one.cancel())
    growFrom(box, height, 'flow')
  }
  override render() {
    return (
      <div ref={this.box} data-grows="" className={cn('overflow-clip [interpolate-size:allow-keywords]', this.props.className)}>
        {this.props.children}
      </div>
    )
  }
}
