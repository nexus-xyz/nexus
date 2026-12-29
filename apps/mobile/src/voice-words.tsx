import { StyleSheet, View, type StyleProp, type TextStyle } from "react-native";
import Reanimated, { FadeIn, useReducedMotion } from "react-native-reanimated";
import { CALL } from "@/motion";

/**
 * The spoken reply while the voice says it: each word fades in over 180 ms as it begins (`voice-reveal.ts` says when).
 * The words already shown keep their place, so only the new word moves. The reply is plain spoken text, so it needs no
 * Markdown. Under Reduce Motion each word just appears. VoiceOver reads the words said so far as one label.
 */
export function SpokenWords({ text, style }: { text: string; style: StyleProp<TextStyle> }) {
  const reduce = useReducedMotion();
  const words = text.split(/\s+/).filter(Boolean);
  const wordIn = reduce ? undefined : FadeIn.duration(CALL.reply.fade).easing(CALL.easing);
  return (
    <View style={styles.row} accessible accessibilityLabel={words.join(" ")}>
      {words.map((word, k) => (
        // Keyed by place: a word on screen never fades in again as the next ones arrive.
        <Reanimated.Text key={k} entering={wordIn} style={style}>
          {k < words.length - 1 ? `${word} ` : word}
        </Reanimated.Text>
      ))}
    </View>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: "row", flexWrap: "wrap" },
});
