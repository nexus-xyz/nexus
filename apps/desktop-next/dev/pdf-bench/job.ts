export interface Job {
  kind: 'baseline' | 'micro' | 'transport' | 'open' | 'render' | 'compute' | 'parallel' | 'text' | 'quick' | 'viewer' | 'book' | 'vector' | 'park'
  host?: 'iframe' | 'view'
  resume?: { page: number; down: number }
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
  text?: boolean
  viewW?: number
  buffer?: number
  footprint?: boolean
}
