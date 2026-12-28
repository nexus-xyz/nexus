import { Component, createRef, type ReactNode } from 'react'
import { ahead } from '@/models/registry'

/** Loads when the app is idle. Without it one takes the other's place at once. */
let morph: ((box: HTMLElement) => (() => void) | undefined) | undefined
ahead(async () => void ({ morph } = await import('@/ui/change')))

/** Two controls in one place: when `of` changes, the one that was there turns into the other (ui/change.ts). */
export class Morph extends Component<{ of: boolean; children: ReactNode }> {
  private box = createRef<HTMLSpanElement>()
  override getSnapshotBeforeUpdate = (before: { of: boolean }) => (before.of === this.props.of ? undefined : morph?.(this.box.current!)) ?? null
  override componentDidUpdate = (_: unknown, __: unknown, change: (() => void) | null) => change?.()
  override render = () => (
    <span ref={this.box} className="relative flex shrink-0 items-center justify-end">
      {this.props.children}
    </span>
  )
}
