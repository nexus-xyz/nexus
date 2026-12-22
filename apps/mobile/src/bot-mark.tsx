import Svg, { Path } from "react-native-svg";
import { LOOK_VIEW, lookPath, lookStrokes, type LookKey } from "./bot-look";

/** One bot's mark, the desktop Facets outline at `size` pixels. */
export function BotMark({ look, size, color }: { look: LookKey; size: number; color: string }) {
  const lines = lookStrokes(look, size);
  const box = LOOK_VIEW * 2;
  return (
    <Svg width={size} height={size} viewBox={`${-LOOK_VIEW} ${-LOOK_VIEW} ${box} ${box}`}>
      {lines.map((line, index) => (
        <Path key={index} d={lookPath(line)} stroke={color} strokeWidth={line.width} fill="none" />
      ))}
    </Svg>
  );
}
