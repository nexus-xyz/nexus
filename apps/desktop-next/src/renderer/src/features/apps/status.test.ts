import { expect, it } from 'vitest'
import type { HostedApp } from '@shared/rest/apps'
import { capOf, deploying, statusOf } from './status'

const app = (state: string, paused = '') => ({ state, paused }) as HostedApp

it('says how an app is, and a pause before anything else', () => {
  expect(statusOf(app('READY'))).toEqual({ tone: 'good', word: 'Live' })
  expect(statusOf(app('READY', 'cap')).word).toBe('Paused')
  expect(statusOf(app('')).word).toBe('Not deployed')
  expect(statusOf(app('QUEUED')).word).toBe('Deploying')
  expect([app('BUILDING'), app('READY'), app(''), app('ERROR')].map(deploying)).toEqual([true, false, false, false])
})
it('takes an amount as people type it, and no other', () => {
  expect(['10', ' $25.50 ', '1,000', '0.01', '1000000'].map(capOf)).toEqual(['10', '25.50', '1000', '0.01', '1000000'])
  expect(['', '0', '-5', '1.234', '1e3', '1,5', 'ten', '1000000.01'].map(capOf)).toEqual(Array(8).fill(undefined))
})
