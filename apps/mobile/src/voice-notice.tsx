import { useEffect, useState } from "react";
import { Linking, Pressable, StyleSheet, Text } from "react-native";
import Reanimated, { useAnimatedStyle, useSharedValue, withTiming } from "react-native-reanimated";
import { scheduleOnRN } from "react-native-worklets";
import { haptic } from "@/haptics";
import { Icon } from "@/icon";
import { CALL, timing } from "@/motion";
import { font, text, type Theme } from "@/theme";
import type { CallNotice } from "@/voice-call";

const ACTION: Record<CallNotice["action"], string> = { settings: "Open Settings", text: "Switch to text", dismiss: "Dismiss" };

/**
 * A call's notice above the composer (board M5): what went wrong and its one action: Open Settings, Switch to text or
 * Dismiss.
 * It rises 8 pt and fades in over 220 ms, and leaves faster, 160 ms, sinking 4 pt. A notice that goes while it comes
 * turns back from where it is. The dock grows upward, so the composer stays put.
 */
export function CallNoticeView({ notice, theme, onText, onDismiss }: { notice: CallNotice | undefined; theme: Theme; onText: () => void; onDismiss: () => void }) {
  // The words stay while it leaves.
  const [kept, setKept] = useState(notice);
  const progress = useSharedValue(0);
  const leaving = useSharedValue(false);
  useEffect(() => {
    if (notice) {
      setKept(notice);
      leaving.set(false);
      progress.set(withTiming(1, timing(CALL.notice.in, CALL.easing)));
      return;
    }
    leaving.set(true);
    progress.set(
      withTiming(0, timing(CALL.notice.out, CALL.quiet), (finished) => {
        if (finished) scheduleOnRN(setKept, undefined);
      }),
    );
  }, [notice, progress, leaving]);
  const style = useAnimatedStyle(() => ({
    opacity: progress.get(),
    transform: [{ translateY: (1 - progress.get()) * (leaving.get() ? CALL.notice.sink : CALL.notice.rise) }],
  }));
  if (!kept) return null;
  const { action } = kept;
  return (
    <Reanimated.View style={[styles.notice, { backgroundColor: theme.card, borderColor: theme.border }, style]} accessibilityRole="alert">
      <Icon name="warning" size={15} color={theme.danger} />
      <Text style={[styles.body, { color: theme.muted }]}>
        {kept.title ? <Text style={[styles.title, { color: theme.foreground }]}>{`${kept.title}. `}</Text> : null}
        {kept.body}
      </Text>
      <Pressable
        onPress={() => {
          haptic("tap");
          if (action === "settings") void Linking.openSettings();
          else if (action === "dismiss") onDismiss();
          else onText();
        }}
        style={({ pressed }) => [styles.action, { borderColor: theme.border }, pressed && styles.pressed]}
        accessibilityRole="button"
        hitSlop={6}
      >
        <Text style={[styles.actionText, { color: theme.foreground }]}>{ACTION[action]}</Text>
      </Pressable>
    </Reanimated.View>
  );
}

const styles = StyleSheet.create({
  notice: { flexDirection: "row", alignItems: "center", gap: 10, marginHorizontal: 12, marginBottom: 8, paddingVertical: 10, paddingLeft: 14, paddingRight: 10, borderRadius: 14, borderCurve: "continuous", borderWidth: StyleSheet.hairlineWidth },
  body: { ...text.sm, fontFamily: font.regular, flex: 1 },
  title: { fontFamily: font.medium },
  action: { minHeight: 32, justifyContent: "center", paddingHorizontal: 12, borderRadius: 999, borderWidth: StyleSheet.hairlineWidth },
  actionText: { ...text.sm, fontFamily: font.medium },
  pressed: { opacity: 0.6 },
});
