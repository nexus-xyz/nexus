import Svg, { Path } from "react-native-svg";
import { MARK_LAYERS, MARK_VIEWBOX } from "@/nexus-mark-paths";
import { useTheme } from "@/theme";

/** The mark's frame cut to its rim (radius 88.4 and half its 0.59 line): the mark fills the box, as other providers' marks do. */
const ICON_VIEWBOX = "-90 -90 180 180";

/**
 * The Nexus mark, brand v5's F5 (Nexus AI 1), in one ink: the foreground's, on light and dark alike (the metal is for
 * marketing on black, never the product). Square, `size` points across; it keeps its own tilt and the half-width of
 * clear space around it is the caller's to leave. It only decorates: the words beside it say what it is.
 *
 * `icon` draws it as a provider's mark beside other providers' (ProviderMark): cut to its rim, with no clear space, and
 * its lines twice as heavy at 16 pt and under, easing back to the drawn weight by 32 pt. Drawn as crisp vectors at icon
 * size its line is a third of a point at most and the outer layers vanish, so it read smaller and fainter than the
 * solid marks around it.
 */
export function NexusMark({ size = 30, color, icon = false }: { size?: number; color?: string; icon?: boolean }) {
  const theme = useTheme();
  const ink = color ?? theme.foreground;
  const weight = icon ? iconWeight(size) : 1;
  return (
    <Svg width={size} height={size} viewBox={icon ? ICON_VIEWBOX : MARK_VIEWBOX} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
      {MARK_LAYERS.map((layer, n) => (
        <Path key={n} d={layer.d} fill="none" stroke={ink} strokeWidth={layer.width * weight} strokeLinejoin="round" />
      ))}
    </Svg>
  );
}

/** How much heavier the icon cut draws its lines at `size` points: 2 at 16 and under, 1 from 32. */
function iconWeight(size: number): number {
  return Math.min(2, Math.max(1, 32 / size));
}
