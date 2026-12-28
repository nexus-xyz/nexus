import type { Bot, BotMemoryItem, BotMemoryLine } from "@nexus/kit";
import { Stack, useFocusEffect, useLocalSearchParams } from "expo-router";
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, StyleSheet, Text } from "react-native";
import { botActions } from "@/bot-rules";
import { Empty, Field, Footnote, Loading, Page, Row, Section } from "@/list";
import { AdminHead } from "@/people-controls";
import { font, text, useTheme } from "@/theme";
import { useToast } from "@/toast";
import { useBotsClient, useOrgAdmin } from "@/use-bots";

/** How long typing rests before the search goes. */
const SEARCH_MS = 300;

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** The line's time and where it came from, as one detail line. */
function lineDetail(line: BotMemoryLine): string | undefined {
  const when = line.createdAt ? new Date(line.createdAt) : undefined;
  const parts = [when && !Number.isNaN(when.getTime()) ? when.toLocaleString() : undefined, line.source || undefined];
  return parts.filter(Boolean).join(" · ") || undefined;
}

/** A memory line in full: a row's own label stops at two lines. */
function Whole({ children }: { children: string }) {
  const theme = useTheme();
  return <Text style={[styles.whole, { color: theme.foreground }]}>{children}</Text>;
}

const styles = StyleSheet.create({ whole: { ...text.body, fontFamily: font.regular } });

/**
 * One bot's memory, as Gateway keeps it: what the bot wakes with, its recent log lines word for word and older parts as
 * summaries. A search shows the lines that hold every word instead. A person who may change the bot forgets a line
 * with a long press; Gateway then rebuilds the summaries above it without it.
 */
export default function BotMemory() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const bots = useBotsClient();
  const admin = useOrgAdmin();
  const toast = useToast();
  const [bot, setBot] = useState<Bot>();
  const [items, setItems] = useState<BotMemoryItem[]>();
  const [error, setError] = useState<string>();
  const [query, setQuery] = useState("");
  const [searched, setSearched] = useState("");
  const latest = useRef(0);

  const load = useCallback((q: string) => {
    const ask = ++latest.current;
    bots.memory(id, { q }).then(
      (read) => {
        if (ask !== latest.current) return;
        setItems(read);
        setSearched(q.trim());
        setError(undefined);
      },
      (e: unknown) => {
        if (ask === latest.current) setError(message(e));
      },
    );
  }, [bots, id]);

  useFocusEffect(useCallback(() => {
    bots.bot(id).then(setBot, () => undefined);
  }, [bots, id]));

  // The first read goes at once; a search goes once typing rests.
  const first = useRef(true);
  useEffect(() => {
    if (first.current) {
      first.current = false;
      load(query);
      return;
    }
    const timer = setTimeout(() => load(query), SEARCH_MS);
    return () => clearTimeout(timer);
  }, [load, query]);

  const drives = !!bot && botActions(bot, admin).length > 0;
  const name = bot?.name ?? "This bot";

  const forget = (line: BotMemoryLine) =>
    Alert.alert("Forget this line?", `${name} forgets it for good, and its summaries are rebuilt without it.`, [
      { text: "Cancel", style: "cancel" },
      {
        text: "Forget",
        style: "destructive",
        onPress: () =>
          bots.forgetLine(id, line.seq).then(
            () => {
              setItems((now) => now?.filter((item) => !(item.kind === "line" && item.seq === line.seq)));
              toast({ text: "Forgotten" });
            },
            (e: unknown) => toast({ text: message(e) }),
          ),
      },
    ]);

  return (
    <Page onRefresh={() => load(query)}>
      <Stack.Screen options={{ title: "Memory" }} />
      <AdminHead title="Memory" purpose={`What ${name} remembers between runs. Older parts are kept as summaries.`} />
      <Section>
        <Field value={query} onChangeText={setQuery} placeholder="Search memory" accessibilityLabel="Search memory" autoCorrect={false} />
      </Section>
      {/* A failed search or refresh keeps the last lines on screen, so it says so above them. */}
      {error ? <Footnote tone="danger">{items ? `Memory did not update: ${error}` : error}</Footnote> : null}
      {!items && !error ? <Loading rows={3} /> : null}
      {items ? (
        <Section footer={drives && items.some((item) => item.kind === "line") ? "Long press a line to forget it." : undefined}>
          {items.length === 0 ? <Empty>{searched ? "No line holds these words." : `${name} remembers nothing yet.`}</Empty> : null}
          {items.map((item) =>
            item.kind === "line" ? (
              <Row
                key={item.id}
                label={<Whole>{item.text}</Whole>}
                accessibilityLabel={[item.text, lineDetail(item)].filter(Boolean).join(", ")}
                detail={lineDetail(item)}
                onLongPress={drives ? () => forget(item) : undefined}
                accessibilityHint={drives ? "Long press to forget" : undefined}
              />
            ) : (
              <Row
                key={`summary:${item.level}:${item.fromSeq}`}
                label={<Whole>{item.text}</Whole>}
                accessibilityLabel={`Summary of earlier lines: ${item.text}`}
                detail="Summary of earlier lines"
                detailTone="tertiary"
              />
            ),
          )}
        </Section>
      ) : null}
    </Page>
  );
}
