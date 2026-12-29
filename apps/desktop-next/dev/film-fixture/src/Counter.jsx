import { AbsoluteFill, staticFile, useCurrentFrame } from 'remotion'

export function Counter({ label }) {
  const frame = useCurrentFrame()
  return (
    <AbsoluteFill style={{ background: label === 'Square' ? '#1c2130' : undefined, alignItems: 'center', justifyContent: 'center', font: '54px Sample, monospace', color: 'white' }}>
      <style>{'@font-face {font-family: Sample; src: url(' + staticFile('type.woff2') + ')}'}</style>
      <span>{label} {String(frame).padStart(3, '0')}</span>
      <div style={{ position: 'absolute', top: 0, left: 0, width: 80, height: 80, background: 'rgb(' + frame + ',48,96)' }} />
    </AbsoluteFill>
  )
}
