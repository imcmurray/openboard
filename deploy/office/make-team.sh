#!/usr/bin/env bash
# 👥 Writes team.json and links.txt for the office stack, run in the stack folder (needs jq).
#
#   ./make-team.sh new "Ian McMurray:admin" "Pat Doe" "Sam Roe" …   a new team (role defaults to member)
#   ./make-team.sh add "Lee Poe[:admin]"                            one more person
#   ./make-team.sh rotate "Pat Doe"                                 a new link for someone whose link leaked
#   ./make-team.sh links                                            print links.txt again
#
# Tokens are 64 hex characters from the kernel's random source, the same shape as `openboard-server
# new-token`. links.txt holds "Name  role  https://<OPENBOARD_HOSTNAME>/u/<token>/" lines. Like team.json,
# it is a password list: mode 600, never committed, and deleted once the links are sent.
# After add or rotate, run `docker compose restart openboard`: the server reads team.json only at startup.
set -euo pipefail
umask 077

team=team.json
links=links.txt
command -v jq >/dev/null || { echo "make-team.sh needs jq." >&2; exit 1; }
hostname=$(sed -n 's/^OPENBOARD_HOSTNAME=//p' .env 2>/dev/null | tail -1)
[ -n "$hostname" ] || { echo "Set OPENBOARD_HOSTNAME in .env first (cp .env.example .env)." >&2; exit 1; }

token() { od -An -N32 -tx1 /dev/urandom | tr -d ' \n'; }

# "Name[:role]" to a JSON person with a fresh token.
person() {
  local name=${1%:*} role=member
  if [[ $1 == *:* ]]; then role=${1##*:}; fi
  name=$(printf '%s' "$name" | sed 's/^ *//; s/ *$//')
  [[ $role == admin || $role == member ]] || { echo "Role must be admin or member: $1" >&2; exit 1; }
  [ -n "$name" ] && [ ${#name} -le 64 ] || { echo "A name must be 1 to 64 characters: $1" >&2; exit 1; }
  jq -n --arg name "$name" --arg token "$(token)" --arg role "$role" '{name: $name, token: $token, role: $role}'
}

# Writes team.json through a temp file, so a failed run never leaves half a file. The new file is
# yours with mode 600, so the server can't read it until you chown it back (README.md, Configure).
save() {
  local next
  next=$(mktemp "./.team.XXXXXX")
  cat > "$next"
  # The server refuses names that differ only in case ("Ada" and "ada"), so this does too.
  if ! jq -e '.people | length > 0 and (map(.name | ascii_downcase) | length == (unique | length))' "$next" >/dev/null; then
    rm -f "$next"
    echo "The team needs at least one person, and names must be unique (ignoring case)." >&2
    exit 1
  fi
  mv -f "$next" "$team"
  echo "Wrote $team. Let only the server read it: sudo chown 10001 $team && sudo chmod 400 $team"
}

write_links() {
  jq -r --arg host "$hostname" '.people[] | "\(.name)\t\(.role)\thttps://\($host)/u/\(.token)/"' "$team" \
    | column -t -s $'\t' > "$links"
  chmod 600 "$links"
  echo "Wrote $links: send each person only their own line, then delete it (shred -u $links)."
}

case ${1:-} in
  new)
    shift
    [ $# -gt 0 ] || { echo "Name at least one person." >&2; exit 1; }
    [ ! -e "$team" ] || { echo "$team already exists. Use add or rotate, or move it away first." >&2; exit 1; }
    people=$(for spec in "$@"; do person "$spec"; done | jq -s '{people: .}')
    printf '%s\n' "$people" | save
    write_links
    ;;
  add)
    [ $# -eq 2 ] || { echo "Usage: $0 add \"Name[:role]\"" >&2; exit 1; }
    next=$(person "$2")
    jq --argjson person "$next" '.people += [$person]' "$team" | save
    write_links
    ;;
  rotate)
    [ $# -eq 2 ] || { echo "Usage: $0 rotate \"Name\"" >&2; exit 1; }
    jq -e --arg name "$2" 'any(.people[]; .name == $name)' "$team" >/dev/null \
      || { echo "No one named \"$2\" in $team." >&2; exit 1; }
    jq --arg name "$2" --arg token "$(token)" '(.people[] | select(.name == $name) | .token) = $token' "$team" | save
    write_links
    echo "The old link for $2 works until you run: docker compose restart openboard"
    ;;
  links)
    write_links
    ;;
  *)
    sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'
    exit 1
    ;;
esac
