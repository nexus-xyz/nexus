import { expect, it } from 'vitest'
import { boatAccount, daytonaAccount, daytonaProblem, rowShows, sectionShows } from './ownCloudWords'

const daytona = { connected: true, image: 'nexus:1', region: 'us' }

it('shows a row for a cloud that answered or failed, and the section while one row shows', () => {
  expect([rowShows({ failed: false }), rowShows({ data: null, failed: false }), rowShows({ data: daytona, failed: false }), rowShows({ failed: true })]).toEqual([false, false, true, true])
  expect(sectionShows({ data: null, failed: false }, { data: null, failed: false })).toBe(false)
  expect(sectionShows({ data: null, failed: false }, { failed: true })).toBe(true)
})

it('says which boat.dev organization is connected, and to reconnect a broken one', () => {
  expect(boatAccount({ connection: null, broken: false })).toBe('')
  expect(boatAccount({ connection: { orgName: 'Acme' }, broken: false })).toBe('Connected to Acme.')
  expect(boatAccount({ connection: { orgName: 'Acme' }, broken: true })).toMatch(/Reconnect/)
})

it('says the image and region Daytona sessions use', () => {
  expect(daytonaAccount(daytona)).toBe('Connected, image nexus:1, region us.')
  expect(daytonaAccount({ ...daytona, region: '' })).toBe('Connected, image nexus:1.')
  expect(daytonaAccount({ ...daytona, connected: false })).toBe('')
})

it('sends the Daytona form only with a key and an image within Gateway’s limits', () => {
  const fine = { apiKey: 'dtn_1', image: 'nexus:1' }
  expect(daytonaProblem(fine)).toBe('')
  expect(daytonaProblem({ ...fine, apiKey: '  ' })).toMatch(/API key/)
  expect(daytonaProblem({ ...fine, image: '' })).toMatch(/image/)
  expect(daytonaProblem({ ...fine, image: 'x'.repeat(257) })).toMatch(/256/)
  expect(daytonaProblem({ ...fine, region: 'x'.repeat(129) })).toMatch(/128/)
})
