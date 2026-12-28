import { useQuery, useQueryClient } from '@tanstack/react-query'
import { confirm, Loaded, Row, Section } from '@/features/settings'
import { call } from '@/services/platform'
import { Button, EmptyState } from '@/ui'

export function Installed() {
  const cache = useQueryClient()
  const queryKey = ['catalog', 'installed']
  const query = useQuery({ queryKey, queryFn: () => call('catalog.installed'), staleTime: 0 })
  const refresh = () => cache.invalidateQueries({ queryKey })
  return (
    <Loaded query={query} what="installed items">
      {(items) => items ? (
        <Section title="From the catalog">
          {!items.length && <Row label="Nothing installed yet" />}
          {items.map(({ handle, slug, title, version, latest, update }) => (
            <Row key={`${handle}/${slug}`} label={title} hint={`${handle}/${slug} · Version ${version}${latest === undefined ? ' · Unpublished' : update ? ` · Version ${latest} available` : ''}`}>
              <div className="flex flex-wrap gap-2">
                {update && <Button size="sm" onClick={() => confirm({
                  title: `Update “${title}”?`, body: `Change the catalog version from ${version} to ${latest}. This leaves local files alone.`, action: 'Update',
                  run: async () => {
                    const item = await call('catalog.preview', { handle, slug })
                    if (item.version !== latest || (await call('catalog.install', { item })).renew) {
                      await refresh()
                      throw new Error('The published version changed. Check the latest version and try again.')
                    }
                    await refresh()
                  },
                })}>Update</Button>}
                <Button size="sm" onClick={() => confirm({
                  title: `Remove “${title}”?`, body: 'Remove it from your installed list. Local files stay on this computer.', action: 'Remove', danger: true,
                  run: async () => {
                    await call('catalog.uninstall', { handle, slug })
                    await refresh()
                  },
                })}>Remove</Button>
              </div>
            </Row>
          ))}
        </Section>
      ) : <EmptyState title="Installed items are unavailable" />}
    </Loaded>
  )
}
