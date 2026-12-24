import { runLive, runSessionOf, type Bot, type RunCard, type RunSource } from "@nexus/kit";
import { router } from "expo-router";
import { ActivityIndicator, Pressable, StyleSheet, Text, View } from "react-native";
import { useCore } from "@/auth";
import { runLine } from "@/bot-run-line";
import { haptic } from "@/haptics";
import { Markdown } from "@/markdown";
import { useRunAnswer } from "@/run-answer";
import { font, text, useTheme } from "@/theme";

/** What woke a run nobody messaged, in its card's head. */
const WOKEN: Partial<Record<RunSource, string>> = {
  time: "On its schedule",
  github: "A GitHub event",
  slack: "A Slack message",
  linear: "A Linear event",
  webhook: "A webhook",
  bot: "Another bot",
  manual: "Run by hand",
};

/**
 * One run in a bot's chat, as the desktop's run card: your message as your bubble, then the bot's answer as plain
 * full-width text, as Nexus writes, and one line when the run waits, works or stopped (`bot-run-line.ts`). Open shows
 * the run's session, with every step. A run nobody messaged says what woke it instead of a bubble.
 */
export function BotRunCard({ bot, card, cards, now, onCancel, onAgain }: {
  bot: Pick<Bot, "paused" | "pausedReason">;
  card: RunCard;
  cards: readonly RunCard[];
  now: number;
  onCancel: (run: string) => void;
  onAgain: (message: string) => void;
}) {
  const theme = useTheme();
  const core = useCore();
  const session = runSessionOf(card);
  const live = runLive(card.status);
  const answer = useRunAnswer(core, card.status === "queued" ? undefined : session, live);
  const line = runLine(bot, card, cards, now);
  const woken = card.message ? undefined : WOKEN[card.source ?? "unknown"];
  const said = answer?.kind === "answer" ? answer.text : "";
  return (
    <View style={styles.card}>
      {card.message ? (
        <View style={[styles.bubble, { backgroundColor: theme.fill }]}>
          <Text style={[styles.body, { color: theme.foreground }]} selectable>{card.message}</Text>
        </View>
      ) : woken ? (
        <Text style={[styles.woken, { color: theme.tertiary }]}>{woken}</Text>
      ) : null}
      {said ? <Markdown source={said} /> : null}
      {answer?.kind === "answer" && answer.error ? <Text style={[styles.detail, { color: theme.danger }]}>{answer.error}</Text> : null}
      {line.kind === "starting" || line.kind === "working" ? (
        <View style={styles.working} accessibilityLiveRegion="polite">
          <ActivityIndicator size="small" color={theme.muted} />
          <Text style={[styles.detail, { color: theme.muted }]}>{line.kind === "starting" ? "Starting" : "Working"}</Text>
        </View>
      ) : null}
      {line.kind === "note" ? (
        <View style={styles.note} accessibilityRole={line.trouble ? "alert" : undefined}>
          <Text style={[styles.noteTitle, { color: line.trouble ? theme.danger : theme.foreground }]}>{line.title}</Text>
          {line.detail ? <Text style={[styles.detail, { color: theme.muted }]}>{line.detail}</Text> : null}
        </View>
      ) : null}
      {/* A finished run with no words read: its outcome line is what it added to the bot's memory. */}
      {!said && !live && card.status === "done" && card.outcomeLine ? <Text style={[styles.body, { color: theme.foreground }]}>{card.outcomeLine}</Text> : null}
      {answer?.kind === "closed" && !said ? <Text style={[styles.detail, { color: theme.tertiary }]}>Only its owner can read this run.</Text> : null}
      <View style={styles.actions}>
        {line.kind === "note" && line.act === "cancel" ? <Action label="Take back" onPress={() => onCancel(card.id)} /> : null}
        {line.kind === "note" && line.act === "again" && card.message ? <Action label="Send again" onPress={() => onAgain(card.message ?? "")} /> : null}
        {session && card.status !== "queued" ? (
          <Action label="Open" hint="Shows every step of this run" onPress={() => router.push({ pathname: "/cloud-sessions/[id]", params: { id: session } })} />
        ) : null}
      </View>
    </View>
  );
}

function Action({ label, hint, onPress }: { label: string; hint?: string; onPress: () => void }) {
  const theme = useTheme();
  return (
    <Pressable
      hitSlop={8}
      onPress={() => {
        haptic("tap");
        onPress();
      }}
      accessibilityRole="button"
      accessibilityHint={hint}
      style={({ pressed }) => [styles.action, { borderColor: theme.border }, pressed && styles.pressed]}
    >
      <Text style={[styles.actionText, { color: theme.foreground }]}>{label}</Text>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  card: { gap: 10, marginBottom: 24 },
  // Your turns are the right-side bubble, as in the Assistant's thread.
  bubble: { alignSelf: "flex-end", maxWidth: "85%", paddingHorizontal: 14, paddingVertical: 9, borderRadius: 18, borderCurve: "continuous" },
  body: { ...text.base, fontFamily: font.regular },
  woken: { ...text.xs, fontFamily: font.medium },
  working: { flexDirection: "row", alignItems: "center", gap: 8 },
  note: { gap: 2 },
  noteTitle: { ...text.sm, fontFamily: font.medium },
  detail: { ...text.sm, fontFamily: font.regular },
  actions: { flexDirection: "row", gap: 8, flexWrap: "wrap" },
  action: { minHeight: 32, justifyContent: "center", paddingHorizontal: 14, borderRadius: 999, borderWidth: 1 },
  actionText: { ...text.sm, fontFamily: font.medium },
  pressed: { opacity: 0.6 },
});
