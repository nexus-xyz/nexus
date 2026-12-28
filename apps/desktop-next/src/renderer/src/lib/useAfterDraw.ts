import { useDeferredValue } from 'react'

/**
 * False in a view's first draw, true right after. What only shows on hover waits for it: a list that scrolls fast
 * draws its rows without it, and a row that is gone again by then never pays for it.
 */
export const useAfterDraw = (): boolean => useDeferredValue(true, false)
