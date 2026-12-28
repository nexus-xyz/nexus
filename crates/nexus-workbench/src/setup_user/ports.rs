//! Keeps the setup's user to its own local ports while an agent works beside it. The host sets firewall rules before
//! the script starts ([`close`]) and takes them away once none of the user's processes is left ([`open`]).
//!
//! The kernel does not tell a rule who owns the port that a connection goes to, only who sends a packet. So a new local
//! connection of the user's is marked, and its first answer passes only when the user itself sends it. Later packets
//! are not checked: the kernel sends some of them for nobody, when a connection closes.
//!
//! The script reaches its own servers, name servers and the internet, and everyone else reaches what they did before.

use std::io::ErrorKind;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};

use super::{USER, sudo};

/// `sh -c CLOSE sh <user>`, as root. Fails when one rule cannot be set.
///
/// A container's port is a local one too, which leaves through another device than `lo`: a marked connection that does is
/// dropped. The user reaches other machines only through the devices of the default route, so a container's own network
/// is closed too, whatever its name. The user has no containers of its own.
///
/// No first answer tells who has a UDP port. The user sends no UDP to this machine but to a name server.
const CLOSE: &str = r#"set -eu
user="$1"; mark=0x4e58
rules() {
  routes="$(ip -o "-$3" route show default)"
  devices="$(echo "$routes" | awk '{ for (i = 1; i < NF; i++) if ($i == "dev") print $(i + 1) }' | sort -u)"
  "$1" -w 5 -t mangle -N NEXUS_SETUP
  "$1" -w 5 -t mangle -A NEXUS_SETUP -o lo -m owner --uid-owner "$user" -m conntrack --ctstate NEW -j CONNMARK --set-mark "$mark"
  "$1" -w 5 -t mangle -I OUTPUT -j NEXUS_SETUP
  "$1" -w 5 -N NEXUS_SETUP_OUT
  for device in lo $devices; do "$1" -w 5 -A NEXUS_SETUP_OUT -o "$device" -j RETURN; done
  "$1" -w 5 -A NEXUS_SETUP_OUT -j REJECT
  "$1" -w 5 -N NEXUS_SETUP
  "$1" -w 5 -A NEXUS_SETUP -m owner --uid-owner "$user" -j NEXUS_SETUP_OUT
  "$1" -w 5 -A NEXUS_SETUP -o lo -p udp ! --dport 53 -m owner --uid-owner "$user" -m conntrack --ctstate NEW -j REJECT
  "$1" -w 5 -A NEXUS_SETUP -m connmark ! --mark "$mark" -j RETURN
  "$1" -w 5 -A NEXUS_SETUP ! -o lo -j DROP
  "$1" -w 5 -A NEXUS_SETUP -m conntrack --ctdir ORIGINAL -j RETURN
  "$1" -w 5 -A NEXUS_SETUP -m owner --uid-owner "$user" -j RETURN
  "$1" -w 5 -A NEXUS_SETUP -p tcp ! --tcp-flags SYN,ACK SYN,ACK -j RETURN
  "$1" -w 5 -A NEXUS_SETUP -p tcp --sport 53 -j RETURN
  "$1" -w 5 -A NEXUS_SETUP -p udp --sport 53 -j RETURN
  "$1" -w 5 -A NEXUS_SETUP -p "$2" -j RETURN
  "$1" -w 5 -A NEXUS_SETUP -j DROP
  "$1" -w 5 -I OUTPUT -j NEXUS_SETUP
}
rules iptables icmp 4
! grep -qs . /proc/net/if_inet6 || rules ip6tables icmpv6 6
"#;

/// `sh -c OPEN`, as root. Takes away what is there of [`CLOSE`], also of a run that was cut off.
const OPEN: &str = r#"for tables in iptables ip6tables; do
  command -v "$tables" >/dev/null || continue
  for table in mangle filter; do
    for chain in NEXUS_SETUP NEXUS_SETUP_OUT; do
      "$tables" -w 5 -t "$table" -S "$chain" >/dev/null 2>&1 || continue
      while "$tables" -w 5 -t "$table" -D OUTPUT -j "$chain" 2>/dev/null; do :; done
      "$tables" -w 5 -t "$table" -F "$chain" && "$tables" -w 5 -t "$table" -X "$chain"
    done
  done
