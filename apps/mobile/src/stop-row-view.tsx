import type { CodeAction } from "@nexus/kit";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { Icon } from "./icon";
import { CONTINUE, CONTINUE_TEXT, type LimitRow } from "./stop-rows";
import { font, text, useTheme } from "./theme";

/**
 * The row over the composer after a turn stopped short, as the desktop app's: the plan's limit with Continue now and
 * Continue at reset, or an interrupted turn with Continue. Continue sends the desktop's words; the draft stays.
 */
export function StopRowView({ limit, interrupted, disabled, onSubmit }: { limit?: LimitRow; interrupted: boolean; disabled: boolean; onSubmit: (action: CodeAction) => void }) {
  const theme = useTheme();
  if (!limit && !interrupted) return null;
  const goOn = { kind: "send", text: CONTINUE } as const;
  return (
    <View style={[styles.row, { backgroundColor: theme.card, borderColor: theme.border }]} accessibilityRole="summary" testID={limit ? "code-limit-row" : "code-continue-row"}>
      <Text style={[styles.words, { color: theme.foreground }]} accessibilityLiveRegion="polite">{limit ? limit.text : CONTINUE_TEXT}</Text>
      <View style={styles.buttons}>
        {limit?.atReset ? (
          <RowButton label={limit.atReset.label} disabled={disabled} onPress={() => onSubmit({ kind: "continueAtReset", on: limit.atReset!.on })}
            testID="code-limit-at-reset" hint={limit.atReset.on ? "The computer sends Continue when the limit resets, while it is on." : undefined} />
        ) : null}
        {!limit || limit.continueNow ? (
          <RowButton label={limit ? "Continue now" : "Continue"} primary disabled={disabled} onPress={() => onSubmit(goOn)} testID={limit ? "code-limit-continue" : "code-continue"} />
        ) : null}
      </View>
    </View>
  );
}

function RowButton({ label, primary = false, disabled, onPress, testID, hint }: { label: string; primary?: boolean; disabled: boolean; onPress: () => void; testID: string; hint?: string }) {
  const theme = useTheme();
  return (
    <Pressable onPress={onPress} disabled={disabled} accessibilityRole="button" accessibilityState={{ disabled }} accessibilityHint={hint} testID={testID}
      style={[styles.button, primary ? { backgroundColor: theme.primary, borderColor: theme.primary } : { borderColor: theme.border }, disabled && styles.dim]}>
      {primary ? <Icon name="play" size={12} color={theme.onPrimary} /> : null}
      <Text numberOfLines={1} style={[styles.buttonText, { color: primary ? theme.onPrimary : theme.foreground }]}>{label}</Text>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  row: { marginHorizontal: 16, borderWidth: StyleSheet.hairlineWidth, borderRadius: 16, borderCurve: "continuous", paddingHorizontal: 14, paddingVertical: 10, gap: 8 },
  words: { ...text.sm, fontFamily: font.regular },
  buttons: { flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: 8 },
  button: { minHeight: 36, flexDirection: "row", alignItems: "center", gap: 6, borderWidth: 1, borderRadius: 18, paddingHorizontal: 14 },
  buttonText: { ...text.sm, fontFamily: font.medium },
  dim: { opacity: 0.4 },
});
