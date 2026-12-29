import { Composition, Folder, registerRoot } from 'remotion'
import { Orbit } from './Orbit'
import { Counter } from './Counter'

function Root() {
  return (
    <Folder name="Samples">
      <Composition id="Orbit" component={Orbit} width={960} height={540} fps={30} durationInFrames={180} />
      <Composition id="Counter" component={() => <Counter label="Square" />} width={540} height={540} fps={30} durationInFrames={180} />
    </Folder>
  )
}

registerRoot(Root)
