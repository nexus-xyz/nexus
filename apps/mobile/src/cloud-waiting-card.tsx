import type { QueuedMessage } from "@nexus/kit/protocol/types";
import { resume } from "@nexus/kit/protocol/waiting";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { Glass } from "@/glass";
import { Icon } from "@/icon";
import { CHROME_FONT_SCALE } from "@/text-size";
import { font, text, useTheme } from "@/theme";

/**
 * The messages of a cloud session that wait for their turn, over the composer. While they wait for the person, Resume
 * lets them go (`protocol/waiting.ts`). Each has Send now and Remove. The screen does not know of a usage limit: the
 * server refuses Resume then, and says why.
 */
export function CloudWaitingCard({ waiting, working, disabled, onSendNow, onRemove }: {
  waiting: readonly QueuedMessage[];
  working: boolean;
  disabled: boolean;
  onSendNow: (turn: string) => void;
  onRemove: (turn: string) => void;
}) {
  const theme = useTheme();
  if (!waiting.length) return null;
  const next = resume(waiting.map(({ held }) => held), working, false);
  return (
    <View style={styles.room}>
      <Glass style={styles.card}>
        <View style={styles.head}>
          <Text style={[styles.title, { color: theme.muted }]} accessibilityRole="header" maxFontSizeMultiplier={CHROME_FONT_SCALE}>
            {`${next === undefined ? "Queued" : "Held"} · ${waiting.length}`}
          </Text>
          {next === undefined ? null : (
            <Pressable style={styles.resume} disabled={disabled} onPress={() => onSendNow(waiting[next]!.turn)} accessibilityRole="button" testID="cloud-session-resume">
              <Text style={[styles.resumeText, { color: theme.foreground }]}>Resume</Text>
            </Pressable>
          )}
        </View>
        {waiting.map((message) => (
          <View key={message.turn} style={styles.row}>
            <View style={styles.content}>
              <Text style={[styles.message, { color: theme.foreground }]} numberOfLines={1} maxFontSizeMultiplier={CHROME_FONT_SCALE}>{message.text || "Files"}</Text>
              {message.error ? <Text style={[styles.error, { color: theme.danger }]}>{message.error.message}</Text> : null}
            </View>
            <Pressable style={styles.button} disabled={disabled} onPress={() => onRemove(message.turn)} accessibilityRole="button" accessibilityLabel={`Remove: ${message.text}`}>
              <Icon name="close" size={18} color={theme.foreground} />
            </Pressable>
            <Pressable style={styles.button} disabled={disabled} onPress={() => onSendNow(message.turn)} accessibilityRole="button" accessibilityLabel={`Send now: ${message.text}`}>
              <Icon name="send" size={18} color={theme.foreground} />
            </Pressable>
          </View>
        ))}
      </Glass>
    </View>
  );
}

const styles = StyleSheet.create({
  room: { paddingHorizontal: 12, paddingBottom: 8 },
  card: { borderRadius: 20, borderCurve: "continuous", overflow: "hidden", paddingTop: 4 },
  head: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", minHeight: 36, paddingLeft: 16 },
  title: { ...text.caption, fontFamily: font.medium },
  resume: { minHeight: 44, justifyContent: "center", paddingHorizontal: 16 },
  resumeText: { ...text.sm, fontFamily: font.medium },
  row: { flexDirection: "row", alignItems: "center", gap: 6, minHeight: 44, paddingLeft: 16, paddingRight: 4 },
  content: { flex: 1 },
  message: { ...text.secondary, fontFamily: font.regular },
  error: { ...text.xs, fontFamily: font.regular },
  button: { width: 44, height: 44, alignItems: "center", justifyContent: "center" },
});
