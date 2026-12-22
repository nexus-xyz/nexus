//! A Gateway project's own copy on one of the person's servers (design `pag_CAq2QUD3PExg`): the folder its set-up
//! dialog cloned there, or the one the person chose in Project settings › Servers. A server's project ids are its
//! host's, so each link is kept under its server. One folder per project per server is its copy, as on this computer.
//! These links are this computer's: they never go to its runner, whose project links are for its own folders.

use super::Groups;

impl Groups {
    /// The Gateway project whose own copy on server `machine` is that server's project `project`, if any.
    pub fn gateway_server_link(&self, machine: &str, project: &str) -> Option<&str> {
        self.gateway_server_links.get(machine)?.get(project).map(String::as_str)
    }

    /// Server `machine`'s project that is Gateway project `gateway`'s own copy there, if any.
    pub fn gateway_server_copy(&self, machine: &str, gateway: &str) -> Option<&str> {
        self.gateway_server_links
            .get(machine)?
            .iter()
            .find(|(_, linked)| *linked == gateway)
            .map(|(project, _)| project.as_str())
    }

    /// Make server `machine`'s project `project` Gateway project `gateway`'s one copy there: another folder of that
    /// server linked to it before leaves it. Answers whether it changed.
    pub fn replace_gateway_server_link(&mut self, machine: &str, project: &str, gateway: &str) -> bool {
        let links = self.gateway_server_links.entry(machine.to_string()).or_default();
        if links.get(project).map(String::as_str) == Some(gateway)
            && links.values().filter(|g| *g == gateway).count() == 1
        {
            return false;
        }
        links.retain(|_, linked| linked != gateway);
        links.insert(project.to_string(), gateway.to_string());
        true
    }

    /// Forget server `machine`'s copy of Gateway project `gateway` (Unlink this folder): nothing on the server
    /// changes. Answers the project that was its copy, if any.
    pub fn remove_gateway_server_link(&mut self, machine: &str, gateway: &str) -> Option<String> {
        let links = self.gateway_server_links.get_mut(machine)?;
        let project = links
            .iter()
            .find(|(_, linked)| *linked == gateway)
            .map(|(project, _)| project.clone())?;
        links.remove(&project);
        if links.is_empty() {
            self.gateway_server_links.remove(machine);
        }
        Some(project)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Groups, load_at, save_at};

    #[test]
    fn one_copy_per_project_per_server_and_each_server_keeps_its_own() {
        let mut groups = Groups::default();
        assert!(groups.replace_gateway_server_link("devbox", "p_a", "lab"));
        assert!(
            !groups.replace_gateway_server_link("devbox", "p_a", "lab"),
            "the same link again"
        );
        assert!(
            groups.replace_gateway_server_link("gpu", "p_a", "lab"),
            "another server's ids are its own"
        );
        assert!(groups.replace_gateway_server_link("devbox", "p_b", "lab"));
        assert_eq!(
            groups.gateway_server_link("devbox", "p_a"),
            None,
            "the folder before leaves the project"
        );
        assert_eq!(groups.gateway_server_copy("devbox", "lab"), Some("p_b"));
        assert_eq!(groups.gateway_server_copy("gpu", "lab"), Some("p_a"));
        assert_eq!(groups.gateway_link("p_b"), None, "never this computer's link");
        assert_eq!(
            groups.remove_gateway_server_link("devbox", "lab").as_deref(),
            Some("p_b")
        );
        assert_eq!(groups.gateway_server_copy("devbox", "lab"), None);
        assert_eq!(groups.remove_gateway_server_link("devbox", "lab"), None);
    }

    #[test]
    fn a_server_link_saves_and_reads_back() {
        let file = std::env::temp_dir().join(format!("nexus-server-links-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut groups = Groups::default();
        groups.replace_gateway_server_link("devbox", "p_a", "lab");
        save_at(&file, "org", &groups).expect("saved");
        let read = load_at(&file, "org").expect("read");
        assert_eq!(read.gateway_server_link("devbox", "p_a"), Some("lab"));
        let _ = std::fs::remove_file(&file);
    }
}
