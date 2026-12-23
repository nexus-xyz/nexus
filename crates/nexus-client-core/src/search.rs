//! Search over everything a person can see: `GET /v1/search`.

use serde_json::Value;

use crate::Result;
use crate::http::{Http, Method, call};
use crate::url::enc;

/// `GET`: what matches `query` among chats, artifacts, people, teams and models (the palette's six best).
pub fn search(query: &str) -> String {
    format!(
        "/v1/search?q={}&types=chats,artifacts,people,teams,models&limit=6",
        enc(query)
    )
}

/// What matches `query`, in Gateway's order.
pub async fn find<H: Http>(http: &H, query: &str) -> Result<Vec<SearchHit>> {
    let answer = call(http, Method::GET, &search(query), None).await?;
    Ok(SearchHit::from_response(&answer))
}

/// One result of `GET /v1/search`, as the palette lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    /// The group's label: Sessions, Artifacts, People, Teams, Models.
    pub group: String,
    /// `session`, `artifact`, `member`, `invitation`, `team`, `model` or `policy`.
    pub entity: String,
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    /// Nexus UI's path for it (`/app/<org>/sessions/<id>#m-<message>`).
    pub url: String,
}

impl SearchHit {
    /// The hits of a search response, group by group.
    pub fn from_response(response: &Value) -> Vec<SearchHit> {
        let text = |value: &Value, name: &str| value.get(name).and_then(Value::as_str).map(String::from);
        let list = |value: &Value, name: &str| value.get(name).and_then(Value::as_array).cloned().unwrap_or_default();
        let mut hits = Vec::new();
        for group in list(response, "groups") {
            let label = text(&group, "label").unwrap_or_default();
            hits.extend(list(&group, "results").iter().filter_map(|hit| {
                Some(SearchHit {
                    group: label.clone(),
                    entity: text(hit, "entity").unwrap_or_default(),
                    id: text(hit, "id")?,
                    title: text(hit, "title").filter(|title| !title.is_empty())?,
                    subtitle: text(hit, "subtitle").filter(|subtitle| !subtitle.is_empty()),
                    url: text(hit, "url").unwrap_or_default(),
                })
            }));
        }
        hits
    }
}
