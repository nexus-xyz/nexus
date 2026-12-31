// Stands in for the table of SVG attributes of `property-information` in the page (vite.renderer.ts), which is 4 KB
// packed. Only a formula in an answer has an SVG: raw HTML shows as text. A name that is not here stays as it is
// written, and of those that KaTeX writes these two read differently in React: lib/lean/svg-names.test.ts.
export const svg = {
  property: {
    className: { attribute: 'class', property: 'className', space: 'svg', spaceSeparated: true },
    strokeWidth: { attribute: 'stroke-width', property: 'strokeWidth', space: 'svg' },
  },
  normal: { class: 'className', classname: 'className', 'stroke-width': 'strokeWidth', strokewidth: 'strokeWidth' },
  space: 'svg',
}
