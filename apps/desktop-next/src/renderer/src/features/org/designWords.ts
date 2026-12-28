import type { DesignVariable } from '@shared/rest/org'

export const GROUPS: [string, DesignVariable['kind'][]][] = [
  ['Colors', ['color']],
  ['Sizes and spacing', ['length']],
  ['Fonts and the rest', ['font', 'other']],
]

/** The themes that have values, the usual one first. */
export const themesOf = (variables: DesignVariable[]) => [...new Set(variables.map((one) => one.selector))].sort((a, b) => Number(b === ':root') - Number(a === ':root'))

/** "Dark" of `[data-theme="dark"]` and of `.dark`. */
export function themeName(selector: string): string {
  if (selector === ':root') return 'Default'
  const name = /data-theme=["']?([^"'\]]+)/.exec(selector)?.[1] ?? selector.replace(/^\./, '')
  return name.charAt(0).toUpperCase() + name.slice(1)
}

/** A value that points to another one would take this app's color of that name, so it gets no patch. */
export const canDraw = (value: string) => !/var\(/i.test(value) && CSS.supports('color', value)
