//! Purchases in the agent's browser. The agent says when a click or a typed form spends money (`purchase: true`), and
//! then Nexus asks the person every time, in every mode ([`crate::browser_routing::gate`]). As a backstop, a browser
//! refuses a click whose control says an obvious purchase word when the agent did not say either way
//! ([`looks_like_purchase`], [`UNSAID`]). The app's browser has the same list (`apps/desktop-next/src/main/web/rules.ts`).

/// The words of a control that make a click look like a purchase: whole words, in any case.
const WORDS: [&[&str]; 7] = [
    &["buy"],
    &["pay"],
    &["purchase"],
    &["subscribe"],
    &["place", "order"],
    &["checkout"],
    &["upgrade"],
];

/// What a click answers when its control looks like a purchase and the agent did not set `purchase`.
pub const UNSAID: &str = "This looks like a purchase. If it is, call again with purchase: true. If it is not, call again \
                          with purchase: false.";

/// Whether a control's own words (its text, label and title) say an obvious purchase word.
pub fn looks_like_purchase(words: &str) -> bool {
    let words: Vec<String> = words
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    WORDS.iter().any(|run| {
        words
            .windows(run.len())
            .any(|window| window.iter().zip(run.iter()).all(|(word, want)| word == want))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obvious_purchase_words_count_only_as_whole_words() {
        for words in [
            "Buy now",
            "PAY $20",
            "Place order",
            "place  your order? no. Place order",
            "Checkout",
            "Upgrade to Pro",
            "Subscribe",
            "Complete purchase",
        ] {
            assert!(looks_like_purchase(words), "{words}");
        }
        for words in [
            "Payment methods",
            "Buyer guide",
            "Place your order",
            "Add to cart",
            "Order history",
            "",
        ] {
            assert!(!looks_like_purchase(words), "{words}");
        }
    }
}
