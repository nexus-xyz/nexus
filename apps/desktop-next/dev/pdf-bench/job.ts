export interface Job {
  kind: 'baseline' | 'micro' | 'transport' | 'open' | 'render' | 'compute' | 'parallel' | 'indexEqual' | 'text' | 'quick' | 'viewer' | 'book' | 'reader' | 'blank' | 'vector' | 'park'
  process?: boolean
  resume?: { page: number; down: number }
  /** `park`: read the whole book first, and come back. */
  fling?: boolean
  /** `park`: rest in the page itself: the book closes and its picture stays. Without it, the reader is a process of its own. */
  inPlace?: boolean
  canvasControl?: boolean
  timeout?: number
  path: string
  label?: string
  runs?: number
  step?: number
  zoomStep?: number
  theme?: 'light' | 'dark' | 'sepia'
  quick?: boolean
  reopen?: boolean
  pass?: 'cold' | 'warm'
  marks?: boolean
  snapshot?: boolean
  disableLayers?: boolean
  disableFontFace?: boolean
  hwa?: boolean
  rw?: boolean
  /** Read the text in the reader's own workers. */
  pool?: boolean
  text?: boolean
  viewW?: number
  buffer?: number
  footprint?: boolean
  /** `reader`: write down what the memory is made of. It stops the reader for seconds: no time of such a run counts. */
  explain?: boolean
  /** `reader`: rest the pointer on the row first, for `hoverMs`. */
  hover?: boolean
  hoverMs?: number
  /** `reader`: go on looking at the memory for a minute and a half after the close. */
  settle?: boolean
  /** `reader`: how long the made-up engine takes for one answer. */
  engineMs?: number
}
