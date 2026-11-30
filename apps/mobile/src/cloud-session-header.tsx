import { StyleSheet, Text, View } from "react-native";
import { font, text, useTheme } from "./theme";

/**
 * The head of a cloud session's screen, at the top of its transcript: the runs-on line (P57), "Cloud · landing-page ·
 * Running", and a problem when there is one. `children` is the space under it: for a finished or paused session with
 * output, the Summary and Transcript control and, on Summary, what it made (`session-output-summary.tsx`).
 */
export function CloudSessionHeader({ place, status, problem, children }: { place: string; status: string | null; problem?: string; children?: React.ReactNode }) {
  const theme = useTheme();
  const line = [place, status].filter(Boolean).join(" · ");
  return <View style={styles.head} testID="cloud-session-header">
    <Text style={[styles.place, { color: theme.muted }]} numberOfLines={1} ellipsizeMode="middle" accessibilityLiveRegion="polite">{line}</Text>
    {problem ? <Text style={[styles.problem, { color: theme.danger }]} accessibilityRole="alert">{problem}</Text> : null}
    {children}
  </View>;
}

const styles = StyleSheet.create({
  head: { gap: 8, paddingBottom: 4 },
  place: { ...text.caption, fontFamily: font.medium },
  problem: { ...text.sm, fontFamily: font.regular },
});
