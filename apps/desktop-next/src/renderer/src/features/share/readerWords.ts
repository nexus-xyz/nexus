import { exactTime } from '@/lib/format'
import type { Reader, Readers as Data } from '@shared/rest/share'

const times = (count: number) => (count === 1 ? 'Opened once' : `Opened ${count} times`)
/** What a link outside was used for. */
export const usedFor = ({ opens, reports }: Pick<Data, 'opens' | 'reports'>) => [opens ? times(opens) : 'Not opened yet', reports > 0 && (reports === 1 ? 'Reported once' : `Reported ${reports} times`)].filter(Boolean).join(' · ')
export const line = ({ status, opens, lastOpenedAt, requestedAt }: Reader) =>
  status === 'requested' ? `Asked for access${requestedAt && ` ${exactTime(requestedAt)}`}` : status === 'denied' ? 'Denied' : opens ? `${times(opens)}${lastOpenedAt && `, last ${exactTime(lastOpenedAt)}`}` : 'Not opened yet'
