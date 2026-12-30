use super::*;

fn jwt(claims: &str) -> String {
    let part = |text: &str| BASE64URL.encode(text).trim_end_matches('=').to_string();
    format!("{}.{}.{}", part(r#"{"alg":"RS256"}"#), part(claims), "c2ln".repeat(10))
}

fn hidden(text: &str) -> String {
    let mut out = text.to_string();
    for (start, end) in ranges(text).into_iter().rev() {
        out.replace_range(start..end, "*");
    }
    out
}

#[test]
fn whole_tokens_are_found_wherever_they_stand() {
    let claude = format!("sk-ant-oat01-{}", "fixture-".repeat(5));
    let chatgpt = jwt(r#"{"iss":"https://auth.openai.com","exp":1}"#);
    for token in [&claude, &chatgpt] {
        assert_eq!(hidden(token), "*");
        assert_eq!(hidden(&format!("A={token}\\nB={token} é")), "A=*\\nB=* é");
    }
    assert_eq!(hidden(&format!("{claude} {chatgpt}")), "* *");
}

#[test]
fn what_is_no_plan_login_stays() {
    let other = jwt(r#"{"iss":"https://accounts.example.com"}"#);
    let cut = jwt(r#"{"iss":"https://auth.openai.com"}"#);
    let cut = &cut[..cut.rfind('.').expect("a dot") + 4];
    for text in [
        "sk-ant-oat01-short",
        "sk-ant-oat",
        "sk-ant-api03-fixture-fixture-fixture",
        "eyJ",
        "eyJhbGciOiJSUzI1NiJ9.",
        "eyJhbGciOiJSUzI1NiJ9.eyJ",
        &other,
        cut,
    ] {
        assert_eq!(hidden(text), text);
    }
}
