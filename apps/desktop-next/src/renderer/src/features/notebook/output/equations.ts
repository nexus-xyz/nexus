// KaTeX has no `eqnarray`, which Jupyter draws. An array in display style has its columns: right, center, then left.
// The stretch keeps tall rows apart.
const EQNARRAY = '{\\def\\arraystretch{1.5}\\begin{darray}{rc' + 'l'.repeat(14) + '}'

function eqnarrays(tex: string) {
  if (!tex.includes('{eqnarray')) return tex
  // An array takes one tag. With several, write each one at the end of its row.
  const several = tex.split('\\tag').length > 2
  return tex.replace(/\\\\|\\(begin|end)\{eqnarray\*?\}|\\tag(\*?)\{([^{}]*)\}/g, (mark, edge: string | undefined, star: string | undefined, name: string | undefined) => {
    if (edge) return edge === 'begin' ? EQNARRAY : '\\end{darray}}'
    if (name === undefined || !several) return mark
    return '\\qquad\\text{' + (star ? name : '(' + name + ')') + '}'
  })
}

// Each cell renders separately. KaTeX would restart automatic numbering for each display.
// It has no `\label` either, and a label draws nothing.
export function unnumbered(tex: string) {
  return eqnarrays(tex).replace(/\\\\|\\label\{[^{}]*\}|\\(?:begin|end)\{(?:align|alignat|gather|equation)\}/g, (mark) => {
    if (mark.startsWith('\\label')) return ''
    return mark.replace(/\}$/, '*}')
  })
}
