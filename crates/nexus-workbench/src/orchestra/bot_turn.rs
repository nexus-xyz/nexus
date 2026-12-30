//! The Gateway client of a bot tool call (`bots`, `bot_memory`, `bot_setup`): stamped with the turn's token when the call is one
//! the agent made in the turn under way of a session Gateway owns (`crate::turn_token`).

use serde_json::Value;

use super::SERVER;
use crate::Workbench;
use crate::linked::{OrchCode, OrchError};

/// `client` for tool `name` that session `caller`'s agent calls with `arguments`, with the turn's token when it is
/// one of that turn's calls. An error when it is, but Gateway has not given the token in time.
pub(crate) async fn client(
    workbench: &Workbench,
    caller: Option<&str>,
    name: &str,
    arguments: Option<&Value>,
    client: Option<nexus_client::Client>,
) -> Result<Option<nexus_client::Client>, OrchError> {
    let (Some(gateway), Some(thread)) = (client.as_ref(), caller) else {
        return Ok(client);
    };
    match workbench.turn_token_for(thread, SERVER, name, arguments).await {
        Ok(Some(token)) => Ok(Some(gateway.with_header(nexus_client::bot_turn::HEADER, &token))),
        Ok(None) => Ok(client),
        Err(error) => Err(OrchError::new(OrchCode::Failed, error.to_string())),
    }
}
