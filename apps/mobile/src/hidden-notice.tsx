import { Pressable, StyleSheet, Text, View } from "react-native";
import { haptic } from "@/haptics";
import type { HiddenAuthor } from "@/hidden-authors";
import { font, text, useTheme } from "@/theme";
import { useHiddenAuthors } from "@/use-hidden-authors";

/** In place of shared content whose author the person hid: what happened, and Undo. */
export function HiddenNotice({ entry }: { entry: HiddenAuthor }) {
  const theme = useTheme();
  const { unhide } = useHiddenAuthors();
  return (
    <View style={styles.box} accessibilityLiveRegion="polite">
      <Text style={[styles.title, { color: theme.foreground }]} accessibilityRole="header">You hid content from this author</Text>
      <Text style={[styles.text, { color: theme.muted }]}>It stays hidden on this phone. Nexus's team was told.</Text>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel="Undo, show content from this author"
        hitSlop={6}
        style={[styles.pill, { backgroundColor: theme.fill }]}
        onPress={() => { haptic("tap"); unhide(entry.key); }}
      >
        <Text style={[styles.pillText, { color: theme.foreground }]}>Undo</Text>
      </Pressable>
    </View>
  );
}

const styles = StyleSheet.create({
  box: { gap: 12, padding: 24 },
  title: { ...text.lg, fontFamily: font.medium },
  text: { ...text.base, fontFamily: font.regular },
  pill: { alignSelf: "flex-start", minHeight: 44, minWidth: 88, paddingHorizontal: 20, borderRadius: 999, alignItems: "center", justifyContent: "center" },
  pillText: { ...text.base, fontFamily: font.medium },
});
