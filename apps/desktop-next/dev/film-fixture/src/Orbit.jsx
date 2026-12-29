import { AbsoluteFill, Html5Audio, Img, Sequence, staticFile, useCurrentFrame } from 'remotion'
import { Counter } from './Counter'

export function Orbit() {
  const frame = useCurrentFrame()
  const angle = frame * Math.PI / 90
  return (
    <AbsoluteFill style={{ background: '#1c2130' }}>
      <Sequence name="First half" durationInFrames={90}>
        <AbsoluteFill style={{ background: '#263854' }} />
      </Sequence>
      <Sequence name="Second half" from={90} durationInFrames={90}>
        <AbsoluteFill style={{ background: '#49324e' }} />
      </Sequence>
      <Img src={staticFile('disc.svg')} style={{ position: 'absolute', left: 435 + Math.cos(angle) * 330, top: 225 + Math.sin(angle) * 175, width: 90 }} />
      <Counter label="Circle" />
      {Array.from({ length: 6 }, (_, index) => (
        <Sequence key={index} from={90} durationInFrames={15} layout="none">
          <Html5Audio src={staticFile('pulse.wav')} volume={0.2} />
        </Sequence>
      ))}
    </AbsoluteFill>
  )
}
