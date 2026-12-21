import { router } from "expo-router";
import { useEffect } from "react";
import { Text, View, StyleSheet } from "react-native";
import { ago, spokenAgo } from "./ago";
import { useCore } from "./auth";
import { NavRow, SessionMark } from "./nav-row";
import { sessionHref, sessionKey, sessionTitle, useSessionHistory } from "./session-history";
import { font, text, useTheme } from "./theme";

/**
 * The last three sessions under a new session's greeting, one line each as the drawer draws them: the mark,
 * the title and the age. Where each runs stays in VoiceOver's label only.
 */
export function HistorySuggestions() {
  const core = useCore();
  const history = useSessionHistory(core, 6);
  const theme = useTheme();
  useEffect(history.refresh, [history.refresh]);
  if (!history.sessions.length) return null;
  return <View style={styles.list}><Text accessibilityRole="header" style={[styles.title, { color: theme.muted }]}>Recent</Text>
    {history.sessions.slice(0, 3).map((session) => {
      const title = sessionTitle(session);
      return <NavRow key={sessionKey(session)} leading={<SessionMark />} label={title}
        meta={ago(session.updatedAt)}
        accessibilityLabel={[title, "Chat", spokenAgo(session.updatedAt)].join(", ")}
        onPress={() => router.replace(sessionHref(session))} />;
    })}
  </View>;
}
const styles = StyleSheet.create({ list: { marginHorizontal: 16, marginBottom: 12 }, title: { ...text.caption, fontFamily: font.medium, marginHorizontal: 12, marginBottom: 4 } });
