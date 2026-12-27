import { expect, it } from 'vitest'
import { noticesOf, packageOf } from '../vite.notices'

it('knows the package of a file, also of one inside another package', () => {
  expect(packageOf('/x/app/node_modules/ws/wrapper.mjs')).toBe('node_modules/ws')
  expect(packageOf('C:\\x\\node_modules\\@a\\b\\node_modules\\c\\index.js?worker')).toBe('node_modules/@a/b/node_modules/c')
  expect(packageOf('\0/x/node_modules/react/index.js?commonjs-module')).toBe('node_modules/react')
  expect(packageOf('/x/src/a.ts')).toBeUndefined()
})
it('has the text and the source of each, once, and leaves out one that is not installed', () => {
  const text = noticesOf(['node_modules/ws', 'node_modules/ws', 'node_modules/not-here', 'node_modules/katex'])
  expect(text).toContain('npm packages below (2)')
  expect(text).toContain('Copyright (c) 2011 Einar Otto Stangvik')
  expect(text).toMatch(/\nws [\d.]+\nLicence: MIT\nSource: https?:/)
  expect(text).toContain('SIL OPEN FONT LICENSE')
})
