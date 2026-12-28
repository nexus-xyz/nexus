export interface TabPlace {
  /** The tab's left edge inside its list. */
  left: number
  /** The tab's width. */
  width: number
  /** The list's visible width. */
  view: number
  /** The most the list can scroll. */
  max: number
}

/** Where a row of tabs scrolls to bring the open one into the middle, or as near as it goes. */
export function scrollForTab({ left, width, view, max }: TabPlace): number {
  if (view <= 0 || max <= 0) return 0
  return Math.max(0, Math.min(max, left + width / 2 - view / 2))
}

/** Whether every tab is already in the row, so no side fades. */
export function tabsFit(needed: number, view: number): boolean {
  return view <= 0 || needed <= view + 1
}
