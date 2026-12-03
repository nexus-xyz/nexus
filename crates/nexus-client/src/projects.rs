//! Gateway's project routes. Each path is named once here. The caller sends the call with its own transport.

use crate::url::enc;

/// `GET`: the organization's projects. A Gateway that keeps projects off, or is older, answers 404. `POST`
/// (`{"name": ..., "ownerKind"?: "person"}`): make a project.
pub const LIST: &str = "/v1/projects";

/// `GET`: the repositories the organization linked with the Nexus GitHub App. New project picks from them.
pub const LINKED_REPOS: &str = "/v1/github/repositories";

/// `GET`: the organization's people. New project adds members from them.
pub const ORG_MEMBERS: &str = "/v1/orgs/members";

/// `GET`: the organization's teams. New project adds members from them.
pub const TEAMS: &str = "/v1/teams";

/// `GET` or `PATCH` (`{"name": ...}`): one project, by its id.
pub fn one(id: &str) -> String {
    format!("{LIST}/{}", enc(id))
}

/// `PUT`: add repository `key` (`github:<id>`) to project `id`.
pub fn repo(id: &str, key: &str) -> String {
    format!("{}/repos/{}", one(id), enc(key))
}

/// `PUT` (`{"role": ...}`): add a member to project `id`. `kind` is the subject's kind (`user` or `team`).
pub fn member(id: &str, kind: &str, member: &str) -> String {
    format!("{}/members/{kind}/{}", one(id), enc(member))
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_project_s_path_encodes_its_id() {
        assert_eq!(super::one("web"), "/v1/projects/web");
        assert_eq!(super::one("a/b c"), "/v1/projects/a%2Fb%20c");
    }

    #[test]
    fn a_repo_and_a_member_path_encode_each_part() {
        assert_eq!(super::repo("p 1", "github:1"), "/v1/projects/p%201/repos/github%3A1");
        assert_eq!(
            super::member("p1", "user", "carol"),
            "/v1/projects/p1/members/user/carol"
        );
    }
}
