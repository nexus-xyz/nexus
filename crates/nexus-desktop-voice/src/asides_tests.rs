use super::*;

#[test]
fn say_more_and_its_obvious_variants_ask_for_the_rest() {
    for words in [
        "Say more.",
        "say more",
        "More.",
        "Continue.",
        "Go on.",
        "Keep going!",
        "Read the rest.",
        "Read me the rest, please.",
        "Tell me more",
        "Nexus, continue.",
        "OK, say more.",
        "What else?",
    ] {
        assert_eq!(aside(words), Some(Aside::More), "{words}");
    }
}

#[test]
fn status_and_its_obvious_variants_ask_for_the_current_step() {
    for words in [
        "Status?",
        "status",
        "What are you doing?",
        "What are you working on?",
        "What's happening?",
        "Where are you at?",
        "Status update.",
        "How's it going?",
        "Nexus, what are you doing?",
    ] {
        assert_eq!(aside(words), Some(Aside::Status), "{words}");
    }
}

#[test]
fn an_instruction_that_starts_like_one_goes_to_the_agent() {
    for words in [
        "Continue with the refactor.",
        "Say more about the parser in the README.",
        "What are you doing with the cache? Stop that.",
        "Fix the status bar.",
        "Read the rest of the file and fix it.",
        "The rest.",
        "the rest is in the session",
        "",
    ] {
        assert_eq!(aside(words), None, "{words}");
    }
}
