import { useQuery } from '@tanstack/react-query'
import { Share } from 'lucide-react'
import { useState } from 'react'
import { Row, Section, useWeb } from '@/features/settings'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'
import type { Published } from '@shared/rest/published'
import { SubmitServer } from './SubmitServer'
import { KIND, itemLine, itemLink } from './published'

/** What the person published in the catalog, and the way to publish an MCP server. Skills and themes have theirs where they are. */
export function PublishedItems() {
  const items = useQuery({ queryKey: ['skills', 'published', 'own'], queryFn: () => call('published.list') })
  const refused = useQuery({ queryKey: ['catalog', 'kinds'], queryFn: () => call('catalog.refusedKinds') })
  const [open, setOpen] = useState(false)
  if (!items.data) return null
  return (
    <>
      <Section title="Published" action={refused.data && !refused.data.includes('mcp') && <Button size="sm" onClick={() => setOpen(true)}>Submit an MCP server</Button>}>
        {items.data.map((item) => <Row key={`${item.kind}/${item.slug}`} label={item.title} hint={[KIND[item.kind]?.name, itemLine(item)].filter(Boolean).join(' · ')}><ShareItem item={item} /></Row>)}
        {!items.data.length && <Row label={<span className="text-muted-foreground">Nothing published</span>} />}
      </Section>
      {open && <SubmitServer published={items.data} close={() => setOpen(false)} />}
    </>
  )
}

export function ShareItem({ item }: { item: Published }) {
  const web = useWeb()
  const link = itemLink(web.site, item)
  if (!link) return null
  return (
    <Menu>
      <MenuTrigger asChild><Button size="sm" icon={Share} aria-label={`Share ${item.title}`}>Share</Button></MenuTrigger>
      <MenuContent align="end">
        <MenuItem onSelect={() => void navigator.clipboard.writeText(link).then(() => notify('Copied'), failed("Couldn't copy the link"))}>Copy link</MenuItem>
        <MenuItem onSelect={() => web.openUrl(link)}>Open page</MenuItem>
        <MenuItem onSelect={() => web.openUrl(`https://x.com/intent/post?text=${encodeURIComponent(`${item.title} on Nexus: ${link}`)}`)}>Post on X</MenuItem>
      </MenuContent>
    </Menu>
  )
}
