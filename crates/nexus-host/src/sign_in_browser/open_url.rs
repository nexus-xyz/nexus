//! `nexus-host open-url <link>`: the browser shim's own command. It asks the host to open the link, and prints the link
//! in any case: the app may not be open. Its exit codes are xdg-open's: 0 opened, 1 a usage error, 4 not opened.

use std::time::Duration;

use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::UnixStream;

use super::{Answer, socket};
use crate::files::Paths;

const CONNECT_WAIT: Duration = Duration::from_secs(2);
/// Longer than the host's own wait: the person's answer when an agent's command asks.
const ANSWER_WAIT: Duration = Duration::from_secs(12 * 60);

/// Runs the command with its arguments (after `open-url`): its exit code.
pub async fn command(paths: &Paths, args: &[String]) -> i32 {
    let url = match args {
        [flag] if flag == "--version" => {
            println!("nexus-browser (nexus-host {})", crate::VERSION);
            return 0;
        }
        [url] if !url.starts_with('-') => url,
        _ => {
            eprintln!("Usage: nexus-browser <link>");
            return 1;
        }
    };
    match ask(paths, url).await {
        Ok(Answer { opened: true, .. }) => {
            eprintln!("Nexus opens this page in the session's browser. If it does not show, open this link:\n  {url}");
            0
        }
        Ok(Answer { message, .. }) => not_opened(url, message.as_deref()),
        Err(error) => not_opened(
            url,
            Some(&format!("Nexus could not reach its host on this machine: {error}")),
        ),
    }
}

async fn ask(paths: &Paths, url: &str) -> Result<Answer, String> {
    let stream = tokio::time::timeout(CONNECT_WAIT, UnixStream::connect(socket(paths)))
        .await
        .map_err(|_| "it took too long".to_owned())?
        .map_err(|error| error.to_string())?;
    let (read, mut write) = stream.into_split();
    let mut line = serde_json::json!({"url": url}).to_string();
    line.push('\n');
    write
        .write_all(line.as_bytes())
        .await
        .map_err(|error| error.to_string())?;
    let mut answer = String::new();
    tokio::time::timeout(ANSWER_WAIT, BufReader::new(read).read_line(&mut answer))
        .await
        .map_err(|_| "it took too long".to_owned())?
        .map_err(|error| error.to_string())?;
    serde_json::from_str(&answer).map_err(|_| "its answer is not one".to_owned())
}

fn not_opened(url: &str, why: Option<&str>) -> i32 {
    if let Some(why) = why {
        eprintln!("{why}");
    }
    eprintln!("Open this link in your browser:\n  {url}");
    4
}
