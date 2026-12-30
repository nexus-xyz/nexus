import { readFileSync } from 'node:fs'
import dark from 'shiki/themes/github-dark.mjs'
import light from 'shiki/themes/github-light.mjs'
import { expect, it } from 'vitest'

const tokens = readFileSync('src/renderer/src/ui/tokens.css', 'utf8')
const css = readFileSync('src/renderer/src/features/notebook/code.css', 'utf8')
const ansi = readFileSync('src/renderer/src/features/notebook/output/ansi.ts', 'utf8')

function composite(colour: string, page: string, opacity: number) {
  return '#' + [1, 3, 5].map((at) => {
    const top = parseInt(colour.slice(at, at + 2), 16)
    const base = parseInt(page.slice(at, at + 2), 16)
    return Math.round(top * opacity + base * (1 - opacity)).toString(16).padStart(2, '0')
  }).join('')
}

function luminance(hex: string) {
  expect(hex).toMatch(/^#[\da-f]{6}$/i)
  const channel = (at: number) => {
    const c = parseInt(hex.slice(at, at + 2), 16) / 255
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
  }
  return 0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5)
}

function readable(ink: string, paper: string) {
  const a = luminance(ink)
  const b = luminance(paper)
  const ratio = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)
  expect.soft(ratio, ink + ' on ' + paper).toBeGreaterThanOrEqual(4.5)
}

for (const [theme, property, side] of [[light, '--sdm-c', 1], [dark, '--shiki-dark', 2]] as const) {
  const token = (name: string) => new RegExp(name + ': light-dark\\((#\\w+), (#\\w+)\\)').exec(tokens)![side]!

  it('keeps every ' + theme.name + ' foreground readable in code cells and Markdown fences', () => {
    const colours = new Set([theme.colors!['editor.foreground']!])
    for (const rule of theme.settings ?? theme.tokenColors!) {
      if (rule.settings.foreground) colours.add(rule.settings.foreground.toLowerCase())
    }

    // Check both directions. A theme update may remove an old colour or introduce a new low-contrast one.
    const replacements = new Map<string, string>()
    for (const [, key, from, to] of css.matchAll(/\[data-notebook-code\] span\[style\*="(--[\w-]+): (#[\da-f]+)" i\]\s*\{\s*\1: (\S+) !important;/gi)) {
      if (key !== property) continue
      expect(colours).toContain(from!)
      replacements.set(from!, to === 'var(--color-foreground)' ? token('--color-foreground') : to!)
    }
    for (const colour of colours) readable(replacements.get(colour) ?? colour, token('--color-well'))
  })

  it('keeps ANSI backgrounds visible and all text readable in ' + theme.name, () => {
    const page = token('--color-background')
    const inks = Array.from(ansi.matchAll(/'text-([\w-]+)'/g), ([, name]) =>
      token((tokens.includes('--text-color-' + name + ':') ? '--text-color-' : '--color-') + name))
    const fills = Array.from(ansi.matchAll(/'bg-([\w-]+)(?:\/(\d+))?'/g), ([, name, percent]) =>
      composite(token('--color-' + name), page, Number(percent ?? 100) / 100))
    expect(inks).toHaveLength(8)
    expect(fills).toHaveLength(8)
    expect.soft(fills).not.toContain(page)
    // A background can also appear without a foreground on stderr.
    for (const paper of [page, ...fills]) {
      for (const ink of [...inks, token('--color-muted-foreground')]) readable(ink, paper)
    }
  })

  it('keeps selected notebook text legible in ' + theme.name, () => {
    expect(css).toMatch(/\[data-notebook-code\] ::selection\s*\{\s*color: var\(--color-foreground\)/)
    readable(token('--color-foreground'), token('--selection'))
  })
}
