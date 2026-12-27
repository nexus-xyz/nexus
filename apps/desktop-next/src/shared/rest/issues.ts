import { defineRest } from './api'
import { obj, str } from './read'

/** An issue that is assigned to the person, in Linear. */
export interface Issue {
  id: string
  title: string
  url: string
  state: string
}

declare module './api' {
  interface RestApi {
    /** The first page of them. A refusal's code says what is missing: `connection_required`, `connector_disabled`… */
    'issues.mine': { params: void; result: Issue[] }
  }
}

export default defineRest<'issues'>({
  // A read, though it is a POST: the connector's operation takes its filter in the body.
  'issues.mine': async (_, rest) => {
    const { issues } = obj(await rest.post('/v1/connectors/linear/issues/read', { assignee: 'me' }))
    // Never "none are assigned to you" for an answer that says something else.
    if (!Array.isArray(issues)) throw new Error("Linear's answer couldn't be read.")
    return issues.map(obj).map((one) => ({ id: str(one.identifier), title: str(one.title), url: /^https:\/\//.test(str(one.url)) ? str(one.url) : '', state: str(obj(one.state).name) })).filter((one) => one.id && one.title)
  },
})
