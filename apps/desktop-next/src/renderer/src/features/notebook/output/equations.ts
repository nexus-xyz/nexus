// Each cell renders separately. KaTeX would restart automatic numbering for each display.
export function unnumbered(tex: string) {
  return tex.replace(/\\\\|\\(?:begin|end)\{(?:align|alignat|gather|equation)\}/g, (mark) => mark.replace('}', '*}'))
}
