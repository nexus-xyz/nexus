//! Where a Gateway project's new sessions run when the person set it on this computer: this computer, one of their
//! servers, or the cloud (design `pag_CAq2QUD3PExg`). A server keeps the project in `gateway_run_here`, which older
//! versions read as "this computer", and names the server in `gateway_run_on`.

use super::Groups;

/// Where a Gateway project's new sessions run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunAt {
    /// Its default: the cloud, when it can start there.
    Cloud,
    Here,
    /// One of the person's servers, by its id.
    Server(String),
}

impl Groups {
    /// Where the person set Gateway project `id`'s new sessions to run.
    pub fn run_at(&self, id: &str) -> RunAt {
        if !self.gateway_run_here.contains(id) {
            return RunAt::Cloud;
        }
        match self.gateway_run_on.get(id) {
            Some(server) => RunAt::Server(server.clone()),
            None => RunAt::Here,
        }
    }

    /// The server Gateway project `id`'s new sessions run on, if the person set one.
    pub fn run_server(&self, id: &str) -> Option<&str> {
        self.gateway_run_here
            .contains(id)
            .then(|| self.gateway_run_on.get(id).map(String::as_str))
            .flatten()
    }

    /// Answers whether it changed.
    pub fn set_run_at(&mut self, id: &str, at: RunAt) -> bool {
        if self.run_at(id) == at {
            return false;
        }
        match at {
            RunAt::Cloud => {
                self.gateway_run_here.remove(id);
                self.gateway_run_on.remove(id);
            }
            RunAt::Here => {
                self.gateway_run_here.insert(id.to_string());
                self.gateway_run_on.remove(id);
            }
            RunAt::Server(server) => {
                self.gateway_run_here.insert(id.to_string());
                self.gateway_run_on.insert(id.to_string(), server);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_is_kept_apart_from_this_computer_and_the_cloud_clears_both() {
        let mut groups = Groups::default();
        assert_eq!(groups.run_at("web"), RunAt::Cloud);
        assert!(groups.set_run_at("web", RunAt::Server("devbox".into())));
        assert_eq!(groups.run_at("web"), RunAt::Server("devbox".into()));
        assert!(groups.runs_here("web"), "an older version reads it as not the cloud");
        assert!(!groups.set_run_at("web", RunAt::Server("devbox".into())));
        assert!(groups.set_runs_here("web", true));
        assert_eq!(groups.run_at("web"), RunAt::Here);
        groups.set_run_at("web", RunAt::Server("devbox".into()));
        assert!(groups.set_runs_here("web", false));
        assert_eq!(groups.run_at("web"), RunAt::Cloud);
        assert_eq!(groups.run_server("web"), None);
    }

    #[test]
    fn a_file_without_servers_still_reads_this_computer() {
        let groups: Groups = serde_json::from_str(r#"{"gateway_run_here":["web"]}"#).unwrap();
        assert_eq!(groups.run_at("web"), RunAt::Here);
    }
}
