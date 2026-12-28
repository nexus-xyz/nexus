//! The sites a browser profile holds cookies for, to pick from before an import. It reads the host column and counts
//! rows only: no value is decrypted, so listing never asks the OS keyring.
//!
//! Hosts are grouped under the widest host the profile itself stored above them, since importing that host reads
//! them too. `studio.youtube.com` falls under `youtube.com` when the profile has a cookie for `youtube.com` or
//! `.youtube.com`. Browsers refuse cookies on public suffixes (`co.uk`), so the stored hosts give the sites without a
//! public-suffix list.

/// One host's cookies in a profile: its host as stored (`.example.com` for a domain cookie), how many unexpired,
/// unpartitioned cookies it has, and when one was last used (Unix seconds).
#[derive(Clone, Debug, PartialEq)]
pub struct HostRow {
    pub host: String,
    pub cookies: usize,
    pub last_used: Option<i64>,
}

/// A site to import: the domain to import (`youtube.com`), the other hosts that fall under it (`studio.youtube.com`),
/// its cookie count and its last use (Unix seconds).
#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    pub name: String,
    pub hosts: Vec<String>,
    pub cookies: usize,
    pub last_used: Option<i64>,
}

/// Group `rows` into sites, most recently used first, then by name.
pub fn group(rows: Vec<HostRow>) -> Vec<Site> {
    // Importing a host also reads the hosts under it, so any stored host can hold them.
    let scopes: Vec<String> = rows
        .iter()
        .map(|row| row.host.trim_start_matches('.').to_ascii_lowercase())
        .filter(|host| !host.is_empty())
        .collect();
    let mut sites: Vec<Site> = Vec::new();
    for row in rows {
        let host = row.host.trim_start_matches('.').to_ascii_lowercase();
        if host.is_empty() {
            continue;
        }
        let name = scopes
            .iter()
            .filter(|scope| super::matches(&host, std::slice::from_ref(*scope)))
            .min_by_key(|scope| scope.len())
            .cloned()
            .unwrap_or_else(|| host.clone());
        let site = match sites.iter_mut().position(|site| site.name == name) {
            Some(index) => &mut sites[index],
            None => {
                sites.push(Site {
                    name: name.clone(),
                    hosts: Vec::new(),
                    cookies: 0,
                    last_used: None,
                });
                sites.last_mut().expect("pushed")
            }
        };
        if host != name && !site.hosts.contains(&host) {
            site.hosts.push(host);
        }
        site.cookies += row.cookies;
        site.last_used = site.last_used.max(row.last_used);
    }
    for site in &mut sites {
        site.hosts.sort();
    }
    sites.sort_by(|a, b| b.last_used.cmp(&a.last_used).then_with(|| a.name.cmp(&b.name)));
    sites
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(host: &str, cookies: usize, last_used: i64) -> HostRow {
        HostRow {
            host: host.into(),
            cookies,
            last_used: Some(last_used),
        }
    }

    #[test]
    fn hosts_fall_under_the_widest_scope_the_profile_stored() {
        let sites = group(vec![
            row("studio.youtube.com", 2, 30),
            row(".youtube.com", 10, 20),
            row("www.youtube.com", 1, 10),
            row(".Studio.YouTube.com", 1, 5),
            row("github.com", 3, 40),
            row("api.github.com", 1, 50),
            row(".bbc.co.uk", 4, 1),
        ]);
        let named: Vec<(&str, Vec<&str>, usize, Option<i64>)> = sites
            .iter()
            .map(|site| {
                (
                    site.name.as_str(),
                    site.hosts.iter().map(String::as_str).collect(),
                    site.cookies,
                    site.last_used,
                )
            })
            .collect();
        assert_eq!(
            named,
            [
                // Importing github.com reads api.github.com too, so it lists under it.
                ("github.com", vec!["api.github.com"], 4, Some(50)),
                (
                    "youtube.com",
                    vec!["studio.youtube.com", "www.youtube.com"],
                    14,
                    Some(30)
                ),
                ("bbc.co.uk", vec![], 4, Some(1)),
            ]
        );
    }

    #[test]
    fn equal_last_use_sorts_by_name() {
        let sites = group(vec![row("b.com", 1, 5), row("a.com", 1, 5)]);
        assert_eq!(sites[0].name, "a.com");
    }
}
