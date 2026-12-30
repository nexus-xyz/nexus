/* eslint-disable no-restricted-syntax -- These are themes: their colors are the data. */
import type { Palette } from '@shared/rest/colours'
import { worn } from './shades'

/** The themes that come with Nexus. A person's choice is kept by its `id`, on their account. */
export const BUILT_IN: readonly { id: string; theme: Palette }[] = [
  { id: 'graphite', theme: { version: 1, name: 'Graphite', dark: worn({ main: '#22211f', wall: '#1e1d1c', panel: '#252423', surface: '#2c2b29', text: '#dad7d2', muted: '#a8a49e', faint: '#8c8882', line: '#3a3835', primary: '#dad7d2', on: '#1e1d1c', chip: '#34322f', hover: '#302e2c', code: '#1e1d1c' }) } },
  { id: 'paper', theme: { version: 1, name: 'Paper', light: worn({ main: '#f7f4ee', wall: '#efebe4', panel: '#f4f1eb', surface: '#fbf9f5', text: '#26231f', muted: '#5e5850', faint: '#6f685e', line: '#ddd7cc', primary: '#26231f', on: '#fbf9f5', chip: '#e9e4da', hover: '#ece7df', code: '#f1ede5' }) } },
  { id: 'harbor', theme: { version: 1, name: 'Harbor', dark: worn({ main: '#121b25', wall: '#0f1720', panel: '#141e29', surface: '#1a2633', text: '#d5dee8', muted: '#9aabbd', faint: '#8597ab', line: '#243243', primary: '#8db4da', on: '#0f1720', chip: '#213042', hover: '#1e2c3c', code: '#0f1720' }) } },
]
