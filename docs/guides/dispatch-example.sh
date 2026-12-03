#!/bin/sh
# An example dispatch script for `nexus runner`. It creates nothing: each job only prints what a real script would do.
# Copy it, make it executable, and replace each `echo` with your cloud's commands.
#
#   NEXUS_RUNNER_TOKEN=nxr_… nexus runner ./dispatch-example.sh
#
# The job arrives in environment variables. The script takes no arguments.
set -eu

# Stop on a contract this script was not written for. Exit 64 means "I do not understand this job".
if [ "${NEXUS_CONTRACT:-}" != "1" ]; then
  echo "This script speaks contract 1, not ${NEXUS_CONTRACT:-unset}." >&2
  exit 64
fi

# Find the machine by its id, as a name or a tag. Never keep state on this computer's disk:
# another runner may get the next job for the same machine.
machine="nexus-${NEXUS_MACHINE_ID:?}"

case "${NEXUS_JOB:-}" in
  start)
    # Create the machine if it does not exist, start it if it is stopped, do nothing if it runs.
    echo "would start $machine as size ${NEXUS_MACHINE_SIZE:-?} from image ${NEXUS_IMAGE_VERSION:-?}"
    if [ -n "${NEXUS_SNAPSHOT_ID:-}" ]; then
      echo "would start it from the saved copy $NEXUS_SNAPSHOT_ID"
    fi
    # Then run `nexus-host bootstrap` inside it, detached, with NEXUS_BOOTSTRAP_TOKEN, NEXUS_URL and
    # NEXUS_MACHINE_ID set. Pass the token with `docker run -e`, user data or metadata, never on a command line.
    # The runner removes the token's value from the log, but do not print it.
    echo "would run nexus-host bootstrap against ${NEXUS_URL:-?}"
    # Out of capacity? Print a code and exit 75, and Nexus tries again later:
    #   echo 'nexus-result {"code":"out_of_capacity","message":"No capacity in this zone."}'
    #   exit 75
    echo 'nexus-result {"ref":"example-0001"}'
    ;;
  sleep)
    # Stop the machine and keep its disk. Stopping a stopped or missing machine is fine: exit 0.
    echo "would stop $machine and keep its disk"
    if [ -n "${NEXUS_SNAPSHOT_ID:-}" ]; then
      echo "would save a copy as $NEXUS_SNAPSHOT_ID"
    fi
    echo 'nexus-result {"disk":"kept"}'
    ;;
  delete)
    # Remove the machine and its disk. Deleting a missing machine is fine: exit 0.
    echo "would delete $machine and its disk"
    ;;
  *)
    echo "Unknown job: ${NEXUS_JOB:-unset}" >&2
    exit 64
    ;;
esac
