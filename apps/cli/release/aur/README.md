# The CLI's AUR package

This folder makes `nexus-inc-cli-bin`, the `nexus` CLI on the Arch User Repository. It is for whoever releases the CLI.

- `render.py` writes `PKGBUILD`, `.SRCINFO`, `LICENSE` and the install note from the release's `cli/stable/latest.json`. It pins the sha256 of the `linux-x64` and `linux-arm64` binaries.
- `update-aur.sh <version>` pushes the package to the AUR. `cli-release.yml` runs it on a stable release, after the Homebrew formula. Without `AUR_SSH_PRIVATE_KEY` in the `cli-release` environment, it skips with a notice.
- The AUR's `nexus-cli` and `nexus-cli-bin` are other projects, so the package is `nexus-inc-cli-bin`. It conflicts with the AUR packages that also install `/usr/bin/nexus`.
- After install, pacman prints a note: update with an AUR helper, not with `nexus update`.

## Set it up once

Do this after legal sign-off on the license.

1. Create the AUR account that maintains the package, on a shared team mailbox.
2. Add the public half of an Ed25519 key with no passphrase to the account.
3. Store the private half as `AUR_SSH_PRIVATE_KEY` in the `cli-release` environment.
4. The next stable release creates the package.

## Test a change

Use a clean Arch container. It needs Docker. On an arm Mac it runs under emulation.

```sh
curl -fsS -o /tmp/cli.json https://downloads.nexus.inc/cli/stable/latest.json
apps/cli/release/aur/render.py --manifest /tmp/cli.json --out /tmp/aur/nexus-inc-cli-bin
apps/cli/release/aur/check-arch.sh /tmp/aur
```

`check-arch.sh` fails unless `.SRCINFO` equals `makepkg --printsrcinfo` and the package builds, installs and runs.
It also fails on any namcap error.
