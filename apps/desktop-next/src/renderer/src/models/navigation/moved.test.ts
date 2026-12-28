import { expect, it } from 'vitest'
import { setAuth } from '../account'
import { navigate, useNavigation } from './journal'
import { defineRoute } from './route'

declare module './route' {
  interface Routes {
    testPlace: { section?: string; team?: string }
    testOwn: { id: string }
  }
}
const View = () => null
defineRoute({ id: 'home', path: '/', title: 'Main', component: View })
defineRoute({ id: 'testPlace', path: '/place', title: 'Place', component: View, anywhere: ({ section }) => ({ section }) })
defineRoute({ id: 'testOwn', path: '/own/:id', title: 'Own', component: View })

const as = (user: string, org: string) => setAuth({ status: 'signed-in', account: { gateway: 'https://g', user, org, email: `${user}@example.com` } } as Parameters<typeof setAuth>[0])
const at = () => useNavigation.getState().route

it('a view that every organization has stays open for the same person, and nothing of the old one with it', () => {
  as('u_sam', 'org_a')
  navigate('testOwn', { id: '1' })
  navigate('testPlace', { section: 'people', team: 't_1' })
  as('u_sam', 'org_b')
  expect(at()).toEqual({ name: 'testPlace', params: { section: 'people' } })
  expect(useNavigation.getState().back).toEqual([])

  navigate('testOwn', { id: '2' })
  as('u_sam', 'org_a')
  expect(at().name).toBe('home')

  navigate('testPlace', { section: 'people' })
  as('u_ana', 'org_a')
  expect(at().name).toBe('home')
})