done
exit 0
"#;

/// As the user: connects to each address it gets, and gives up after half a second.
const KNOCK: &str = r#"for at in "$@"; do
  timeout 0.5 bash -c 'exec 3<>"/dev/tcp/$1/$2"' bash "${at% *}" "${at#* }" 2>/dev/null &
done
wait
exit 0
"#;

/// Closes others' local ports to the setup's user. Err: this machine cannot, and no rule is left.
pub(crate) fn close() -> Result<(), String> {
    // Rules that a host left when it was killed.
    open();
    let doors = Doors::make()?;
    // Without this, a machine where the user reaches no port for another reason would pass.
    doors.knock()?;
    if !doors.all_reached()? {
        return Err("the check of the rules does not work here".into());
    }
    let closed = sudo(&[
        "sh".as_ref(),
        "-c".as_ref(),
        CLOSE.as_ref(),
        "sh".as_ref(),
        USER.as_ref(),
    ])
    .and_then(|()| doors.knock())
    .and_then(|()| {
        if doors.any_reached()? {
            Err("the rules are set and do not work".into())
        } else {
            Ok(())
        }
    });
    closed.inspect_err(|_| open())
}

/// Takes the rules away. Only once no process of the user is left.
pub(crate) fn open() {
    if let Err(why) = sudo(&["sh".as_ref(), "-c".as_ref(), OPEN.as_ref()]) {
        eprintln!("nexus-workbench: could not take the setup's port rules away: {why}");
    }
}

/// Ports of the host's own, one for each kind of local address, to see whether the user reaches them.
struct Doors(Vec<TcpListener>);

impl Doors {
    fn make() -> Result<Self, String> {
        let mut doors = Vec::new();
        for at in [
            SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            SocketAddr::from((Ipv6Addr::LOCALHOST, 0)),
        ] {
            match TcpListener::bind(at).and_then(|door| door.set_nonblocking(true).map(|()| door)) {
                Ok(door) => doors.push(door),
                // A machine without IPv6.
                Err(error) if at.is_ipv6() && error.kind() == ErrorKind::AddrNotAvailable => {}
                Err(error) if at.is_ipv6() && error.raw_os_error() == Some(nix::libc::EAFNOSUPPORT) => {}
                Err(error) => return Err(format!("could not open a port: {error}")),
            }
        }
        Ok(Self(doors))
    }

    fn knock(&self) -> Result<(), String> {
        let user = [format!("--reuid={USER}"), format!("--regid={USER}")];
        let mut args: Vec<std::ffi::OsString> = vec!["setpriv".into()];
        args.extend(user.map(Into::into));
        args.extend(["--clear-groups", "--no-new-privs", "--", "bash", "-c", KNOCK, "bash"].map(Into::into));
        for door in &self.0 {
            let at = door.local_addr().map_err(|error| error.to_string())?;
            args.push(format!("{} {}", at.ip(), at.port()).into());
        }
        sudo(&args.iter().map(std::ffi::OsString::as_os_str).collect::<Vec<_>>())
    }

    /// How many ports got a connection since the last look.
    fn reached(&self) -> Result<usize, String> {
        let mut reached = 0;
        for door in &self.0 {
            match door.accept() {
                Ok(_) => reached += 1,
                Err(error) if error.kind() == ErrorKind::WouldBlock => {}
                Err(error) => return Err(format!("could not look at a port: {error}")),
            }
        }
        Ok(reached)
    }

    fn all_reached(&self) -> Result<bool, String> {
        Ok(self.reached()? == self.0.len())
    }

    fn any_reached(&self) -> Result<bool, String> {
        Ok(self.reached()? > 0)
    }
}

#[cfg(test)]
#[path = "ports_tests.rs"]
pub(super) mod tests;
