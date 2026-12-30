import { expect, test } from 'vitest'
import { fromCatalog, themeName } from './catalogTheme'
import { manifest, refusal } from './palette'
import { checkLayout } from './themeRules'

const TABS = ['browser', 'changes', 'artifacts', 'agents', 'side-chat']
const BACKGROUND ={ kind: 'pixel-scene', scene: `sha256:${'a'.repeat(64)}`, mask: `sha256:${'b'.repeat(64)}`, size: [128, 72], horizon: 0.5, sky: ['#000000', '#ffffff'], clouds: 1, wind: 1 }

test('a catalog theme becomes the account form, and publishes back to the same colours', () => {
  const published = { dark: { main: '#14161A', text: '#e6e6e6', primary: '#e6e6e6', 'on-primary': '#14161a', terminal: '#000000', 'swipe-1': '#123456' } }
  const theme = fromCatalog('Ink', published)
  expect(theme).toEqual({ version: 1, name: 'Ink', dark: { 'nx-bg': '#14161a', 'nx-fg': '#e6e6e6', 'nx-primary': '#e6e6e6', 'nx-on-primary': '#14161a', 'nx-terminal': '#000000' } })
  expect(manifest(theme)).toEqual({ dark: { main: '#14161a', text: '#e6e6e6', primary: '#e6e6e6', 'on-primary': '#14161a' } })
})

test('a catalog theme the rules refuse is not installed', () => {
  expect(() => fromCatalog('Low', { light: { main: '#ffffff', text: '#fefefe' } })).toThrow('too hard to read')
  expect(() => fromCatalog('None', {})).toThrow("Nexus can't use this theme")
})

test('its layout and background come along, as the rules keep them', () => {
  const theme = fromCatalog('Dusk', { dark: { main: '#14161a', text: '#e6e6e6' }, layout: { sidePane: { tabs: TABS } }, background: { ...BACKGROUND, sky: ['#000000', '#FFFFFF'] } })
  expect(theme.background).toEqual(BACKGROUND)
  expect(refusal(theme)).toBeUndefined()
  expect(checkLayout(theme)).toMatchObject({ tools: TABS })
})

test('a background the rules refuse refuses the theme, as Gateway would', () => {
  expect(() => fromCatalog('Dusk', { dark: { main: '#14161a', text: '#e6e6e6' }, background: { ...BACKGROUND, wind: 2 } })).toThrow('(bad_motion at background.wind)')
  expect(refusal({ version: 1, name: 'Dusk', dark: { 'nx-bg': '#14161a' }, background: { ...BACKGROUND, shader: 'x' } })).toBe("Nexus can't use the background in this theme. (bad_background at background.shader)")
})

test("a title becomes a name the rules take", () => {
  expect(themeName('Ink')).toBe('Ink')
  expect(themeName('  ★ Dusk / Meadow!  ')).toBe('Dusk Meadow')
  expect(themeName('<>')).toBe('Installed theme')
  expect([...themeName('a'.repeat(80))]).toHaveLength(40)
})
