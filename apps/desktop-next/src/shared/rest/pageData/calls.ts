import { GatewayError } from '../../gateway'
import { defineRest } from '../api'
import type { PageQuery } from '../pageData'
import { bool, list, num, obj, seg, str } from '../read'

const queries = (id: string) => `/v1/pages/${seg(id)}/queries`

export default defineRest<'pageData'>({
  'pageData.queries': async ({ id }, rest) => {
    let answer: Record<string, unknown>
    try {
      answer = obj(await rest.get(queries(id)))
    } catch (error) {
      if (error instanceof GatewayError && error.status === 404) return null
      throw error
    }
    return {
      owner: bool(answer.owner),
      queries: list(answer.queries).map(
        (one): PageQuery => ({
          name: str(one.name),
          params: list(one.params).map(({ name, type, default: value }) => ({ name: str(name), type: str(type), ...(value !== undefined && value !== null && { default: value }) })),
          refreshSeconds: num(one.refreshSeconds) ?? 3600,
          readAt: str(one.lastReadAt) || undefined,
          waits: one.status === 'pending',
          connector: str(one.connector) || undefined,
          account: str(one.account) || undefined,
          statement: str(one.statement) || undefined,
          reason: str(one.reason) || undefined,
          rowCount: num(one.lastRowCount),
          failed: str(obj(one.lastError).message) || undefined,
        }),
      ),
    }
  },
  'pageData.save': async ({ id, query: { name, connector, account, statement, params, refreshSeconds, reason } }, rest) =>
    void (await rest.put(`${queries(id)}/${seg(name)}`, { connector, account, statement, params, refreshSeconds, ...(reason && { reason }) })),
  'pageData.remove': async ({ id, name }, rest) => void (await rest.delete(`${queries(id)}/${seg(name)}`)),
})
