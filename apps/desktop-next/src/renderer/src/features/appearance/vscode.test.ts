import { expect, it } from 'vitest'
import { fromVsCode, isVsCode, plainJson } from './vscode'

const read = (text: string) => {
  const theme: unknown = JSON.parse(plainJson(text))
  if (!isVsCode(theme)) throw new Error('not one')
  return fromVsCode(theme)
}

it('reads a theme with comments and commas, over its own background, and leaves words in strings alone', () => {
  const { name, dark, light } = read(`// A theme
    { "name": "Night // Sea", "type": "dark", /* its colors */ "colors": {
      "editor.background": "#102030", "editor.foreground": "#ffffff", "list.hoverBackground": "#ffffff80", "button.background": "#8db4da", "button.foreground": "#0f1720",
    }, }`)
  expect(name).toBe('Night  Sea')
  expect(light).toBeUndefined()
  expect(dark).toMatchObject({ 'nx-bg': '#102030', 'nx-fg': '#ffffff', 'nx-hover': '#889098', 'nx-primary': '#8db4da', 'nx-on-primary': '#0f1720' })
})

it('brings text that is too faint closer to the body, and drops a button nobody can read', () => {
  const { light } = read('{"type":"light","colors":{"editor.background":"#ffffff","editor.foreground":"#000000","descriptionForeground":"#cccccc","button.background":"#dddddd","button.foreground":"#ffffff"}}')
  expect(light).toMatchObject({ 'nx-fg-muted': '#525252', 'nx-primary': '#000000', 'nx-on-primary': '#ffffff' })
})

it('takes no theme whose text cannot be read, or whose colors are in another file', () => {
  expect(() => read('{"colors":{"editor.background":"#222222","editor.foreground":"#333333"}}')).toThrow('too faint')
  expect(() => read('{"include":"./base.json","colors":{}}')).toThrow('another file')
  expect(() => read('{"colors":{}}')).toThrow('no supported colors')
})
