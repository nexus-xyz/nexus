import { StyleSheet, Text, View } from "react-native";
import { Icon } from "@/icon";
import { font, text, type Theme } from "@/theme";

/** Under a message the person said in a call: a small waveform and "Spoken". */
export function SpokenLabel({ theme }: { theme: Theme }) {
  return (
    <View style={styles.row} accessibilityLabel="Spoken">
      <Icon name="voice" size={12} color={theme.tertiary} />
      <Text style={[styles.text, { color: theme.tertiary }]}>Spoken</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: "row", alignItems: "center", justifyContent: "flex-end", gap: 4, marginTop: 4 },
  text: { ...text.caption, fontFamily: font.regular },
});
