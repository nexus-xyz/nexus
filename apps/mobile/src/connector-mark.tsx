import Svg, { Path } from "react-native-svg";
import type { ConnectorSummary } from "@nexus/kit";
import { Icon } from "@/icon";
import { useTheme } from "@/theme";

export function ConnectorMark({ mark, size = 20 }: { mark?: ConnectorSummary["icon"]; size?: number }) {
  const theme = useTheme();
  if (!mark) return <Icon name="connector" size={size} color={theme.muted} />;
  const channels = mark.hex.match(/^[a-f0-9]{6}$/i)?.[0].match(/../g);
  const ink = !channels || channels.every((c) => parseInt(c, 16) < 64) || channels.every((c) => parseInt(c, 16) > 224);
  return (
    <Svg width={size} height={size} viewBox="0 0 24 24" accessibilityElementsHidden importantForAccessibility="no">
      <Path d={mark.path} fill={ink ? theme.foreground : `#${mark.hex}`} />
    </Svg>
  );
}
