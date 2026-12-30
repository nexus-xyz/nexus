import { isDefaultInterface } from '@shared/defaultInterface'

/** What this window is for: the app itself, the Ask Nexus panel, or the Browser in a window of its own (src/main/windows.ts). */
export type SurfaceName = 'app' | 'panel' | 'browser'

const asked = typeof location === 'undefined' ? null : new URLSearchParams(location.search).get('surface')
export const surface: SurfaceName = asked === 'panel' || asked === 'browser' ? asked : 'app'

/** This window wears no color theme, layout or background of the person's while main holds the default interface for the run (src/main/defaultInterface.ts). */
export const defaultInterface = typeof location !== 'undefined' && isDefaultInterface(location.search)
