import { expect, it } from 'vitest'
import { isDefaultInterface, withDefaultInterface } from './defaultInterface'

it('puts the default interface in a page address and takes it out again, and keeps the rest', () => {
  for (const page of ['app://nexus/index.html', 'app://nexus/index.html?surface=panel', 'http://localhost:5173/#/settings']) {
    const plain = withDefaultInterface(page)
    expect(isDefaultInterface(new URL(plain).search), plain).toBe(true)
    expect(withDefaultInterface(plain, false)).toBe(new URL(page).href)
  }
  expect(withDefaultInterface('app://nexus/index.html?surface=panel')).toBe('app://nexus/index.html?surface=panel&interface=default')
  expect(isDefaultInterface('')).toBe(false)
})
