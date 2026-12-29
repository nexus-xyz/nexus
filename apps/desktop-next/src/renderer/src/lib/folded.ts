export type FoldedFact = readonly [label: string, value: string]

/** Facts under a name, in the words of the columns they stand for when those columns are left out. */
export function folded(facts: readonly FoldedFact[]): string {
  return facts.map(([label, value]) => `${label} ${value}`).join(' · ')
}
