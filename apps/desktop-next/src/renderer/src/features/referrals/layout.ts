/** A figure's rule lines: two columns before @xl, one row from @xl. */
export function figureEdges(at: number) {
  return { left: at % 2 === 1, top: at >= 2, wideLeft: at > 0 }
}
