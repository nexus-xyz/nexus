//! Who is signed in, and in which organization.

use serde::Deserialize;

use crate::error::Result;
use crate::http::{Http, Method, call, typed};

/// `GET`: who this is, their role and permissions, and the organization they are in.
pub const TENANT: &str = "/v1/tenants/me";

/// `GET` [`TENANT`]'s answer: the names a client shows.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Account {
    /// None for an organization's API key.
    #[serde(default)]
    pub user: Option<User>,
    pub tenant: Tenant,
    /// The teams the person is in.
    #[serde(default)]
    pub teams: Vec<Team>,
    /// `owner`, `admin` or `member`.
    #[serde(default)]
    pub role: Option<String>,
    /// What the person may do in the organization, such as `org.billing`. A client only hides what they cannot use with
    /// it; the server decides.
    #[serde(default)]
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Team {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct User {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Tenant {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    /// `personal` for the person's own account.
    #[serde(default)]
    pub kind: Option<String>,
}

impl Account {
    /// The person as a client names them ([`person_name`]).
    pub fn person(&self) -> Option<String> {
        let user = self.user.as_ref()?;
        person_name(user.name.as_deref(), user.email.as_deref())
    }

    /// The organization's name.
    pub fn organization(&self) -> Option<&str> {
        filled(self.tenant.name.as_deref())
    }

    /// The person's own account, not a company.
    pub fn personal(&self) -> bool {
        self.tenant.kind.as_deref() == Some("personal")
    }
}

/// What to call a person: their name, else their email address before the `@`. None: Gateway says neither.
pub fn person_name(name: Option<&str>, email: Option<&str>) -> Option<String> {
    filled(name)
        .or_else(|| filled(email?.split('@').next()))
        .map(String::from)
}

fn filled(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

/// Who the transport is signed in as.
pub async fn read<H: Http>(http: &H) -> Result<Account> {
    typed(call(http, Method::GET, TENANT, None).await?)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_person_without_a_name_goes_by_their_email() {
        let person = |user| {
            let answer = json!({ "user": user, "tenant": { "id": "ten_1", "name": null } });
            serde_json::from_value::<Account>(answer).expect("an account").person()
        };
        assert_eq!(
            person(json!({ "name": " Ada Lovelace ", "email": "ada@example.com" })).as_deref(),
            Some("Ada Lovelace")
        );
        assert_eq!(
            person(json!({ "name": " ", "email": "ada@example.com" })).as_deref(),
            Some("ada")
        );
        assert_eq!(person(json!({ "name": null, "email": null })), None);
        // An organization's API key has no person.
        assert_eq!(person(json!(null)), None);
    }
}
