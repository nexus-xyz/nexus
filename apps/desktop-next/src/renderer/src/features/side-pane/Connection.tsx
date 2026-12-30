import { useQuery } from '@tanstack/react-query'
import { ChevronLeft, X } from 'lucide-react'
import { useState } from 'react'
import { navigate } from '@/models/navigation'
import { closePane } from '@/models/pane'
import { restartAgent, useSessionRow } from '@/models/sessions'
import { offers } from '@/models/workbench/server'
import { platform } from '@/services/platform'
import { Button, IconButton, Skeleton, ViewBar } from '@/ui'
import { type Connection, facts, headline, inventories, notes } from './connectionFacts'
import { hideConnection } from './details'
import { inSession } from '@/models/change'

/** Who the session's agent runs as, in the tools' place. Asked again while it is open. */
export function ConnectionView({ session }: { session: string }) {
  const row = useSessionRow(session)
  const read = useQuery({
    queryKey: ['session', session, 'connection'],
    queryFn: async () => (await inSession(session, 'getSessionConnection', {})).connection as Connection,
    refetchInterval: 15_000,
    retry: false,
    staleTime: 0,
  })
  const [refreshing, setRefreshing] = useState(false)
  const refresh = () => {
    setRefreshing(true)
    void read.refetch().finally(() => setRefreshing(false))
  }
  const [restarting, setRestarting] = useState(false)
  const connection = read.data
  const host = row?.where.kind === 'cloud' ? 'Cloud machine' : row?.where.kind === 'server' ? `Remote · ${row.where.name ?? 'server'}` : 'Local'
  const live = !!connection && !read.isError
  const restart = () => {
    setRestarting(true)
    restartAgent(session)
      .finally(() => setRestarting(false))
  }

  return (
    <>
      <ViewBar border className="[--bar-pad:8px]">
        <Button size="sm" variant="ghost" icon={ChevronLeft} onClick={() => hideConnection(session)}>
          Tools
        </Button>
        <span className="flex-1" />
        <IconButton icon={X} label="Close the pane" onClick={() => closePane(session)} />
      </ViewBar>
      <div className="selectable scroll-y min-h-0 flex-1 px-4 pb-4 text-sm">
        {!row ? (
          <p className="pt-3 text-muted-foreground">Couldn&apos;t load this session&apos;s details.</p>
        ) : read.isPending ? (
          <div className="space-y-3 pt-3" aria-label="Loading connection details…" role="status">
            <Skeleton className="h-4 w-1/2" />
            <Skeleton className="h-4 w-3/4" />
            <Skeleton className="h-4 w-2/3" />
          </div>
        ) : (
          <>
            <Heading title="Connection" tag={live ? 'Now' : connection ? 'Last reported' : 'Unavailable'} />
            <p className="text-muted-foreground">{headline(row, connection, host)}</p>
            {connection ? (
              <>
                {read.isError && <Quiet>Couldn&apos;t refresh the details. These are the last ones reported.</Quiet>}
                <dl className="mt-2 grid grid-cols-[minmax(0,10rem)_minmax(0,1fr)] gap-x-3 gap-y-1">
                  {facts(row, connection, host).map(([label, value]) => (
                    <div key={label} className="contents">
                      <dt className="text-muted-foreground">{label}</dt>
                      <dd className="break-words">{value}</dd>
                    </div>
                  ))}
                </dl>
                {notes(row, connection).map((note) => (
                  <Quiet key={note}>{note}</Quiet>
                ))}
              </>
            ) : (
              <p role="alert" className="mt-2 text-sm text-destructive">Couldn&apos;t load the connection details.</p>
            )}
            <div className="mt-3 flex flex-wrap gap-2">
              <Button size="sm" loading={refreshing} onClick={refresh}>
                Refresh
              </Button>
              {platform().has.localEngine && (
                <Button size="sm" onClick={() => navigate('settings', { section: 'mcp' })}>
                  This computer&apos;s account and MCP settings
                </Button>
              )}
              {offers(session, 'sessionLifecycle') && (
                <Button size="sm" loading={restarting} onClick={restart}>
                  Restart agent
                </Button>
              )}
            </div>
            {connection && (
              <>
                <Heading title="MCP connections" tag={connection.mcp ? (live ? 'Now' : 'Last reported') : 'Unavailable'} />
                {connection.mcp?.length ? (
                  connection.mcp.map((server) => (
                    <p key={server.name}>
                      {server.name} · {server.status}
                      {server.detail && <span className="block text-xs text-muted-foreground">{server.detail}</span>}
                    </p>
                  ))
                ) : (
                  <Quiet>{connection.mcp ? 'The agent reported no MCP servers.' : (connection.mcpUnavailable ?? "This agent doesn't report if its MCP servers are connected.")}</Quiet>
                )}
                {inventories(row, connection).map(({ title, names, line, note }) => (
                  <section key={title}>
                    <Heading title={title} />
                    {names ? names.map((name) => <p key={name}>· {name}</p>) : <Quiet>{line}</Quiet>}
                    {note && <Quiet>{note}</Quiet>}
                  </section>
                ))}
              </>
            )}
            <Quiet>Restarting stops the agent. Your next message continues the conversation with the current settings.</Quiet>
          </>
        )}
      </div>
    </>
  )
}

const Heading = ({ title, tag }: { title: string; tag?: string }) => (
  <h3 className="flex items-baseline gap-1.5 pt-3 pb-1 font-medium">
    {title}
    {tag && <span className="text-xs font-normal text-faint">{tag}</span>}
  </h3>
)

const Quiet = ({ children }: { children: React.ReactNode }) => <p className="mt-2 text-xs text-muted-foreground">{children}</p>
