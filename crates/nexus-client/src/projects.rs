//! Gateway's project routes. Each path is named once here. The caller sends the call with its own transport.

/// `GET`: the organization's projects. A Gateway that keeps projects off, or is older, answers 404.
pub const LIST: &str = "/v1/projects";

/// `GET` or `PATCH` (`{"name": ...}`): one project, by its id.
pub fn one(id: &str) -> String {
    format!("{LIST}/{}", crate::url::enc(id))
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_project_s_path_encodes_its_id() {
        assert_eq!(super::one("web"), "/v1/projects/web");
        assert_eq!(super::one("a/b c"), "/v1/projects/a%2Fb%20c");
    }
}
