import { expect, test } from 'vitest'

// An icon drawn past `Icon` has a line of its own width, and one screen looks put together from two.
test('every icon goes through Icon', () => {
  const files = import.meta.glob<string>(['../**/*.tsx'], { query: '?raw', import: 'default', eager: true })
  const past = Object.entries(files).flatMap(([name, text]) => {
    const icons = [...text.matchAll(/import \{([^}]*)\} from 'lucide-react'/g)].flatMap(([, names]) => names!.split(',').map((one) => one.trim().split(' as ').at(-1)!))
    return icons.filter((icon) => icon && new RegExp(`<${icon}[ />]`).test(text)).map((icon) => `${name}: ${icon}`)
  })
  // The filled square of Stop is a shape of its own.
  expect(past).toEqual(['../features/dictation/Listening.tsx: Square'])
})
