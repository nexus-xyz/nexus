import { BOT_MESSAGE_MAX } from "@nexus/kit";
import { router, useLocalSearchParams, useNavigation } from "expo-router";
import { DrawerActions } from "expo-router/react-navigation";
import { useEffect, useRef, useState, type ComponentRef } from "react";
import { ActivityIndicator, ScrollView, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useAuth } from "@/auth";
import { BotRunCard } from "@/bot-run-card";
import { ComposerSend, composerControls } from "@/composer-controls";
import { LINE, linesOf, MAX_LINES } from "@/composer-text";
import { TextInput } from "@/controls";
import { Composer } from "@/conversation-composer";
import { GlassButton } from "@/glass";
import { haptic } from "@/haptics";
import { Icon } from "@/icon";
import { Blank, Row, Section } from "@/list";
import { ScreenKeyboardAvoidingView } from "@/screen-keyboard";
import { Sheet } from "@/sheet";
import { CHROME_FONT_SCALE } from "@/text-size";
import { font, text, useTheme } from "@/theme";
import { BAR_HEIGHT, SidebarButton, TopBar } from "@/top-bar";
import { useBotChat, useBotConversations } from "@/use-bot-chat";

const INPUT_PAD = 22;
const NEAR_END = 48;
const ONE_LINE_DOCK = 6 + 4 + 44 + 6 + 6 + 17;
/** How often the run lines' clocks ("Not started yet · 3 min") move on. */
const TICK_MS = 30_000;

/**
 * A chat with one bot, as the desktop's bot chat: the conversation's runs, oldest at the top, and a box to message the
 * bot. Each message starts a run; its card shows the answer as it comes (`bot-run-card.tsx`). The menu opens the bot's
 * page, and for Nexus a new conversation or an older one: Nexus keeps many conversations, other bots one.
 */
export default function BotChat() {
  const { id } = useLocalSearchParams<{ id: string }>();
  // A new bot is a new chat: nothing carries over.
  return <Chat key={id} botId={id} />;
}

