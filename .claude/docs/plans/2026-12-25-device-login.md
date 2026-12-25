# Plan: Passkey-Tor statt Basic Auth

Spec: `.claude/docs/specs/2026-12-25-device-login-design.md`. Lies sie vor jeder Phase.

## Rahmen für alle Phasen

- **Code:** in `bins/server/src/gate/`. Upstream-Dateien werden nur an drei Stellen berührt:
  - `bins/server/src/main.rs`: Router-Merge und Start.
  - `bins/server/Cargo.toml`: `webauthn-rs`.
  - Ein Link in `web/src/components/Settings.tsx` bzw. `Account.tsx` (Phase 3).
- **Schalter:** `TRADOOR_GATE_ORIGIN`. Ist er nicht gesetzt, ist das Tor aus: keine Routen, keine Tabellen. Diese Eigenschaft wird in jeder Phase getestet.
- **Tabellen:** keine refinery-Migration. Das Modul legt `gate_*` per `CREATE TABLE IF NOT EXISTS` an.
- **PostgreSQL-Tests:** im Stil von `bins/server/src/account.rs:499-504`, also `#[tokio::test] #[ignore = "needs a Postgres at DATABASE_URL"]`, lokal mit `cargo test -p tradoor-server -- --ignored`. Jeder Test arbeitet in einem eigenen Schema bzw. räumt seine `gate_*`-Zeilen auf. Die CI hat schon einen `postgres:18-alpine`-Dienst (`.github/workflows/test.yml`). Die ignorierten Gate-Tests werden dort in den bestehenden Lauf mit `DATABASE_URL` aufgenommen.
- **Commits:** mit Thorbens Git-Identität, ohne KI-Zuschreibung. Ein Commit pro abgeschlossener Aufgabe.
- **Pi:** Nur in Phase 4, und nur nach Thorbens ausdrücklichem Ja.

## Phase 1: Gerätespeicher und `/gate/check`

**Aufgaben**

1. `gate::Store`:
   - Tabellen anlegen (`gate_meta`, `gate_credential`, `gate_device`, `gate_enrol`).
   - Lebende Token-Hashes beim Start in den Speicher laden.
   - `open_device(credential_id, name, agent) -> token`, `revoke_device`, `revoke_credential` (Kaskade), `saw` (höchstens stündlich `last_seen_at`), Leerlauf-Ablauf nach 400 Tagen.
2. Cookie-Bau und -Lesen (`tradoor_gate`, Format wie in der Spec), Token mit 64 Hex-Zeichen.
3. `GET /gate/check`:
   - `204` bei gültigem Cookie.
   - Sonst `302` auf `/gate/?next=…`, wenn `Accept` `text/html` enthält, und andernfalls `401`.
   - Cookie verlängern, wenn `saw` es meldet.
