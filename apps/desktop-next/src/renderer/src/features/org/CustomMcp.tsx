import { Row, Section } from '@/features/settings'
import { failed } from '@/models/notices'
import { navigate } from '@/models/navigation'
import { call, platform } from '@/services/platform'
import { Button } from '@/ui'
import { customMcpWay } from './mcpWay'

/** At the foot of Connectors: to a server of one's own, or to the app that can run it. */
export function CustomMcp() {
  const { label, hint, opensSettings, download } = customMcpWay(platform().has.localEngine)
  return (
    <Section>
      <Row label={label} hint={hint} {...(opensSettings && { open: () => navigate('settings', { section: 'mcp' }) })}>
        {download && (
          <Button size="sm" aria-label="Download Nexus for desktop" onClick={() => void call('app.openExternal', { url: download }).catch(failed("Couldn't open the browser"))}>
            Download
          </Button>
        )}
      </Row>
    </Section>
  )
}
