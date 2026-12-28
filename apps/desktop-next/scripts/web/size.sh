#!/usr/bin/env bash
# The push already measures both sizes in a browser with the fake server.
set -euo pipefail
runs="repos/$GITHUB_REPOSITORY/actions"
for attempt in {1..60}; do
  run=$(timeout 20 gh api "$runs/workflows/desktop-next.yml/runs?event=push&branch=main&head_sha=$GITHUB_SHA" --jq '.workflow_runs[0].id // empty')
  if [[ -n "$run" ]]; then
    result=$(timeout 20 gh api "$runs/runs/$run/jobs?per_page=100" --jq '.jobs[] | select(.name == "draws and size") | .conclusion // empty')
    if [[ "$result" == success ]]; then
      echo "Both size limits passed in run $run."
      exit 0
    fi
    if [[ -n "$result" ]]; then echo "Size check: $result"; exit 1; fi
  fi
  sleep 30
done
echo 'No successful size check on this push.'
exit 1