4. `next` prüfen: nur relative Pfade, `//` und `/\` werden abgewiesen.
5. Einbindung in `main.rs` nur mit gesetztem `TRADOOR_GATE_ORIGIN`.

**Tests**

- Unit: Cookie lesen (fremder Name, falsche Länge, keine Hex-Zeichen), `next`-Prüfung (Tabelle mit bösartigen Werten), Entscheidung von `check` mit und ohne `Accept`, abgelaufenes Gerät.
- PG: Tabellen werden zweimal hintereinander angelegt (idempotent). Ein Gerät wird geöffnet, ist nach einem Neustart (neuer `Store::load`) noch gültig, ist nach dem Widerruf sofort ungültig, und die Kaskade beim Löschen eines Credentials funktioniert.
- Ohne `TRADOOR_GATE_ORIGIN` antwortet `/gate/check` mit 404 und es entstehen keine `gate_*`-Tabellen.

**Abnahme:** `cargo test -p tradoor-server` und `cargo test -p tradoor-server -- --ignored` gegen PostgreSQL laufen grün, und `cargo clippy` meldet nichts Neues.

## Phase 2: Passkeys registrieren und anmelden, Tor-Seite

**Aufgaben**

1. `webauthn-rs` (Passkey-API):
   - RP-ID aus dem Host von `TRADOOR_GATE_ORIGIN`.
   - `userVerification` auf `required`, auffindbare Credentials.
   - Challenge-Zustand im Speicher mit 5 Minuten TTL, gebunden an das Cookie `gate_ceremony`.
2. Einrichtungscodes:
   - Unterbefehl `tradoor-server gate enrol --name <Gerät>` gibt einen Link `…/gate/?enrol=<code>` aus, 10 Minuten gültig und einmal nutzbar.
   - Beim ersten erfolgreichen Registrieren wird der Wiederherstellungscode erzeugt und genau einmal angezeigt.
3. Endpunkte:
   - `POST /gate/register/{start,finish}` (nur mit Code oder gültigem Geräte-Cookie).
   - `POST /gate/login/{start,finish}`.
4. Für alle `POST` unter `/gate/`: `Origin` gleich `TRADOOR_GATE_ORIGIN`, Body in JSON, Ratenbegrenzung 8 pro Adresse und 64 insgesamt pro 15 Minuten (Muster aus `local.rs`).
5. Tor-Seite `GET /gate/`, `/gate/gate.js`, `/gate/icon.svg`:
   - Schaltfläche „Mit Passkey anmelden“.
   - Bei `?enrol=` stattdessen „Dieses Gerät einrichten“ mit Namensfeld.
   - Darunter das Feld für den Wiederherstellungscode.
   - Die Seite verträgt sich mit der CSP aus `deploy/nginx/security-headers.conf`.

**Tests**

- Unit: Prüfung von Origin und Content-Type, Ratenbegrenzung, Code nach Ablauf und ein zweites Mal genutzt.
- Integration mit Software-Authenticator (`webauthn-authenticator-rs` mit Feature `softpasskey`, nur als dev-dependency). Der ganze Ablauf läuft gegen PostgreSQL:
  1. Pi-Code erzeugen, registrieren, Cookie prüfen, `/gate/check` antwortet 204.
  2. Neuer Cookie-Speicher, Anmeldung mit demselben Passkey: ein zweites Gerät wird angelegt.
  3. Falscher Origin wird abgelehnt.
  4. Ein Login ohne User Verification wird abgelehnt.
  5. Der Wiederherstellungscode funktioniert einmal und danach nicht mehr.
- Manuell, mit lokalem Server hinter Caddy und `localhost`-Zertifikat: Touch ID im Mac-Safari, einmal registrieren und anmelden.

**Abnahme:**
- Die Tests aus Phase 1 und 2 laufen grün, auch gegen PostgreSQL.
- Manueller Durchlauf im Mac-Safari mit Touch ID erfolgreich.
- Der Bericht nennt, was lokal und was am bereitgestellten Stand geprüft wurde.

## Phase 3: Geräteliste, Widerruf, neues Gerät

**Aufgaben**

1. Seite `GET /gate/devices` und JSON `GET /gate/api/devices`:
   - Geräte mit Name, Browser, angelegt und zuletzt genutzt, das eigene markiert.
   - Passkeys mit Name, angelegt und zuletzt genutzt.
2. `POST /gate/api/devices/{id}/revoke` und `POST /gate/api/passkeys/{id}/revoke`. Den letzten Passkey zu löschen fordert eine Bestätigung und weist darauf hin, dass dann nur noch Wiederherstellungscode oder Pi-Befehl helfen.
3. `POST /gate/api/enrol-link` liefert Link und QR-Code (SVG), 10 Minuten gültig.
4. „Neuen Wiederherstellungscode erzeugen“ ersetzt den alten.
5. In der App erscheint ein Link „Geräte für diese Seite verwalten“ in den Einstellungen. Er wird nur gezeigt, wenn `/gate/check` mit 204 antwortet, was nur hinter dem Tor der Fall ist.

**Tests**

- PG:
  - Ein Widerruf wirkt sofort auf `/gate/check`, ohne Neustart.
  - Ein gelöschter Passkey entfernt alle seine Geräte.
  - Ein Enrol-Link ohne gültiges Cookie wird abgewiesen.
  - Die Liste zeigt keine Token oder Hashes.
- Web: Ein Vitest prüft, dass der Link nur bei aktivem Tor sichtbar ist.

**Abnahme:**
- Tests grün.
- Manuell: zwei Browser anmelden, einen vom anderen aus widerrufen. Dessen nächste Anfrage landet auf der Tor-Seite.

## Phase 4: Umstellung auf dem Pi (nur mit Thorbens Ja)

**Aufgaben**

1. `deploy/pi/Caddyfile.gate.example`:
   - `handle /gate/*` geht direkt an `reverse_proxy 127.0.0.1:8080`.
   - Alles andere geht zuerst durch `forward_auth 127.0.0.1:8080 { uri /gate/check; copy_headers … }` und danach durch die bisherigen Blöcke.
   - Basic Auth bleibt in dieser Vorlage auskommentiert, für den Übergang.
2. `TRADOOR_GATE_ORIGIN=https://trading.dreier.world` in die Umgebung des Servers auf dem Pi, über den bestehenden Updater und Release-Weg, nicht von Hand.
3. Übergang:
   1. Release mit dem Tor ausrollen. Basic Auth bleibt aktiv, `/gate/*` ist von ihr ausgenommen.
   2. Per SSH mit `tradoor-server gate enrol` das iPhone einrichten: Safari und Home-Bildschirm-App, dazu den Mac.
   3. Den Wiederherstellungscode sichern.
   4. Die Basic-Auth-Zeilen aus der Caddy-Konfiguration entfernen und Caddy neu laden.
4. Prüfen, dass Updater und Healthcheck über `127.0.0.1` laufen und nicht über die öffentliche Adresse.

**Tests**

- Ein Skript `deploy/pi/gate-smoke.sh` ruft ohne Cookie `/`, `/index.html`, `/assets/<eine Datei>`, `/manifest.webmanifest`, `/api/health`, `/api/catalog`, `/data/…` und ein WebSocket-Upgrade auf. Es erwartet überall `302` oder `401` und kein `200`. `/gate/` muss `200` liefern.
- Manuell: Das iPhone öffnet die Home-Bildschirm-App nach einem Kaltstart ohne Abfrage. Nach einem Neustart des Pi gilt das weiterhin.

**Abnahme:**
- Das Smoke-Skript läuft gegen `https://trading.dreier.world` grün.
- Thorben bestätigt: keine Abfrage mehr auf seinen Geräten.
- Basic Auth ist entfernt.

## Phase 5 (zurückgestellt): Tor-Passkey öffnet auch die App-Sitzung

Der Pi läuft nicht im Local-Mode. Die App-Anmeldung läuft über Telegram, und zwar mit demselben Bot wie die Alarme (`TRADOOR_TELEGRAM_TOKEN`, `bins/server/src/main.rs:104-107`, `telegram.rs:1-3`, `account.rs:34-131`). Weil die App-Sitzung 400 Tage gleitend gilt, fragt sie nur einmal pro neuem Browser-Kontext. Diese Phase wird nur gebaut, wenn Thorben nach Phase 4 sagt, dass ihn das noch stört.

**Aufgaben (falls gebaut)**

1. Verknüpfen: Ein Browser mit gültiger App-Sitzung des Telegram-Kontos und gültigem Tor-Cookie hinterlegt die Konto-ID (`owner`) in `gate_meta`. Das geschieht einmal und ist in `/gate/devices` sichtbar und lösbar.
2. Nach einem frischen, erfolgreichen `login/finish` gibt die Tor-Seite einen einmaligen, 60 Sekunden gültigen Gutschein zurück. Ein bloßes Geräte-Cookie reicht dafür nicht.
3. Die App löst den Gutschein mit `POST /api/account/gate` ein und bekommt eine gewöhnliche Sitzung: `Sessions::open(owner, "gate", …)` mit eigenem `provider`. So beendet `close_via` sie gezielt, und „überall abmelden“ wirkt wie bisher.
4. Die Berührung von upstream-Dateien bleibt bei einer Route in `account.rs` bzw. `main.rs`. `session.rs` bleibt unverändert.

**Tests**

- PG: Der Gutschein wirkt einmal und verfällt. Ohne frische Passkey-Prüfung gibt es keinen Gutschein. Ohne Verknüpfung gibt es keine Sitzung. Nach dem Lösen der Verknüpfung gibt es ebenfalls keine Sitzung.
- Die bestehenden Tests zu Sitzungen und Konten bleiben grün.

**Abnahme:** Auf einem neuen Gerät führt eine Face-ID-Abfrage direkt in die angemeldete App, ohne Telegram. Der Schlüsselspeicher verlangt weiterhin seine Passphrase, falls eine gesetzt ist.
