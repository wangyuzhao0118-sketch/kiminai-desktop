#!/bin/zsh
set -eu
export AGY_CLI_HIDE_LOGO=1 AGY_CLI_HIDE_ACCOUNT_INFO=1 AGY_CLI_AUTO_COMPACT_OVERRIDE=200K
last=$(/usr/bin/python3 -B "$KIMINAI_SERVICE/setup.py" last)
if [[ -n "$last" ]]; then set -- --conversation "$last"; fi
exec "$KIMINAI_BIN" --sandbox --settings "$PWD/agy-settings.json" "$@"
