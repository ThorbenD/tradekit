#!/bin/bash
# SPDX-License-Identifier: AGPL-3.0-only
# Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)
# Prüft von außen, dass das Tor vor der Seite steht:  deploy/pi/auth/smoke.sh https://trading.example.com
# Ohne Anmelde-Cookie muss jede Seite auf die Anmeldung umleiten (302) und jeder
# Skript-Pfad 401 liefern. Kein Pfad darf 200 liefern, außer dem eigenen
# Endpunkt des Tors. Exit 0 = alles wie erwartet.
set -uo pipefail
base=${1:?Basis-URL, z. B. https://trading.example.com}
base=${base%/}
fail=0

check() {  # check <erwartet> <pfad> [curl-Argumente …]
  local want=$1 path=$2; shift 2
  local got
  got=$(curl -sS -o /dev/null -m 15 -w '%{http_code}' "$@" "$base$path") || got="000"
  if [ "$got" = "$want" ]; then
    printf 'ok    %s  %s\n' "$got" "$path"
  else
    printf 'FEHLER %s  %s (erwartet %s)\n' "$got" "$path" "$want"
    fail=1
  fi
}

html=(-H 'Accept: text/html,application/xhtml+xml')

# Seiten: Umleitung auf die Anmeldung.
for p in / /index.html /manifest.webmanifest /online.html /favicon.ico; do
  check 302 "$p" "${html[@]}"
done
# Die Umleitung zeigt auf die Anmeldung und nicht auf die Seite selbst.
loc=$(curl -sS -o /dev/null -m 15 -w '%{redirect_url}' "${html[@]}" "$base/")
case "$loc" in
  "$base"/oauth2/*|*/authorize\?*) printf 'ok    Umleitung nach %s\n' "${loc%%\?*}" ;;
  *) printf 'FEHLER Umleitung nach %s\n' "${loc:-<keine>}"; fail=1 ;;
esac

# Skripte und Dateien: 401 ohne Umleitung.
for p in /api/health /api/catalog /api/account/me /data/smoke /assets/smoke.js; do
  check 401 "$p"
done
# Der WebSocket der Börsen-Relays.
check 401 /api/relay/ws -H 'Connection: Upgrade' -H 'Upgrade: websocket' \
  -H 'Sec-WebSocket-Version: 13' -H 'Sec-WebSocket-Key: c21va2Utc21va2Utc21va2U='
# Ein gefälschter Header öffnet nichts.
check 401 /api/health -H 'X-Forwarded-User: owner' -H 'X-Real-IP: 127.0.0.1' -H 'X-Forwarded-For: 127.0.0.1'

# Das Tor selbst antwortet.
check 200 /oauth2/ping

exit $fail
