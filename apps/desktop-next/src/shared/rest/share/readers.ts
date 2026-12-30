import { list, num, obj, str } from '../read'
import type { Reader, Readers } from '../share'

/** What Gateway says of a share's readers (`GET /v1/artifacts/:id/access`). Whoever was removed is not one. */
export function readersOf(value: unknown): Readers {
  const answer = obj(value)
  return {
    active: answer.status !== 'revoked',
    opens: num(answer.opens) ?? 0,
    reports: num(answer.reports) ?? 0,
    people: list(answer.people).flatMap((one): Reader[] => {
      const status = str(one.status)
      if (status !== 'granted' && status !== 'requested' && status !== 'denied') return []
      return [{ email: str(one.email), status, opens: num(one.opens) ?? 0, lastOpenedAt: str(one.lastOpenedAt), requestedAt: str(one.requestedAt), message: str(one.message) }]
    }),
  }
}
