import { Children, isValidElement, type ReactNode, Suspense, useEffect } from 'react'
import { idle } from '@/lib/idle'

// The rule of all that opens: no box before its content. It has two halves, and each box of ui/ has both.

/**
 * What opens shows with all that is in it, or not yet: while the code of its content loads, `data-coming` keeps the box
 * out of sight (`animate-pop` and its like in tokens.css). An empty box that jumps to its size a moment later is a flicker.
 * A `<Suspense>` with no fallback inside of it would show that empty box after all: eslint knows.
 */
export const Comes = ({ children }: { children: ReactNode }) => <Suspense fallback={<i data-coming hidden />}>{children}</Suspense>

type Load = () => Promise<unknown>
/** The parts (`part` in models/registry) in what a box will show, as far as it is written there. */
function partsIn(children: ReactNode, found: Load[] = []): Load[] {
  Children.forEach(children, (one) => {
    if (!isValidElement<{ children?: ReactNode }>(one)) return
    const { load } = one.type as { load?: Load }
    if (load) found.push(load)
    if (typeof one.props.children !== 'function') partsIn(one.props.children, found)
  })
  return found
}
export const getParts = (children: ReactNode) => partsIn(children).forEach((load) => void load().catch(() => {}))

/** Gets the code of what a closed box will show, when the app is idle: its button is on the screen, so a press can come. */
export function useAhead(children: ReactNode) {
  useEffect(() => {
    if (partsIn(children).length) void idle().then(() => getParts(children))
    // Once: a part that is there stays.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
}
