import Svg, { Path } from "react-native-svg";
import type { ConnectorSummary } from "@nexus/kit";
import { Icon } from "@/icon";
import { markTint } from "@/integrations";
import { useTheme } from "@/theme";

export function ConnectorMark({ mark, size = 20 }: { mark?: ConnectorSummary["icon"]; size?: number }) {
  const theme = useTheme();
  if (!mark) return <Icon name="connector" size={size} color={theme.muted} />;
  return (
    <Svg width={size} height={size} viewBox="0 0 24 24" accessibilityElementsHidden importantForAccessibility="no">
      <Path d={mark.path} fill={markTint(mark.hex) ?? theme.foreground} />
    </Svg>
  );
}
