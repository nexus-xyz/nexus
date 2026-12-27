import { request } from 'node:http'
import { expect, it } from 'vitest'
import type { Gateway } from '@shared/gateway'
import { browserPage, listen } from './browserSignIn'

// What listens on this computer for the browser's answer: any program and any website can call it.

const DONE = 'https://nexus.test/done'
const asked = { client: 'Test', clientId: 'nxc_desktop' }
const begin = async (time?: number) => {
  const listener = await listen('https://gateway.test/authorize', asked, time)
  const query = new URL(listener.url).searchParams
  const redirect = query.get('redirect_uri')!
  const answer = (search: Record<string, string>) => `${redirect}?${new URLSearchParams(search)}`
  return { listener, query, redirect, answer, state: query.get('state')! }
}
const call = (url: string, options: { method?: string; host?: string } = {}) =>
  new Promise<{ status: number; to?: string; text: string }>((done, fail) => {
    const asking = request(url, { agent: false, method: options.method, ...(options.host && { headers: { host: options.host } }) }, (response) => {
      let text = ''
      response.on('data', (chunk) => (text += String(chunk))).on('end', () => done({ status: response.statusCode!, to: response.headers.location, text }))
    })
    asking.on('error', fail).end()
  })

it('takes the one answer that has its state, whatever others send first', async () => {
  const { listener, redirect, answer, state } = await begin()
  expect(redirect).toMatch(/^http:\/\/127\.0\.0\.1:\d{4,5}\/auth\/callback$/)
  const { host, port, origin } = new URL(redirect)
  const good = { code: 'nxa_1', state }
  expect((await call(answer({ code: 'nxa_evil', state: 'made-up' }))).status).toBe(400)
  expect((await call(answer({ code: 'nxa_evil' }))).status).toBe(400)
  expect((await call(answer({ state }))).status).toBe(400)
  // As long as the true one, with more bytes. And what is no address at all.
  expect((await call(answer({ code: 'nxa_evil', state: 'é'.repeat(state.length) }))).status).toBe(400)
  expect((await call(`${origin}//`)).status).toBe(404)
  expect((await call(`${origin}/?${new URLSearchParams(good)}`)).status).toBe(404)
  expect((await call(answer(good), { method: 'POST' })).status).toBe(404)
  // A website whose name points at this computer.
  expect((await call(answer(good), { host: `evil.test:${port}` })).status).toBe(404)
  expect((await call(answer(good), { host: `localhost:${port}` })).status).toBe(404)

  const browser = call(answer(good), { host })
  const got = await listener.answer
  expect(got).toMatchObject({ code: 'nxa_1', redirect })
  got.end(DONE)
  // The code's address does not stay in the tab, and no page of ours holds it.
  expect(await browser).toEqual({ status: 303, to: DONE, text: '' })
  await expect(call(answer(good))).rejects.toThrow()
})

it('makes a new secret each time, and shows only its hash', async () => {
  const one = await begin()
  const two = await begin()
  for (const name of ['state', 'code_challenge']) {
    expect(one.query.get(name)).toMatch(/^[\w-]{43}$/)
    expect(one.query.get(name)).not.toBe(two.query.get(name))
  }
  one.listener.close()
  two.listener.close()
  await expect(one.listener.answer).rejects.toThrow('Sign-in cancelled.')
})

it('stops by itself when the time is over', async () => {
  const { listener, answer, state } = await begin(30)
  await expect(listener.answer).rejects.toThrow(/too long/)
  await expect(call(answer({ code: 'nxa_1', state }))).rejects.toThrow()
})

it('uses the browser only where Gateway names this very address', async () => {
  const page = (about: unknown) => browserPage({ base: 'https://gateway.test', get: () => (about instanceof Error ? Promise.reject(about) : Promise.resolve(about)) } as unknown as Gateway)
  const fact = { authorize: '/authorize', redirectPath: '/auth/callback' }
  expect(await page({ name: 'Nexus Gateway', desktopSignIn: fact })).toBe('https://gateway.test/authorize')
  for (const other of [null, 'hello', {}, { desktopSignIn: true }, { desktopSignIn: { ...fact, redirectPath: '/other' } }, { desktopSignIn: { ...fact, authorize: '//evil.test' } }, { desktopSignIn: { ...fact, authorize: '@evil.test/x' } }, new Error('offline')]) expect(await page(other)).toBeNull()
})
