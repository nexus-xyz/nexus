use std::collections::HashMap;

/// Removes an environment variable by name, ignoring ASCII case on Windows.
pub fn remove_env_var(env: &mut HashMap<String, String>, name: &str) {
    remove_with_case_rule(env, name, cfg!(windows));
}

fn remove_with_case_rule(env: &mut HashMap<String, String>, name: &str, ignore_case: bool) {
    if ignore_case {
        env.retain(|key, _| !key.eq_ignore_ascii_case(name));
    } else {
        env.remove(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_all_spellings_only_with_case_insensitive_names() {
        let different_name = ("EXAMPLE_KEY_FILE".into(), "path".into());
        let different_case = ("Example_Key".into(), "mixed".into());
        let original = HashMap::from([
            ("EXAMPLE_KEY".into(), "canonical".into()),
            different_case.clone(),
            different_name.clone(),
        ]);

        let mut windows = original.clone();
        remove_with_case_rule(&mut windows, "EXAMPLE_KEY", true);
        assert_eq!(windows, HashMap::from([different_name.clone()]));

        let mut unix = original;
        remove_with_case_rule(&mut unix, "EXAMPLE_KEY", false);
        assert_eq!(unix, HashMap::from([different_name, different_case]));
    }
}
