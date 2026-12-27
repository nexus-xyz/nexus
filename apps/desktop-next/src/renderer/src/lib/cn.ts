/** Joins class names, skipping falsy ones: `cn('a', on && 'b')`. */
export function cn(...parts: (string | false | null | undefined | 0)[]): string {
  return parts.filter(Boolean).join(' ')
}
