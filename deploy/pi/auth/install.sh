#!/bin/bash
# SPDX-License-Identifier: AGPL-3.0-only
# Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)
# Installiert Sicherung, Update-Skript und Versions-Wächter des Tors:  sudo deploy/pi/auth/install.sh
# Pocket ID und oauth2-proxy selbst richtet die README ein; dieses Skript ändert an ihnen nichts.
set -Eeuo pipefail
cd "$(dirname "$0")"
[ "$(id -u)" -eq 0 ] || { echo "bitte mit sudo ausführen"; exit 1; }

install -o root -g root -m 0755 tradoor-auth-backup tradoor-auth-update /usr/local/sbin/
install -d -o root -g root -m 0755 /usr/local/lib/tradoor-auth
install -o root -g root -m 0755 smoke.sh /usr/local/lib/tradoor-auth/smoke.sh
[ -e /etc/tradoor-auth.conf ] || install -o root -g root -m 0644 tradoor-auth.conf.example /etc/tradoor-auth.conf
install -d -o root -g root -m 0700 /var/backups/tradoor-auth /var/lib/tradoor-auth
install -o root -g root -m 0644 tradoor-auth-backup.service tradoor-auth-backup.timer \
  tradoor-auth-watch.service tradoor-auth-watch.timer /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now tradoor-auth-backup.timer tradoor-auth-watch.timer
systemctl list-timers --no-pager tradoor-auth-backup.timer tradoor-auth-watch.timer
