import { useQuery } from '@tanstack/react-query'
import { Plug } from 'lucide-react'
import { showHidden } from '@shared/links'
import { connectorName } from '@/lib/names'
import { serviceOf } from '@/lib/toolWords'
import { call } from '@/services/platform'
import { AgentMark, Icon } from '@/ui'
import { hasServiceMark, ServiceGlyph, ServiceMark } from '@/ui/ServiceMark'

export const CATALOG = { queryKey: ['connections', 'catalog'], queryFn: () => call('connections.catalog') }

/** The logo of a connector, before its name. `tile`: in a box, for a card that is about it. Only one that the app has no logo of asks the catalog for it. */
export function ServiceLogo({ connector, tile }: { connector: string; tile?: boolean }) {
  const known = hasServiceMark(connector)
  const drawn = useQuery({ ...CATALOG, enabled: !known }).data?.find(({ id }) => id === connector)?.drawn
  const of = { id: connector, name: showHidden(connectorName(connector)), drawn }
  if (tile) return <ServiceMark {...of} />
  return known || drawn ? <ServiceGlyph {...of} size="size-4" /> : PLAIN
}
const PLAIN = <Icon icon={Plug} size={14} className="text-icon" />

/** The logo of the service that an MCP tool belongs to. Nothing is asked of the server: only its name counts. */
export function ToolLogo({ tool }: { tool: string }) {
  const service = serviceOf(tool)
  if (!service) return null
  if (/^nexus(_app)?$/i.test(service)) return <AgentMark of="nexus" size={14} />
  return hasServiceMark(service) ? <ServiceGlyph id={service} name={service} size="size-3.5" /> : PLAIN
}
