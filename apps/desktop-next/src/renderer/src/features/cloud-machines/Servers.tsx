import { useQuery } from '@tanstack/react-query'
import { Server } from 'lucide-react'
import { Loaded, Row, Section } from '@/features/settings'
import { call } from '@/services/platform'
import { EmptyState } from '@/ui'

/** The person's own servers, as the Nexus app saved them. */
export function Servers() {
  const data = useQuery({ queryKey: ['desktop-data'], queryFn: () => call('local.desktopData') })
  return (
    <>
      <Loaded query={data} what="your servers">
        {({ servers }) =>
          servers.length ? (
            <Section title="Your servers" foot="Sessions can't run on your servers yet.">
              {servers.map((server) => (
                <Row key={server.name} icon={Server} label={server.name} hint={<span className="selectable font-hint">{server.ssh}</span>} />
              ))}
            </Section>
          ) : (
            <EmptyState icon={Server} title="No servers yet" description="Servers can't be added yet." />
          )
        }
      </Loaded>
    </>
  )
}
