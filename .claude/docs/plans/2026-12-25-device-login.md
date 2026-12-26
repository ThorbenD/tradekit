# Plan: Pocket ID und oauth2-proxy statt Basic Auth

Spec: `.claude/docs/specs/2026-12-25-device-login-design.md`. Lies sie vor jeder Phase.

## Rahmen für alle Phasen

- **Kein tradoor-Code.** Alles liegt unter `deploy/pi/auth/`: Vorlagen, systemd-Units, Skripte, Anleitung. Keine Geheimnisse im Repo, nur Platzhalter.
- **Programme:** Pocket ID, oauth2-proxy und Caddy als native Linux-ARM64-Dateien von den GitHub-Releases, mit Prüfsumme. Versionen beim Start der Umsetzung neu prüfen; getestet wurden Pocket ID v3.4.0, oauth2-proxy v7.15.6, Caddy v2.11.9.
- **Commits:** mit Thorbens Git-Identität, ohne KI-Zuschreibung. Ein Commit pro abgeschlossener Aufgabe.
- **Pi:** Phasen 2 bis 4 berühren den Pi. Jede braucht vorher Thorbens ausdrückliches Ja. Phase 1 läuft nur lokal.

## Phase 1: Vorlagen und lokaler Probelauf

**Aufgaben**

1. `deploy/pi/auth/pocket-id.env.example`: `APP_URL`, `HOST=127.0.0.1`, `PORT=1411`, `TRUST_PROXY=true`, `ANALYTICS_DISABLED=true`, Verweis auf die Schlüsseldatei.
2. `deploy/pi/auth/oauth2-proxy.cfg.example`: Einstellungen aus der Spec, `client_secret_file` und `cookie_secret_file` statt Werten.
3. `deploy/pi/auth/Caddyfile.example`:
   - `trading.dreier.world { reverse_proxy 127.0.0.1:4180 }`
   - `auth.dreier.world { reverse_proxy 127.0.0.1:1411 }`
   - `:8089 { bind 127.0.0.1 … }` mit einem Platzhalter für die heutige tradoor-Konfiguration ohne Basic Auth.
4. `deploy/pi/auth/pocket-id.service` und `oauth2-proxy.service`:
   - Eigene System-Benutzer, `ProtectSystem=strict`, `NoNewPrivileges=true`, Schreibrecht nur auf das Datenverzeichnis.
   - `oauth2-proxy.service` mit `After=` und `Wants=pocket-id.service`, `Restart=on-failure`, `RestartSec=5`.
5. `deploy/pi/auth/smoke.sh <basis-url>`: ruft ohne Cookie `/`, `/index.html`, eine Datei unter `/assets/`, `/manifest.webmanifest`, `/api/health`, `/api/catalog`, einen Pfad unter `/data/` und ein WebSocket-Upgrade auf. Erwartet `302` bei Seiten und `401` bei `/api`, `/data` und WebSocket, nirgends `200`. Prüft, dass `/oauth2/sign_in` antwortet.
6. `deploy/pi/auth/README.md`: Einrichtung, Einmal-Link, „alle Geräte abmelden“, Rückweg, Update, Rückbau auf Basic Auth.

**Tests (lokal auf dem Mac)**

- Aufbau aus den Vorlagen mit `localhost`-Adressen nachstellen, tradoor-Server und Web-Bundle lokal als innere Seite.
- `smoke.sh` gegen den lokalen Aufbau: grün.
- Angemeldet: Die App lädt, `/api`-Aufrufe gehen durch, der WebSocket verbindet sich durch oauth2-proxy.
- Touch ID im Mac-Safari: Passkey anlegen, abmelden, mit Touch ID wieder anmelden. Dafür ist HTTPS mit einem lokalen Zertifikat nötig (Caddy `tls internal`).

**Abnahme:** Smoke-Skript grün, App inklusive WebSocket funktioniert angemeldet, Touch ID in Safari erfolgreich. Der Bericht sagt, dass lokal geprüft wurde.

