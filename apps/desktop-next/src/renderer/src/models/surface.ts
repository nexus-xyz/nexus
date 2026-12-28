/** What this window is for: the app itself, the Ask Nexus panel, or the Browser in a window of its own (src/main/windows.ts). */
export type SurfaceName = 'app' | 'panel' | 'browser'

const asked = typeof location === 'undefined' ? null : new URLSearchParams(location.search).get('surface')
export const surface: SurfaceName = asked === 'panel' || asked === 'browser' ? asked : 'app'
