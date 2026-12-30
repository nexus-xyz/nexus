import { expect, test } from 'vitest'
import type { FilmState } from '@shared/contract'
import { filmGroups, findFilms } from './films'

const state: FilmState = {
  session: 's',
  none: null,
  projects: [
    { name: 'video', path: 'archive/video', made: 1, films: ['Scene10', 'scene2', 'Aurora'] },
    { name: 'video', path: 'comet/video', made: 3 },
    { name: 'Films', path: 'films', made: 2, films: ['Orbit', 'Trailer'] },
  ],
  project: 'films',
  compositions: [],
  open: null,
  revision: null,
  building: false,
  problem: null,
  timeline: null,
  versions: [],
  showing: null,
  exporting: null,
  noExport: null,
}
const asking: FilmState = { ...state, asking: { project: 'comet/video', composition: 'Comet' } }

test('the project that the agent asks for comes first, else the newest, and the rest go from A to Z', () => {
  expect(filmGroups(asking).map(({ path }) => path)).toEqual(['comet/video', 'archive/video', 'films'])
  const older = { ...state, projects: state.projects.map((one) => one.path === 'films' ? { ...one, made: 9 } : one) }
  expect(filmGroups(older).map(({ path }) => path)).toEqual(['films', 'archive/video', 'comet/video'])
})

test('films sort by name with their numbers in order, whatever their case', () => {
  const [comet, archive] = filmGroups(state)
  expect(archive).toEqual({ path: 'archive/video', label: 'archive/video', films: ['Aurora', 'scene2', 'Scene10'] })
  expect(comet!.films).toBeNull()
  expect(filmGroups(asking)[0]!.films).toEqual(['Comet'])
})

test("the session's own folder has the name that the person knows", () => {
  const own = { ...state, project: '', projects: [{ name: 'nexus-hello-d073', path: '' }] }
  expect(filmGroups(own, 'films')[0]!.label).toBe('films')
  expect(filmGroups(own)[0]!.label).toBe('nexus-hello-d073')
})

test('the search reads the names of films and of projects', () => {
  const groups = filmGroups(state)
  expect(findFilms(groups, 'SCENE').map(({ films }) => films)).toEqual([['scene2', 'Scene10']])
  expect(findFilms(groups, 'archive aur').map(({ films }) => films)).toEqual([['Aurora']])
  expect(findFilms(groups, 'comet')).toMatchObject([{ path: 'comet/video', films: null }])
  expect(findFilms(groups, 'nothing')).toEqual([])
})
