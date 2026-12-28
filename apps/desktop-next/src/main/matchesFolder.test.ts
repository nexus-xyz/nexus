import { expect, test } from 'vitest'
import { matchesRemote } from './matchesFolder'

test('checks the chosen folder against the whole repository name and host', () => {
  const names = ['acme/api', 'acme/docs']
  for (const remote of ['git@github.com:Acme/Docs.git', 'https://github.com/acme/docs', 'ssh://git@github.com/acme/api.git']) expect(matchesRemote(remote, names)).toBe(true)
  for (const remote of ['git@github.com:other/docs.git', 'https://github.com.example/acme/docs', 'https://github.com/acme/docs/extra', '']) expect(matchesRemote(remote, names)).toBe(false)
})
