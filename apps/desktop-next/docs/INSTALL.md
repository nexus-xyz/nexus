# Install Nexus

This page says how to install, update and verify Nexus Desktop and the `nexus` CLI on macOS, Windows and Linux.
It is for people who install Nexus, and for anyone who answers their questions.
Each row says what works today and what is coming.

## Pick a download

| System | How | Today |
| --- | --- | --- |
| macOS 13 or later, Apple silicon or Intel | `.dmg`, or the one-line installer under [macOS](#macos) | Works. Signed and notarized. |
| macOS 11 and 12 | The older GPUI app from the download page | Works. It does not update to Nexus Desktop. |
| Windows 10 and 11, 64-bit | `.exe` installer, or the one-line installer under [Windows](#windows) | Works. Not code-signed yet. |
| Linux x86_64, glibc 2.35 or later | `.tar.xz`, or the one-line installer under [Linux](#linux) | Works. |
| Arch Linux | AUR `nexus-desktop-bin` for the older GPUI app | The older app stays at its last release. |
| The CLI, macOS and Linux | `curl -fsSL https://nexus.inc/install.sh \| bash` | Works. |
| The CLI, Windows (PowerShell) | `irm https://api.nexus.inc/install.ps1 \| iex` | Works. |
| The CLI, Arch Linux | AUR `nexus-inc-cli-bin` | Works. |

The download page is <https://nexus.inc/download>.
Every stable file also has a fixed address:

```text
https://downloads.nexus.inc/desktop/stable/<version>/<file>
https://downloads.nexus.inc/desktop/stable/latest.json      the stable feed, with the older app and `next`
```

The feed can offer the Electron app under `next`, with the oldest system it opens on.
The one-line installers take `next` when this computer can run it.
There is no Linux arm64 build of the desktop app.
The CLI has builds for macOS (arm64, x86_64), Linux (arm64, x86_64) and Windows (x86_64).

## macOS

1. Download `nexus-desktop-<version>-macos-arm64.dmg` for Apple silicon, or `-macos-x86_64.dmg` for an Intel Mac.
2. Open it and drag Nexus to Applications.
3. Open Nexus from Applications.

Or install it with one command. It downloads the release for this computer, checks its SHA-256 and opens the app.
On macOS 13 or later it takes the Electron app when the feed offers it, and otherwise the older GPUI app:

```sh
curl -fsSL https://raw.githubusercontent.com/nexus-xyz/nexus/main/apps/desktop/packaging/install/install.sh | sh
```

`https://nexus.inc/install` and `https://nexus.inc/install.sh` install the CLI, not the app: see [The CLI](#the-cli).

## Windows

```powershell
irm https://raw.githubusercontent.com/nexus-xyz/nexus/main/apps/desktop/packaging/install/install.ps1 | iex
```

This script installs Nexus Desktop. It reads the stable feed, downloads the installer, checks its SHA-256 and runs it silently.
On Windows 10 or later it takes the Electron app when the feed offers it, and otherwise the older GPUI app.
You can also download `nexus-desktop-<version>-windows-x86_64.exe` and run it.
SmartScreen may say "Windows protected your PC": click "More info", then "Run anyway". The warning goes away when the installer is code-signed.
The installer is not code-signed yet. To check the file first, compare `Get-FileHash` of the `.exe` with its line in `SHA256SUMS` from the same release: see [Verify a download](#verify-a-download).

The installer installs for your user only, in `%LOCALAPPDATA%\Programs\Nexus`. It needs no administrator rights.
Set `$env:NEXUS_NO_LAUNCH = '1'` to install without opening the app.

## Linux

```sh
curl -fsSL https://raw.githubusercontent.com/nexus-xyz/nexus/main/apps/desktop/packaging/install/install.sh | sh
```

This is the desktop app's installer. `https://nexus.inc/install` installs the CLI, not the app.
The script installs the tarball in `~/.local/share/nexus-desktop-gpui` and adds Nexus to the app menu.
It links the launcher in `~/.local/bin/nexus-desktop-gpui`. Set `NEXUS_NO_LAUNCH=1` or pass `--no-launch` to `sh -s --`
to install without opening the app.
To install the tarball by hand:

```sh
tar -xJf nexus-desktop-<version>-linux-x86_64.tar.xz
nexus-desktop-<version>-linux-x86_64/install.sh     # adds Nexus to the app menu and opens nexus:// links
```

Move the folder where you want to keep it before you run `install.sh`. Run it again after a move.

The `beside` beta also has a Debian package. Install it with `sudo apt install ./nexus-electron-<version>-linux-amd64.deb`.

## The CLI

```sh
curl -fsSL https://nexus.inc/install.sh | bash               # macOS, Linux
nexus auth login
```

On Windows, run this line in PowerShell. It needs no administrator rights:

```powershell
irm https://api.nexus.inc/install.ps1 | iex
```

It checks the download's SHA-256 and installs `nexus.exe` in `%LOCALAPPDATA%\Nexus\bin`, on your user `PATH`.
Open a new terminal, then run `nexus auth login`.
On Arch Linux, `yay -S nexus-inc-cli-bin` installs it too.
The AUR's `nexus-cli` and `nexus-cli-bin` are other projects.

## Updates

- **Nexus Desktop updates itself** when it came from a release package (`.dmg`, `.zip`, `.exe`, AppImage or the Linux folder).
  It checks at start and every 4 hours while open, downloads in the background and checks the signature.
  Settings › About and updates shows the version and lets the person check for updates, choose Stable or Beta and turn automatic updates off.
  The Electron app installs the new version when the person restarts it.
  A `.deb` installs nothing: Settings › About and updates shows a Download button for the new file.
- **The `beside` beta** uses its own update feed. Unsigned development builds do not update themselves.
- **The older GPUI app updates to Nexus Desktop through the switch.** The feed's `latest.json` carries `next`, and the older app installs that when this computer can run it.
  [RELEASE.md](RELEASE.md) says how the switch works.
- **Package managers update their own copies.** Use the package manager that installed the app.
- **The CLI**: run `nexus update`. Do not run it on a copy that Homebrew or the AUR installed.
- **Organizations** can turn off the app's updater with a managed policy. Then the organization's own tooling updates it.

A version folder is written once and never changes, so a version number always means the same files.

## Verify a download

Every file comes with a sha256 sum and a signature.

**Checksum.** `SHA256SUMS` sits beside the files of each version:

```sh
curl -fsSLO https://downloads.nexus.inc/desktop/stable/<version>/SHA256SUMS
sha256sum --ignore-missing -c SHA256SUMS                     # Linux
grep macos-arm64.dmg SHA256SUMS | shasum -a 256 -c          # macOS (macos-x86_64.dmg on Intel)
```

On Windows, compare `Get-FileHash .\nexus-desktop-<version>-windows-x86_64.exe` with the line in `SHA256SUMS`.

**Signature.** Each file has a `<file>.sig`, a minisign signature in base64. The app checks it before every update.
To check it yourself:

```sh
curl -fsSLO https://downloads.nexus.inc/desktop/stable/<version>/<file>.sig
base64 -d <file>.sig > <file>.minisig
minisign -Vm <file> -x <file>.minisig -P RWTV2Wtv4DxFZxnhT0+hFNuyZIK1OFMlMGRqiJ2yIehs0afs4/KW1Oon
```

minisign prints "Signature and comment signature verified" and a trusted comment with the file name and version.
[`build/updater-keys-stable.txt`](../build/updater-keys-stable.txt) and [`build/updater-keys.txt`](../build/updater-keys.txt)
list the public keys that the channels trust.

**macOS signature.** Apple checks it when you open the app. To check it by hand:

```sh
spctl -a -vv /Applications/Nexus.app          # "accepted", "source=Notarized Developer ID"
codesign -dv --verbose=2 /Applications/Nexus.app 2>&1 | grep -E 'Identifier|TeamIdentifier'
```

## Uninstall

- macOS: drag Nexus from Applications to the Trash.
- Windows: Settings, Apps, Nexus, Uninstall. For the CLI, delete `%LOCALAPPDATA%\Nexus` and remove its `bin` folder from your
  user `PATH`.
- Linux tarball: delete `~/.local/share/nexus-desktop-gpui`, `~/.local/bin/nexus-desktop-gpui` and
  `~/.local/share/applications/nexus-desktop-gpui.desktop`.
- Linux packages: remove the package with the same package manager you used to install it.

## Not yet

- An apt and a dnf repository, so that the system updater finds new versions. Both need a signing key.
- Code-signed Windows installers, and a winget package after that.
- Linux arm64 builds of the desktop app.
