// A formula in a line of text may not break, and then it widens the whole notebook. CSS cannot tell that a block is too
// wide, and a scroll box on every block with a formula would cut what KaTeX draws below a line.
// A block with a direction of its own scrolls by itself: what it hides is on the side that the one around it cannot reach.
const BLOCKS = ':is(.prose > * > *, .prose [dir]):has(.katex:not(.katex-display *, table *))'

/** A ref for a text cell: marks its paragraphs, lists, quotes and headings that a formula makes too wide. */
export function wideFormulas(cell: HTMLElement | null) {
  if (!cell) return
  const mark = () => {
    const blocks = [...cell.querySelectorAll(BLOCKS)]
    // Read all, then write: else each block is laid out again.
    const wide = blocks.map((block) => block.scrollWidth > block.clientWidth)
    blocks.forEach((block, i) => block.toggleAttribute('data-wide-formula', wide[i]))
  }
  // The pane changes, the formulas come when the math library does, and their fonts after that.
  const size = new ResizeObserver(mark)
  size.observe(cell)
  const words = new MutationObserver(mark)
  words.observe(cell, { childList: true, subtree: true })
  document.fonts.addEventListener('loadingdone', mark)
  mark()
  return () => {
    size.disconnect()
    words.disconnect()
    document.fonts.removeEventListener('loadingdone', mark)
  }
}