function Chat({ botId }: { botId: string }) {
  const theme = useTheme();
  const insets = useSafeAreaInsets();
  const navigation = useNavigation();
  const { orgName } = useAuth();
  const chat = useBotChat(botId);
  const [draft, setDraft] = useState("");
  const [focused, setFocused] = useState(false);
  const [lines, setLines] = useState(1);
  const [dock, setDock] = useState(ONE_LINE_DOCK);
  const [menu, setMenu] = useState(false);
  const [picking, setPicking] = useState(false);
  const [now, setNow] = useState(() => Date.now());
  const conversations = useBotConversations(botId, picking);
  const scroll = useRef<ComponentRef<typeof ScrollView>>(null);
  const atEnd = useRef(true);
  const top = insets.top + BAR_HEIGHT;
  const name = chat.bot?.name ?? (chat.nexus ? "Nexus" : "Bot");

  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), TICK_MS);
    return () => clearInterval(timer);
  }, []);

  const send = async (words = draft) => {
    if (chat.sending) return;
    haptic("tap");
    atEnd.current = true;
    if (await chat.send(words)) setDraft((now) => (now === words ? "" : now));
  };

  // Oldest first, as a chat reads; Gateway lists them newest first.
  const cards = [...chat.cards].reverse();
  const sendable = draft.trim().length > 0 && !chat.sending && !!chat.bot;
  const close = (then: () => void) => {
    setMenu(false);
    then();
  };

  return (
    <ScreenKeyboardAvoidingView style={styles.screen}>
      <View style={styles.screen} collapsable={false}>
        <ScrollView
          ref={scroll}
          style={styles.screen}
          contentContainerStyle={[styles.feed, cards.length ? null : styles.grow, { paddingTop: top + 4, paddingBottom: dock + 16 }]}
          scrollIndicatorInsets={{ top, bottom: dock }}
          keyboardDismissMode="interactive"
          keyboardShouldPersistTaps="handled"
          scrollEventThrottle={100}
          onScroll={({ nativeEvent: e }) => {
            atEnd.current = e.contentOffset.y + e.layoutMeasurement.height >= e.contentSize.height - NEAR_END;
          }}
          onContentSizeChange={() => {
            if (atEnd.current) scroll.current?.scrollToEnd({ animated: false });
          }}
          accessibilityLabel="Conversation"
        >
          {chat.loading && !cards.length ? <ActivityIndicator style={styles.loading} color={theme.muted} accessibilityLabel="Loading the conversation" /> : null}
          {!chat.loading && !cards.length && !chat.error ? (
            <View style={styles.intro}>
              <Text style={[styles.introTitle, { color: theme.foreground }]}>{name}</Text>
              {chat.bot?.job ? <Text style={[styles.quiet, { color: theme.muted }]}>{chat.bot.job}</Text> : null}
              <Text style={[styles.quiet, { color: theme.tertiary }]}>Each message starts a run in the cloud. Its answer shows here.</Text>
            </View>
          ) : null}
          {chat.error && !cards.length ? <Blank title="This chat did not load" body={chat.error} tone="danger" action={{ label: "Try again", onPress: () => void chat.open(chat.session?.id) }} /> : null}
          {chat.bot
            ? cards.map((card) => (
                <BotRunCard
                  key={card.id}
                  bot={chat.bot!}
                  card={card}
                  cards={chat.cards}
                  now={now}
                  onCancel={(run) => void chat.cancel(run)}
                  onAgain={(words) => void send(words)}
                />
              ))
            : null}
          {chat.bot?.paused ? <Text style={[styles.status, { color: theme.tertiary }]}>{name} is paused. Messages wait until it resumes.</Text> : null}
          {chat.sendError ? (
            <Text style={[styles.status, { color: theme.danger }]} accessibilityRole="alert">
              {chat.sendError}
            </Text>
          ) : null}
        </ScrollView>
        <TopBar
          left={<SidebarButton onPress={() => navigation.dispatch(DrawerActions.openDrawer())} />}
          center={
            <View style={styles.heading} accessible accessibilityRole="header" accessibilityLabel={orgName ? `${name}, ${orgName}` : name}>
              <Text style={[styles.title, { color: theme.foreground }]} numberOfLines={1} maxFontSizeMultiplier={CHROME_FONT_SCALE}>
                {name}
              </Text>
              {orgName ? (
                <Text style={[styles.where, { color: theme.tertiary }]} numberOfLines={1} maxFontSizeMultiplier={CHROME_FONT_SCALE}>
                  {orgName}
                </Text>
              ) : null}
            </View>
          }
          right={
            <GlassButton label={`${name} menu`} hint={chat.nexus ? "Conversations and the bot's page" : "The bot's page"} onPress={() => setMenu(true)}>
              <Icon name="more" size={18} color={theme.foreground} />
            </GlassButton>
          }
          centerInset={64}
        />
        <View style={styles.dock} pointerEvents="box-none" onLayout={(e) => setDock(e.nativeEvent.layout.height)}>
          <Composer theme={theme} focused={focused} box={lines > 1}>
            <View style={styles.row}>
              <TextInput
                value={draft}
                onChangeText={(value) => {
                  setDraft(value);
                  if (chat.sendError) chat.clearSendError();
                }}
                onFocus={() => setFocused(true)}
                onBlur={() => setFocused(false)}
                onContentSizeChange={(e) => setLines(linesOf(e.nativeEvent.contentSize.height - INPUT_PAD))}
                placeholder={`Message ${name}`}
                placeholderTextColor={theme.muted}
                multiline
                maxLength={BOT_MESSAGE_MAX}
                editable={!chat.sending}
                style={[styles.input, { color: theme.foreground }]}
                accessibilityLabel={`Message ${name}`}
              />
              {sendable || chat.sending ? (
                <ComposerSend theme={theme} loading={chat.sending} label="Send" onPress={() => void send()}>
                  <Icon name="send" size={16} color={theme.onPrimary} />
                </ComposerSend>
              ) : null}
            </View>
          </Composer>
        </View>
      </View>
      <Sheet visible={menu} onClose={() => setMenu(false)}>
        <Section>
          {chat.nexus ? <Row label="New conversation" icon="plus" disabled={!chat.cards.length} onPress={() => close(chat.startOver)} /> : null}
          {chat.nexus ? <Row label="Conversations" icon="history" onPress={() => close(() => setPicking(true))} /> : null}
          <Row
            label={`About ${name}`}
            detail="Its history, memory and triggers"
            icon="forward"
            onPress={() => close(() => router.push({ pathname: "/bot-overview/[id]", params: { id: botId } }))}
          />
        </Section>
      </Sheet>
      <Sheet visible={picking} onClose={() => setPicking(false)}>
        <Section title="Conversations">
          {conversations.error ? <Row label="They did not load" detail={conversations.error} disabled /> : null}
          {!conversations.sessions && !conversations.error ? <Row label="Loading" disabled /> : null}
          {conversations.sessions?.length === 0 ? <Row label="No conversations yet" disabled /> : null}
          {conversations.sessions?.map((one) => (
            <Row
              key={one.id}
              label={one.title || "Untitled conversation"}
              detail={one.updatedAt ? new Date(one.updatedAt).toLocaleString() : undefined}
              selected={one.id === chat.session?.id}
              onPress={() => {
                setPicking(false);
                void chat.open(one.id);
              }}
            />
          ))}
        </Section>
      </Sheet>
    </ScreenKeyboardAvoidingView>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  heading: { alignItems: "center", gap: 1 },
  title: { fontFamily: font.medium, fontSize: 15, lineHeight: 19 },
  where: { fontFamily: font.regular, fontSize: 11.5, lineHeight: 14 },
  dock: { position: "absolute", left: 0, right: 0, bottom: 0 },
  feed: { paddingHorizontal: 16 },
  grow: { flexGrow: 1 },
  loading: { marginTop: 24 },
  intro: { gap: 6, marginTop: 24, marginBottom: 24 },
  introTitle: { ...text.lg, fontFamily: font.medium },
  quiet: { ...text.sm, fontFamily: font.regular },
  status: { ...text.xs, fontFamily: font.regular, textAlign: "center", marginBottom: 12 },
  row: { flexDirection: "row", alignItems: "flex-end" },
  input: { ...composerControls.input, flex: 1, paddingTop: INPUT_PAD / 2, paddingBottom: INPUT_PAD / 2, maxHeight: LINE * MAX_LINES + INPUT_PAD },
});
