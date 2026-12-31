import { useMemo, useState } from 'react'
import { backgroundJson } from '@shared/nexus-kit/theme-rules/background'
import { loadScenePictures, ScenePreview, useReduced } from '@/features/backgrounds'
import { notify } from '@/models/notices'
import type { OverlayProps } from '@/models/registry'
import { call } from '@/services/platform'
import { Button, Dialog } from '@/ui'
import { currentTheme } from './current'
import { publishCurrent } from './publish'

/**
 * Publishes what is on screen, exactly: the worn colours and layout and the pixel scene drawn behind the app, shown as
 * it will be drawn. One click: nothing to choose or fill in. Nexus's own art behind the app is not published, and the
 * confirm says so.
 */
export function PublishTheme({ close }: OverlayProps<'publish-theme'>) {
  const current = useMemo(() => currentTheme(), [])
  const [publishing, setPublishing] = useState(false)
  const [problem, setProblem] = useState('')
  const moving = !useReduced()

  const publish = async () => {
    if (!current) return
    setPublishing(true)
    setProblem('')
    try {
      await publishCurrent(call, current, await loadScenePictures())
      notify(`${current.name} is published`, { tone: 'success' })
      close()
    } catch (error) {
      setProblem((error as Error).message)
      setPublishing(false)
    }
  }

  const line = !current
    ? "This window wears Nexus's own colors. Choose a color theme, or make one with an agent, then publish it."
    : current.background
      ? 'Anyone can find and use these colors and this background.'
      : current.art
        ? `Anyone can find and use these colors. The ${current.art} background is Nexus's own, so it isn't published with them.`
        : 'Anyone can find and use these colors.'
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !publishing && close()}
      title={current ? `Publish ${current.name}?` : 'Nothing to publish yet'}
      description={line}
      className={current?.background ? 'w-[min(560px,calc(100vw-32px))]' : undefined}
      footer={
        current ? (
          <>
            <Button disabled={publishing} onClick={close}>Cancel</Button>
            <Button variant="primary" loading={publishing} onClick={() => void publish()}>Publish</Button>
          </>
        ) : (
          <Button onClick={close}>Close</Button>
        )
      }
    >
      {current?.background && (
        <div className="relative aspect-video w-full overflow-hidden rounded-md ring-1 ring-border">
          <ScenePreview background={backgroundJson(current.background)} moving={moving} />
        </div>
      )}
      {problem && <p role="alert" className="text-sm text-destructive">{problem}</p>}
    </Dialog>
  )
}
