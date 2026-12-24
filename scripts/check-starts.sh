#!/bin/sh
# Checks that a Linux binary really starts, by leaving the demo open for a few
# seconds. --version is not enough: it exits before the Go runtime is up.
#
#   scripts/check-starts.sh target/release/chat-cli

set -u
bin=${1:?usage: check-starts.sh BINARY}

"$bin" --version || exit 1
status=0
TERM=xterm-256color script -qec "timeout 10 '$bin' demo" /dev/null </dev/null >/dev/null 2>&1 || status=$?
# 124 means it was still running when the time was up.
if [ "$status" -ne 124 ]; then
    echo "$bin: the demo exited early, with status $status" >&2
    exit 1
fi
echo "$bin starts"
