import type { AgentBrief, AgentClient } from "@nexus/kit";
import { useEffect, useState } from "react";
import { StyleSheet, Text, View } from "react-native";
import { NexusHeader, NexusSide } from "@/assistant-bubbles";
import { briefLabel, briefTime } from "@/brief-words";
import { font, text, type Theme } from "@/theme";

/**
 * The morning brief at the top of today's thread (A1·A). Nexus writes it first, so it carries the small
 * "Nexus · 08:02" header (the Assistant canvas). Then the greeting and up to three lines as plain text, and the
 * errands that need the person beside a filled dot. Each read is quiet: off, none today or a failure shows no brief.
 */

/** Today's brief, read while `wanted`, and again when `revision` changes. Undefined while there is none to show. */
export function useTodayBrief(agent: AgentClient, wanted: boolean, revision = 0): AgentBrief | undefined {
  const [brief, setBrief] = useState<AgentBrief | undefined>();
  useEffect(() => {
    if (!wanted) return;
    const controller = new AbortController();
    agent.brief(controller.signal).then(
      (read) => !controller.signal.aborted && setBrief(read.kind === "brief" ? read.brief : undefined),
      () => undefined,
    );
    return () => controller.abort();
  }, [agent, wanted, revision]);
  return wanted ? brief : undefined;
}

export function BriefTurn({ brief, theme }: { brief: AgentBrief; theme: Theme }) {
  return (
    <NexusSide>
      <View style={styles.block}>
        <View style={styles.brief} accessible accessibilityLabel={`Today's brief. ${briefLabel(brief)}`}>
          <NexusHeader when={briefTime(brief)} theme={theme} />
          <Text style={[styles.words, { color: theme.foreground }]}>{brief.head}</Text>
          {brief.lines.map((line) => (
            <Text key={line} style={[styles.words, { color: theme.foreground }]}>
              {"• "}
              {line}
            </Text>
          ))}
          {brief.errands ? (
            <View style={styles.errands}>
              <View style={[styles.dot, { backgroundColor: theme.foreground }]} />
              <Text style={[styles.words, styles.errandsText, { color: theme.foreground }]}>{brief.errands}</Text>
            </View>
          ) : null}
        </View>
      </View>
    </NexusSide>
  );
}

// The brief keeps the transcript's metrics (`assistant-bubbles.tsx`): 17/24 prose, 4 pt in from the sides, 20 pt
// before the next speaker.
const styles = StyleSheet.create({
  block: { marginBottom: 20 },
  brief: { gap: 2, paddingHorizontal: 4 },
  words: { ...text.reading, fontFamily: font.regular },
  errands: { flexDirection: "row", alignItems: "center", gap: 8, marginTop: 4 },
  dot: { width: 8, height: 8, borderRadius: 4 },
  errandsText: { flexShrink: 1 },
});