**Stand (2026-12-26, lokal auf dem Mac, abgeschlossen):**
- Automatisch geprüft (Brave mit virtuellem Authenticator): Smoke-Skript grün (14/14; gegen die innere Seite ohne Tor 13 Fehler). Angemeldet laden App und `/api`. Der Relay-WebSocket hielt 150 s mit rund 3800 Nachrichten. Neues Gerät mit vorhandenem Passkey kommt herein. Nach dem Neustart der Dienste kommt das Gerät ohne Abfrage herein. Fremdes Gerät per Einmal-Link und per „Anderes Gerät verwenden“ (Code oder QR, auf einem angemeldeten Gerät genehmigt) kommt herein. `/oauth2/sign_out` mit Schließen des Browsers führt wieder zur Anmeldung. Ein gefälschter `X-Real-IP` wird überschrieben.
- Dabei gefunden und behoben: Ohne `Cache-Control` zeigte ein abgemeldeter Browser die App aus dem Cache mit lauter 401. Die innere Seite setzt jetzt `no-cache` außer für `/assets/`. oauth2-proxy gab Benutzer-Header weiter (`pass_basic_auth`), das ist jetzt aus.
- Von Thorben im Orca-Browser geprüft, gespiegelt aufs iPhone: Einmal-Link mit „Passkey hinzufügen“, die App öffnet sich, und nach einem Neustart des Browsers bleibt das Gerät ohne Abfrage angemeldet.
- **Offen, wandert in Phase 3:** die Anmeldung mit vorhandenem Passkey per Face ID oder Touch ID in echtem Safari. Im gespiegelten Orca-Browser erschien kein Face-ID-Dialog. Vermutlich liegt das an der Spiegelung, belegt ist es nicht.

## Phase 2: Dienste auf dem Pi einrichten (nur mit Thorbens Ja)

Basic Auth auf `trading.dreier.world` bleibt in dieser Phase unverändert aktiv.

**Aufgaben**

1. DNS-Eintrag `auth.dreier.world` auf den Pi (Thorben bzw. sein DNS-Anbieter).
2. Pocket ID und oauth2-proxy installieren: Dateien mit Prüfsumme, System-Benutzer, Verzeichnisse, Geheimnis-Dateien (`0600`), systemd-Units.
3. Caddy: Seite `auth.dreier.world` ergänzen und neu laden. Die bestehende Seite bleibt unverändert.
4. In Pocket ID:
   - Admin-Konto anlegen, Passkey registrieren.
   - Alltagskonto ohne Admin-Rechte anlegen, Gruppe `tradoor`, Einmal-Link für das Alltagskonto, Passkey im iCloud-Schlüsselbund registrieren.
   - OIDC-Client `tradoor-gate` mit Callback, PKCE, Gruppe `tradoor`, Refresh-Token-Leerlauf 525600 Minuten.
5. Prüfen, dass Pocket ID keine Statistik sendet (`ANALYTICS_DISABLED=true` wirkt). Klären, ob sich die Versionsabfrage abschalten lässt; sonst in der README vermerken.

**Abnahme:** `https://auth.dreier.world` zeigt die Pocket-ID-Anmeldung, Face ID mit dem Alltagskonto funktioniert, `systemctl status` für beide Dienste ist grün, auch nach einem Neustart des Pi.

## Phase 3: Umstellung von `trading.dreier.world` (nur mit Thorbens Ja)

**Aufgaben**

1. Die heutige Caddy-Konfiguration sichern (`Caddyfile.basic-auth.bak`), damit der Rückbau ein Befehl ist.
2. Bestehende Seite zur inneren Seite `:8089` mit `bind 127.0.0.1` machen, ohne Basic Auth. Die öffentliche Seite reicht an oauth2-proxy weiter. Caddy neu laden.
3. Prüfen, dass Updater und Healthcheck über `127.0.0.1` laufen und nicht über die öffentliche Adresse (`deploy/pi/tradoor-update`).
4. `smoke.sh https://trading.dreier.world`.
5. Geräte anmelden: iPhone-Safari, iPhone-Home-Bildschirm-App, Mac-Safari.
6. Noch vor der Home-Bildschirm-App in iPhone-Safari und Mac-Safari prüfen: Seite abmelden (`/oauth2/sign_out`), in Pocket ID abmelden, „Mit Passkey anmelden“ mit Face ID bzw. Touch ID (aus Phase 1 offen).
7. Danach die Home-Bildschirm-App prüfen: Login-Sprung auf `auth.dreier.world` und zurück, Kaltstart ohne Abfrage. Scheitert das, anhalten und mit Thorben entscheiden (Spec, Abschnitt iOS).
8. Thorben bestätigt den Widerruf-Kompromiss: nur „alle Geräte abmelden“, kein Einzel-Widerruf. Sonst Rückbau und Wechsel zu Ansatz A.

**Abnahme:**
- Smoke-Skript gegen `https://trading.dreier.world` grün.
- iPhone (Safari und Home-Bildschirm-App) und Mac öffnen die Seite nach einem Kaltstart ohne Abfrage, auch nach einem Neustart des Pi.
- „Alle Geräte abmelden“ einmal ausprobiert: Nach höchstens 1 Stunde verlangt jedes Gerät Face ID.
- Basic Auth ist entfernt, die Sicherungsdatei bleibt für den Rückbau liegen.

