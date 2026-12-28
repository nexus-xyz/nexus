import { part, type Request, type Routes } from '../routes'

const choices = ({ world }: Request) => part(world, 'colours', () => ({ version: 0, selected: 'nexus', imported: [] }))

export default {
  'GET /v1/theme': choices,
  'PUT /v1/theme': (request) => {
    const current = choices(request)
    return Object.assign(current, request.body, { version: current.version + 1 })
  },
} satisfies Routes
