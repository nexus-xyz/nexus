import { expect, it, vi } from 'vitest'
import { readPages } from './saved'

vi.mock('electron', () => ({ app: {} }))

it('reads only web addresses, whatever the file says', () => {
  expect(readPages('not json').size).toBe(0)
  const pages = readPages(JSON.stringify([['cs_a', { urls: ['file:///etc/passwd', 'https://a.test/', 'javascript:1', 'http://localhost:3000/x'], active: 3 }], ['cs_b', { urls: ['data:text/html,x'], active: 0 }], 7]))
  expect([...pages]).toEqual([['cs_a', { urls: ['https://a.test/', 'http://localhost:3000/x'], active: 1 }]])
})
