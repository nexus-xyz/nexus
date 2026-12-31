import katex from 'katex'
import { find, hastToReact, svg as every } from 'property-information'
import { expect, it } from 'vitest'
import { svg } from './svg-names'

/** What React hears, as `hast-util-to-jsx-runtime` works it out. */
function said(schema: typeof every, name: string) {
  const { space, property, attribute, spaceSeparated } = find(schema, name)
  return { name: space ? (hastToReact[property] ?? property) : attribute, spaceSeparated: !!spaceSeparated }
}

it('names each attribute of a formula as the whole table does', () => {
  const formulas = String.raw`\sqrt{x} \sqrt[3]{\frac{a}{b}} \overbrace{abc}^{n} \underbrace{abc} \widehat{abc} \widetilde{abc} \overrightarrow{AB} \xrightarrow[under]{over} \xleftrightarrow{abc} \cancel{x} \bcancel{x} \xcancel{x} \overline{x} \underline{x} \boxed{x} \phase{-78^\circ} \overgroup{AB} \angl{n} \left(\begin{matrix}a\\b\\c\\d\\e\end{matrix}\right) \vec{x} \utilde{abc}`
  const drawn = katex.renderToString(formulas, { throwOnError: true, displayMode: true, strict: false })
  const names = new Set<string>()
  for (const [, inside] of drawn.matchAll(/<(?:svg|path|line|g)\b([^>]*)>/g)) for (const [, name] of inside!.matchAll(/([\w:-]+)=/g)) names.add(name!)
  expect([...names]).toEqual(expect.arrayContaining(['viewBox', 'preserveAspectRatio', 'd', 'stroke-width']))
  // A tree of the page can have them as properties too.
  for (const name of [...names, 'className', 'strokeWidth', 'class']) if (!name.startsWith('xml')) expect(said(svg as unknown as typeof every, name), name).toEqual(said(every, name))
})
