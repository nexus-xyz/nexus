export type Part = 'engine' | 'fake'
export interface Artifact {
  id: number
  expired: boolean
  workflow_run: { id: number; head_branch: string; repository_id: number; head_repository_id: number } | null
}
export function commitOf(root?: string): string
export function stateOf(part: Part, root?: string): 'own' | 'right' | 'old' | 'none'
export function why(ended: { code?: string; status?: number | null; said?: string }): string
export function pick<T extends Artifact>(artifacts: T[], branch?: string): T | undefined
export function checkSums(folder: string, names: string[]): void
export function get(options?: { root?: string; again?: boolean; say?: (text: string) => void }): { got: Part[]; problem?: string }
