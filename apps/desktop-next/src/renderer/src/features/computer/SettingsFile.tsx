import { Row, Section } from '@/features/settings'
import { failed } from '@/models/notices'
import { call, platform } from '@/services/platform'
import { Button } from '@/ui'

/** Where the values of a page are kept, for what the core has no words to change. */
export const SettingsFile = ({ path }: { path: string }) =>
  path && (
    <Section>
      <Row label="Settings file" hint={<span className="selectable font-hint break-all">{path}</span>}>
        {platform().has.revealInFolder && (
          <Button size="sm" onClick={() => void call('app.showInFolder', { path }).catch(failed("Couldn't show the file"))}>
            Show
          </Button>
        )}
      </Row>
    </Section>
  )
