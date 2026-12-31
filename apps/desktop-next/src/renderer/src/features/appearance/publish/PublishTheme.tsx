import { useState } from 'react'
import { loadScenePictures, ScenePreview, useReduced } from '@/features/backgrounds'
import { notify } from '@/models/notices'
import type { OverlayProps } from '@/models/registry'
import { call } from '@/services/platform'
import { Button, Dialog } from '@/ui'
import { publishTheme } from './publish'

/**
 * Publishes the theme the person wears, exactly as it is: its colours, its layout and its background, which is shown
 * as it will be drawn. Nothing is asked but yes. The app uploads the background's pictures it holds.
 */
export function PublishTheme({ id, theme, close }: OverlayProps<'publish-theme'>) {
  const [publishing, setPublishing] = useState(false)
  const [problem, setProblem] = useState('')
  const moving = !useReduced()

  const publish = async () => {
    setPublishing(true)
    setProblem('')
    try {
      await publishTheme(call, { id, theme }, await loadScenePictures())
      notify('Theme published', { tone: 'success' })
      close()
    } catch (error) {
      setProblem((error as Error).message)
      setPublishing(false)
    }
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !publishing && close()}
      title={`Publish ${theme.name}?`}
      description={theme.background === undefined ? 'Anyone can find and use these colors.' : 'Anyone can find and use these colors and this background.'}
      className={theme.background === undefined ? undefined : 'w-[min(560px,calc(100vw-32px))]'}
      footer={
        <>
          <Button disabled={publishing} onClick={close}>Cancel</Button>
          <Button variant="primary" loading={publishing} onClick={() => void publish()}>Publish</Button>
        </>
      }
    >
      {theme.background !== undefined && (
        <div className="relative aspect-video w-full overflow-hidden rounded-md ring-1 ring-border">
          <ScenePreview background={theme.background} moving={moving} />
        </div>
      )}
      {problem && <p role="alert" className="text-sm text-destructive">{problem}</p>}
    </Dialog>
  )
}
