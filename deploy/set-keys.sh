#!/usr/bin/env bash
# Write the server's env file by asking for each value. From your machine:
#   ssh -t HOST /srv/detour/app/deploy/set-keys.sh
# Keys are not shown while typed and never reach the shell history.
set -euo pipefail

FILE=${ENV_FILE:-/srv/detour/.env}
umask 077

current() { [ ! -f "$FILE" ] || sed -n "s/^$1=//p" "$FILE" | tail -1; }

# ask_key NAME PROMPT
ask_key() {
    local value saved
    saved=$(current "$1")
    read -rsp "$2${saved:+ (Enter keeps the saved one)}: " value
    echo >&2
    printf '%s=%s\n' "$1" "${value:-$saved}"
}

# The database keeps the password it was created with, so make one only once.
password=$(current POSTGRES_PASSWORD)
password=${password:-$(openssl rand -hex 24)}

new=$(mktemp "$FILE.XXXXXX")
trap 'rm -f "$new"' EXIT
{
    echo "POSTGRES_PASSWORD=$password"
    ask_key GROQ_API_KEY "Groq API key"
    ask_key GEMINI_API_KEY "Gemini API key"
} > "$new"
mv "$new" "$FILE"
echo "saved $FILE"