**Stand Phasen 2 und 3 (2026-12-26, live auf dem Pi):**
- Pocket ID v3.4.0 und oauth2-proxy v7.15.6 sind mit geprüften Prüfsummen unter `/usr/local/bin` installiert und laufen als systemd-Dienste. `auth.dreier.world` ist ein CNAME auf `trading.dreier.world` und hat ein Let's-Encrypt-Zertifikat.
- In Pocket ID gibt es das Admin-Konto `admin`, das Alltagskonto `thorben` in der Gruppe `tradoor` und den Client `tradoor-gate` (nur Gruppe `tradoor`, PKCE, Geräte-Code aus, Refresh-Token 365 Tage). Die Registrierung ist aus, ein Versuch von außen bekommt 403. Der API-Schlüssel für die Einrichtung ist wieder entfernt.
- Die Basic Auth ist entfernt. Die alte Konfiguration liegt als `/etc/caddy/Caddyfile.basic-auth.bak`.
- `smoke.sh https://trading.dreier.world` ist grün (14/14). Der Updater prüft über `127.0.0.1:8080`.
- Von Thorben bestätigt: iPhone-Safari mit Face ID, Kaltstart ohne Abfrage, Home-Bildschirm-App ohne Abfrage nach dem Kaltstart. Der Einmal-Link per `systemd-run` (README) funktionierte auf dem Pi für den Passkey des Alltagskontos.
- Behoben während der Umstellung: Die Home-Bildschirm-App startete zwei Anmeldungen zugleich, und der Rücksprung endete mit 500 (PKCE `invalid_grant`). Seitdem gilt `cookie_csrf_per_request`, und `/assets/` antwortet mit 401.
- Nicht zurückgemeldet: Mac-Safari mit Touch ID, ein Probelauf von „alle Geräte abmelden“, Thorbens ausdrückliche Bestätigung des Widerruf-Kompromisses.

## Phase 4: Betrieb

**Aufgaben**

1. `deploy/pi/auth/update.sh`: neueste Version von Pocket ID und oauth2-proxy holen, Prüfsumme prüfen, Datei tauschen, Dienst neu starten, `smoke.sh` laufen lassen. Bei Fehler die alte Datei zurück.
2. Sicherung: Pocket-ID-Datenverzeichnis (SQLite) in die bestehende Sicherung des Pi aufnehmen, falls es eine gibt; sonst in der README beschreiben.
3. README: Wie Thorben von Pocket-ID-Sicherheitsupdates erfährt (GitHub-Releases beobachten).

**Abnahme:** Ein Update-Lauf auf dem Pi mit Thorbens Ja ist erfolgreich, das Smoke-Skript ist danach grün.

**Stand Phase 4 (2026-12-26, live auf dem Pi), Entscheidungen von Thorben:** tägliche Sicherung auf dem Pi, die Kopie auf ein anderes Gerät kommt später. Der Wächter meldet nur ins Journal, ohne Telegram; `/etc/tradoor-update.conf` bleibt unverändert. Nichts wird automatisch installiert.
- `install.sh` hat `tradoor-auth-backup`, `tradoor-auth-update`, `smoke.sh` und die Timer `tradoor-auth-backup.timer` (täglich) und `tradoor-auth-watch.timer` (montags) installiert. Beide Timer sind aktiv.
- Sicherung über den Dienst: Das Archiv enthält beide Datenbanken, die Uploads, `/etc/pocket-id` und `/etc/oauth2-proxy` und hat Rechte 0600. `verify` meldet `integrity_check` ok.
- Wächter: Der Dienst ist durchgelaufen, Pocket ID v3.4.0 und oauth2-proxy v7.15.6 sind aktuell.
- Update-Skript: Der Trockenlauf beider Programme ist grün. Pocket ID wurde mit `FORCE=1` echt neu eingespielt: Sicherung, Tausch, Neustart, smoke.sh grün. Der Rückweg wurde für beide Programme mit `TRADOOR_AUTH_TEST_FAIL=1` getestet, bei Pocket ID mit Rückkopie der Daten. Danach war smoke.sh grün (14/14), die Konten `admin` und `thorben` und alle 3 Passkeys sind unverändert.
- Nicht getestet: `tradoor-auth-backup restore` auf dem Pi. Den Lauf hat die Freigabe des Agenten nicht zugelassen. Das Zurückspielen der Pocket-ID-Daten ist im Rückweg des Update-Skripts erprobt.
- Offen: eine Kopie der Archive auf ein anderes Gerät.

## Zurückgestellt: gemeinsame Anmeldung für Tor und App

Die App-Anmeldung bleibt Telegram. Die App-Sitzung gilt 400 Tage gleitend und fragt nur einmal pro neuem Browser-Kontext. Eine Kopplung (z. B. tradoor vertraut dem Header `X-Forwarded-Email` von oauth2-proxy) wäre ein eigener Entwurf mit Prüfung gegen den Schlüsselspeicher. Er entsteht nur, wenn Thorben nach Phase 3 sagt, dass ihn die Telegram-Anmeldung noch stört.
