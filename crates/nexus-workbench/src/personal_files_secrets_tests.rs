use super::*;

// Samples shaped like a real key are joined here, so a secret scanner does not read them as one.

#[test]
fn provider_tokens_and_key_blocks() {
    assert!(looks_secret(&["token: ghp", "abcdefghijklmnopqrst1234"].join("_")));
    assert!(looks_secret("-----BEGIN OPENSSH PRIVATE KEY-----"));
    assert!(looks_secret(&["AKIA", "ABCDEFGHIJ123456"].concat()));
    assert!(!looks_secret("Run task-runner and sk-learn; see gho_ docs."));
    assert!(!looks_secret("Prefer the skills-folder-layout-explained page."));
}

#[test]
fn netrc_passwords() {
    for text in [
        "machine api.github.com\n  login ada\n  password hunter22\n",
        "machine localhost login ada password p",
        "machine git.example.org:8443 port 8443 password s3cr3t-v4lue",
    ] {
        assert!(looks_secret(text), "{text}");
    }
    for text in [
        "Use the machine password from the vault.",
        "machine learning login and password screens",
        "machine api.github.com login ada password <token>",
        "machine api.github.com login ada\nThe password is in the vault.",
        "machine api.github.com\n  login ada\n",
    ] {
        assert!(!looks_secret(text), "{text}");
    }
}

#[test]
fn passwords_in_urls() {
    for text in [
        "DATABASE_URL=postgres://app:Xk29fh2@db.internal:5432/app",
        "postgresql://app:Xk29fh2@localhost/app",
        "mysql://root:Xk29fh2@127.0.0.1:3306",
        "mongodb+srv://app:Xk29fh2@cluster0.mongodb.net/db?retryWrites=true",
        "redis://:Xk29fh2@cache:6379/0",
        "amqp://guest:Xk29fh2@rabbit/vhost",
        "git clone https://ada:Xk29fh2@github.com/org/repo",
    ] {
        assert!(looks_secret(text), "{text}");
    }
    for text in [
        "postgres://localhost:5432/app",
        "postgres://app@localhost/app",
        "postgres://app:@localhost/app",
        "Use mysql://user:pass@host/db as the shape.",
        "mongodb://<user>:<password>@host/db",
        "redis://:${REDIS_PASSWORD}@cache:6379",
        "amqp://guest:$AMQP_PASSWORD@rabbit",
        "git@github.com:org/repo.git and https://github.com/org/repo",
    ] {
        assert!(!looks_secret(text), "{text}");
    }
}

#[test]
fn aws_secret_access_keys() {
    let key = ["Zq3/vR8tLm0+Np5W", "x2Ka7Yc9Bd4Hf6Jg1Ts8Ue0V"].concat();
    for text in [
        format!("[default]\naws_secret_access_key = {key}\n"),
        format!("export AWS_SECRET_ACCESS_KEY={key}"),
        format!("{{\"SecretAccessKey\": \"{key}\"}}"),
    ] {
        assert!(looks_secret(&text), "{text}");
    }
    // AWS's documented sample key.
    let documented = ["aws_secret_access_key = ", "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY"].concat();
    for text in [
        documented.as_str(),
        "AWS_SECRET_ACCESS_KEY=",
        "AWS_SECRET_ACCESS_KEY=${{ secrets.AWS_SECRET_ACCESS_KEY }}",
        "aws_access_key_id = ASIAEXAMPLEID",
    ] {
        assert!(!looks_secret(text), "{text}");
    }
}

#[test]
fn values_given_to_secret_names() {
    for (name, value) in [
        ("export API_TOKEN=", "abc123def456"),
        ("DB_PASSWORD = ", "hunter22"),
        ("--password=", "hunter22"),
        ("\"client_secret\": ", "\"Zx9kLm2Qw8\""),
        ("SECRET_KEY=", "'django-insecure-qwertyuiopasdfgh'"),
        ("settings.apiKey = ", "\"k8s7d6f5g4h3\""),
        ("curl https://api.example.org/v1?api_key=", "a1b2c3d4e5"),
    ] {
        let text = [name, value].concat();
        assert!(looks_secret(&text), "{text}");
    }
    for text in [
        "TOKEN=",
        "API_KEY=\"\"",
        "PASSWORD=<your password>",
        "API_KEY=your-api-key-here",
        "SECRET=xxxxxxxxxxxx",
        "PASSWORD=********",
        "GITHUB_TOKEN=$GITHUB_TOKEN",
        "GH_TOKEN=$(gh auth token)",
        "TOKEN=GITHUB_TOKEN",
        "token = os.environ[\"TOKEN\"]",
        "const key = process.env.API_KEY1;",
        "apiKey: process.env.API_KEY",
        "Token: paste it into the settings page.",
        "if token == expected_token1 {",
        "MAX_TOKENS=4096",
        "TOKEN_TTL_SECONDS=86400000",
        "SORT_KEY=createdAt",
        "KEY_FILE=/etc/app/key9.pem",
        "SSH_KEY=~/.ssh/id_ed25519",
        "TOKEN_URL=https://auth.internal/oauth2/token",
        "PASSWORD=secret",
        "MONKEY=banana12345",
    ] {
        assert!(!looks_secret(text), "{text}");
    }
}
