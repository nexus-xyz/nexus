"""Run the release's engine step with fake downloads and the real jq filters."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from textwrap import dedent

WORKFLOW = Path(__file__).resolve().parents[1] / "workflows/desktop-next-release.yml"
STEP = WORKFLOW.read_text().split("id: signed\n", 1)[1].split("run: |\n", 1)[1].split("\n      - ", 1)[0]

# Each downloaded file contains its run ID. Only run 1 has a matching attestation.
FAKE_GH = r"""
gh() {
  case "$1" in
    api) jq -r "${!#}" <<< "$ARTIFACTS" ;;
    run)
      echo "$3" >> downloads
      mkdir -p "${!#}" || return 1
      echo "$3" > "${!#}/nexus-host.exe" ;;
    attestation)
      [[ "$*" == *"--repo acme/app"* && "$*" == *"--signer-workflow acme/app/.github/workflows/desktop-next-build.yml"* &&
         "$*" == *"--source-ref refs/heads/main"* && "$*" == *"--deny-self-hosted-runners"* &&
         "$*" == *"--predicate-type https://nexus.inc/attestations/desktop-next-engine/v1"* ]] || return 1
      local commit=$COMMIT system=$SYSTEM
      case "$(<"$3")" in
        1) ;;
        2) commit=wrong ;;
        3) system=linux-x64 ;;
        *) return 1 ;;
      esac
      jq -nr --arg commit "$commit" --arg system "$system" \
        "[{verificationResult:{statement:{predicate:{\$commit,\$system}}}}] | ${!#}" ;;
    *) return 1 ;;
  esac
}
"""


def artifact(run, branch="main", repo=1, expired=False):
    return {
        "expired": expired,
        "created_at": run,
        "workflow_run": {
            "id": run,
            "head_branch": branch,
            "repository_id": 1,
            "head_repository_id": repo,
        },
    }


class ReleaseEngineTest(unittest.TestCase):
    def release(self, artifacts, expected_downloads, signed=False):
        with tempfile.TemporaryDirectory() as root:
            env = dict(
                os.environ,
                ARTIFACTS=json.dumps({"artifacts": artifacts}),
                RUNNER_OS="Windows",
                RUNNER_TEMP=root,
                SYSTEM="windows-x64",
                COMMIT="a" * 40,
                GITHUB_REPOSITORY="acme/app",
                GITHUB_OUTPUT="output",
                GITHUB_STEP_SUMMARY="summary",
            )
            subprocess.run(["bash", "-eo", "pipefail", "-c", FAKE_GH + dedent(STEP)], cwd=root, env=env, check=True)
            host = Path(root, "apps/desktop-next/resources/bin/nexus-host.exe")
            output = Path(root, "output")
            if signed:
                self.assertEqual(host.read_text().strip(), "1")
                self.assertEqual(output.read_text().strip(), "engine=yes")
            else:
                self.assertFalse(host.exists())
                self.assertFalse(output.exists())
            self.assertEqual(Path(root, "downloads").read_text().split(), expected_downloads)

    def test_newer_unsigned_copy_does_not_hide_the_signed_engine(self):
        self.release([artifact(1), artifact(0), artifact(4)], ["4", "1"], signed=True)

    def test_stops_after_five_downloads(self):
        self.release([artifact(i) for i in range(1, 7)], ["6", "5", "4", "3", "2"])

    def test_no_match_falls_back_to_compilation(self):
        self.release(
            [
                artifact(7, "branch"),
                artifact(6, repo=2),
                artifact(5, expired=True),
                artifact(2),
                artifact(3),
                artifact(4),
            ],
            ["4", "3", "2"],
        )
