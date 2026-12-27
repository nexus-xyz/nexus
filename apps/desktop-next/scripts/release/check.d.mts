export function namesOf(version: string, place: 'beside' | 'installed'): string[]
export function check(folder: string, version: string, place: 'beside' | 'installed', keys: string[]): Promise<string[]>
export function keysIn(path: string): string[]
