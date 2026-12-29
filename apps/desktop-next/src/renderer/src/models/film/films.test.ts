import { expect, test } from 'vitest'
import { sampleFilm } from '@/services/platform/filmSample'
import { filmGroups, findFilms } from './films'

const paths = (shot: string) => filmGroups(sampleFilm('s', shot)).map(({ path }) => path)

test('the project that the agent asks for comes first, else the newest, and the rest go from A to Z', () => {
  expect(paths('asking')).toEqual(['comet/video', 'archive/video', 'films'])
  const state = sampleFilm('s', 'many')
  const older = { ...state, projects: state.projects.map((one) => one.path === 'films' ? { ...one, made: 9 } : one) }
  expect(filmGroups(older).map(({ path }) => path)).toEqual(['films', 'archive/video', 'comet/video'])
})

test('films sort by name with their numbers in order, whatever their case', () => {
  const [comet, archive] = filmGroups(sampleFilm('s', 'many'))
  expect(archive).toEqual({ path: 'archive/video', label: 'archive/video', films: ['Aurora', 'scene2', 'Scene10'] })
  expect(comet!.films).toBeNull()
  expect(filmGroups(sampleFilm('s', 'asking'))[0]!.films).toEqual(['Comet'])
})

test("the session's own folder has the name that the person knows", () => {
  const state = { ...sampleFilm('s', 'paused'), project: '', projects: [{ name: 'nexus-hello-d073', path: '' }] }
  expect(filmGroups(state, 'films')[0]!.label).toBe('films')
  expect(filmGroups(state)[0]!.label).toBe('nexus-hello-d073')
})

test('the search reads the names of films and of projects', () => {
  const groups = filmGroups(sampleFilm('s', 'many'))
  expect(findFilms(groups, 'SCENE').map(({ films }) => films)).toEqual([['scene2', 'Scene10']])
  expect(findFilms(groups, 'archive aur').map(({ films }) => films)).toEqual([['Aurora']])
  expect(findFilms(groups, 'comet')).toMatchObject([{ path: 'comet/video', films: null }])
  expect(findFilms(groups, 'nothing')).toEqual([])
})
