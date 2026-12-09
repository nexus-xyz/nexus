use std::collections::HashMap;
use std::time::Duration;

use super::{Installer, Source, Target, compare_versions, parse};
use crate::Result;

// The host keeps an exclusive flock for its lifetime. The PID file remains after it exits.
pub(super) const SCRIPT: &str = r#"
cloud_host_identity() {
  lock="$root/run/host.lock"
  if [ ! -e "$lock" ]; then echo stopped; return; fi
  flock -s -n -E 42 "$lock" true >/dev/null 2>&1
  case "$?" in 0) echo stopped; return ;; 42) ;; *) echo unknown; return ;; esac
  pid="$(cat "$lock" 2>/dev/null)"
  case "$pid" in ''|*[!0-9]*) echo unknown; return ;; esac
  inode="$(stat -Lc '%d:%i' "/proc/$pid/exe" 2>/dev/null)" || { echo unknown; return; }
  echo "$pid:$inode"
}
check_cloud_host() {
  if [ -n "$1" ] && [ "$(cloud_host_identity)" != "$1" ]; then
    echo "error=The Nexus host changed during setup. Reconnect to check the running version."
    exit 0
  fi
}
claim_cloud_change() {
  [ -n "$1" ] || return 0
  if ! mkdir -p "$root/run" || ! { exec 9>"$root/run/ssh-install.lock"; } || ! flock -n 9; then
    echo "error=Another SSH operation is preparing the Nexus host. Reconnect to try again."
    exit 0
  fi
  check_cloud_host "$1"
}
"#;

const OBSERVE: &str = r#"
identity="$(cloud_host_identity)"
echo "identity=$identity"
case "$identity" in stopped|unknown) exit 0 ;; esac
proc="/proc/${identity%%:*}/exe"
exe="$(readlink "$proc" 2>/dev/null)"
version=""
case "$exe" in */nexus-host|*/"nexus-host (deleted)") version="$("$proc" version 2>/dev/null)" ;; esac
check_cloud_host "$identity"
case "$version" in "nexus-host "*) echo "binary=${version#nexus-host }" ;; esac
case "$exe" in
  "$root"/*/nexus-host)
    dir="${exe#"$root"/}"
    dir="${dir%/nexus-host}"
    case "$dir" in ''|.|..|*/*) ;; *) echo "dir=$dir" ;; esac
    ;;
esac
echo "os=$(uname -s)"
echo "arch=$(uname -m)"
echo "installed=yes"
echo "started=already"
echo "kept=yes"
echo "token=$(cat "$root/token" 2>/dev/null)"
"#;

pub(super) struct CloudHost {
    identity: String,
    fields: HashMap<String, String>,
}

impl CloudHost {
    pub(super) async fn observe(installer: &Installer) -> Result<Option<Self>> {
        // Direct targets are managed cloud machines. A development binary has no release to compare.
        if !matches!(
            (&installer.target, &installer.source),
            (Target::Direct { .. }, Source::Release { .. })
        ) {
            return Ok(None);
        }
        Self::read(installer).await.map(Some)
    }

    async fn read(installer: &Installer) -> Result<Self> {
        let output = installer.run(OBSERVE, &[], None, Duration::from_secs(20)).await?;
        let mut fields = parse(&output.stdout);
        if let Some(error) = fields.remove("error") {
            return Err(error);
        }
        let identity = fields.remove("identity").unwrap_or_default();
        if identity != "stopped"
            && fields
                .get("binary")
                .is_none_or(|version| compare_versions(version, version).is_none())
        {
            return Err(
                "The running Nexus host's version could not be verified. It is still running. Reconnect to try again."
                    .into(),
            );
        }
        Ok(Self { identity, fields })
    }

    pub(super) fn expected(cloud: Option<&Self>) -> &str {
        cloud.map_or("", |host| host.identity.as_str())
    }

    pub(super) fn was_stopped(&self) -> bool {
        self.identity == "stopped"
    }

    pub(super) fn keep<'a>(cloud: Option<&'a Self>, wanted: &str) -> Result<Option<&'a HashMap<String, String>>> {
        let Some(host) = cloud.filter(|host| !host.was_stopped()) else {
            return Ok(None);
        };
        let running = &host.fields["binary"];
        let order = compare_versions(running, wanted).ok_or_else(|| {
            "Desktop could not verify its Nexus host version. The cloud host is still running. Update Desktop and reconnect.".to_string()
        })?;
        if order.is_lt() {
            return Ok(None);
        }
        if !host.fields.contains_key("dir") {
            return Err("The cloud host is still running, but Desktop could not open it over SSH. Reconnect when the relay is online.".into());
        }
        Ok(Some(&host.fields))
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "cloud_host_tests.rs"]
mod tests;
