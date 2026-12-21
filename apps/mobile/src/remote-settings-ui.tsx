import { Pressable, StyleSheet, Text, View } from "react-native";
import { haptic } from "./haptics";
import { Icon, type IconName } from "./icon";
import { ripple } from "./press";
import { font, text, useTheme } from "./theme";

/**
 * One row of a session menu, inset in its sheet with rounded corners, as iOS's menus draw a row. `icon` sits in a tile.
 * `selected` makes it a radio choice: a check, and the row's quiet fill. `opens` marks a row that opens another screen,
 * with a forward chevron. A row highlights under the finger (`press.ts`); it does not shrink, as a button does.
 */
export function RemoteChoice({ label, detail, selected, disabled, opens, icon, onPress }: { label: string; detail?: string | null; selected?: boolean; disabled?: boolean; opens?: boolean; icon?: IconName; onPress: () => void }) {
  const theme = useTheme();
  return <Pressable android_ripple={ripple(theme)} onPress={() => { haptic("selection"); onPress(); }} disabled={disabled} accessibilityRole={selected === undefined ? "button" : "radio"} accessibilityLabel={[label, detail].filter(Boolean).join(". ")} accessibilityState={{ checked: selected, disabled }}
    style={({ pressed }) => [styles.choice, { backgroundColor: pressed ? theme.glassChosen : selected ? theme.glassFill : "transparent" }]}>
    {icon ? <View style={[styles.tile, { backgroundColor: theme.glassFill, opacity: disabled ? 0.45 : 1 }]}><Icon name={icon} size={17} color={theme.foreground} /></View> : null}
    <View style={[styles.words, { opacity: disabled ? 0.45 : 1 }]}>
      <Text numberOfLines={1} style={[styles.label, { color: theme.foreground }]}>{label}</Text>
      {detail ? <Text numberOfLines={2} style={[styles.detail, { color: theme.muted }]}>{detail}</Text> : null}
    </View>
    <View style={styles.end}>{selected ? <Icon name="check" size={17} color={theme.primary} /> : opens ? <Icon name="forward" size={13} color={theme.tertiary} /> : null}</View>
  </Pressable>;
}
const styles = StyleSheet.create({
  choice: { minHeight: 56, flexDirection: "row", alignItems: "center", marginHorizontal: 8, paddingHorizontal: 12, paddingVertical: 10, gap: 12, borderRadius: 16, borderCurve: "continuous", overflow: "hidden" },
  tile: { width: 32, height: 32, borderRadius: 9, borderCurve: "continuous", alignItems: "center", justifyContent: "center" },
  words: { flex: 1, gap: 2 }, label: { ...text.body, fontFamily: font.medium }, detail: { ...text.secondary, fontFamily: font.regular },
  end: { width: 20, alignItems: "center" },
});
