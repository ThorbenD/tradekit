# Geräte-Login ohne Passwort: Pocket ID und oauth2-proxy statt Basic Auth

Umsetzung: `.claude/docs/plans/2026-12-25-device-login.md`.

Fassung vom 2026-12-26. Die erste Fassung (eigenes Passkey-Tor im tradoor-Server) steht in der Git-Historie. Sie wurde durch einen lokalen Test fertiger FOSS-Bausteine ersetzt (siehe „Lokaler Test“).

## Anlass

Thorben: „Ist passwortloses Login für ausgewählte Geräte je Account möglich? Jedes Mal einloggen nervt.“ Produktion ist der Raspberry Pi unter `https://trading.dreier.world` (Fork ThorbenD/tradoor, main auf v0.15.0.1).

## Ursache: Caddy-Basic-Auth, nicht die App-Sitzung

**Die App-Sitzung ist nicht schuld.**
- Eine angemeldete tradoor-Sitzung liegt in einem httpOnly-Cookie `tradoor_session`: `Max-Age` 400 Tage, `SameSite=Strict`, `Secure`.
- Solange das Konto genutzt wird, verlängert sie sich höchstens stündlich. Sie endet nur durch Abmelden (`bins/server/src/session.rs:42-66`, Verlängerung in `middleware`, `session.rs:286-308`).
- Beim Start lädt `Sessions::load` alle Sitzungen aus PostgreSQL (`session.rs:121-128`). Ein Neustart oder Update beendet keine Sitzung.

**Der Grund ist das Tor davor.** Ein unauthentifizierter `curl` gegen die Seite liefert überall `HTTP/2 401`, `server: Caddy`, `www-authenticate: Basic realm="restricted"`: für `/`, `/api/health`, `/health`, `/manifest.webmanifest` und `/api/account/local` (geprüft am 2026-12-25, nur lesend). Diese Basic Auth steht in der Caddy-Konfiguration auf dem Pi, nicht im Repo. Thorben hat bestätigt: Dieses Tor ist die lästige Abfrage. Es soll bleiben, nur ohne Benutzername und Passwort.

**Warum Basic Auth ständig neu fragt:** Safari und WebKit merken sich Basic-Auth-Zugangsdaten nur für die laufende Sitzung. Nach Beenden der App, nach Speicherdruck und in einer Home-Bildschirm-App kommt der Dialog wieder.

**Nebenbefund (ITP):** Safari löscht nach 7 Tagen ohne Besuch Speicher, den Skripte geschrieben haben (`localStorage`, IndexedDB), außer in Home-Bildschirm-Apps. Betroffen wären die Sitzungsmarke der App (`web/src/lib/owner.ts:19`) und der Schlüsselspeicher (`web/src/trade/keystore.ts`). Server-Cookies sind nicht betroffen. Das ist eine Notiz, nicht Teil dieser Änderung.

## Warum nicht die MAC-Adresse

1. Kein Browser gibt einer Webseite die MAC-Adresse heraus.
2. Über das Internet ist sie nicht sichtbar; beim Pi kommt nur die öffentliche IP an.
3. iOS und macOS nutzen pro WLAN eine zufällige MAC, und jede MAC lässt sich fälschen.

Die sichere Form von „dieses Gerät darf rein“ ist ein **Passkey** (im iCloud-Schlüsselbund, freigegeben mit Face ID oder Touch ID) plus ein langlebiges Cookie.

## Ziele

- Unbekannte Besucher kommen an nichts heran: weder Seite noch `/api`, `/data`, statische Dateien, Manifest oder WebSockets.
- Ein freigegebenes Gerät öffnet die Seite ohne Abfrage. Face ID kommt nur bei neuem Gerät oder Browser-Kontext, nach Abmelden aller Geräte oder nach einem Jahr ohne Nutzung.
- Ein Rückweg, wenn alle Geräte verloren sind, ohne dauerhaftes Passwort.
- Kein eigener Auth-Code im Fork. Der tradoor-Code bleibt unverändert und mit upstream mergebar.
- Nativ, FOSS, kein Docker auf dem Pi.

## Nicht-Ziele

- Die App-Anmeldung über Telegram ändert sich nicht.
- Kein Mehrbenutzer-System.
- Keine Änderung am Schlüsselspeicher.

## Anti-Ziele (wäre ein Fehlschlag, auch wenn es „funktioniert“)

- Ein Pfad auf `trading.dreier.world`, der ohne Anmeldung erreichbar ist, außer dem Login-Rückweg `/oauth2/*`.
- Gerätevertrauen, das die Handelsschlüssel leichter öffenbar macht.
- Eine Ausnahme nach IP-Adresse oder Netz („im Heim-WLAN offen“).
- Ein Rückweg, der wieder ein dauerhaftes Passwort im Netz ist.
- Ein Dienst, der nach Hause telefoniert, ohne dass Thorben es weiß.

## Ansätze

| | A: Eigenes Passkey-Tor im tradoor-Server | B: Pocket ID + oauth2-proxy (gewählt) | C: Client-Zertifikate (mTLS) | D: Basic Auth behalten |
|---|---|---|---|---|
| Ablauf am iPhone | Einmal Face ID, danach 400 Tage gleitend nichts | Einmal Face ID, danach nichts, solange das Gerät mindestens einmal im Jahr genutzt wird | Zertifikat per Profil installieren, kein Face ID | Benutzername und Passwort bei fast jedem Start |
| Geräteliste und Widerruf | Pro Gerät, sofort | Nur „alle Geräte abmelden“, wirksam nach dem Auffrischungs-Intervall | Sperrliste, mühsam | Passwort ändern |
| Rückweg | Pi-Befehl, Wiederherstellungscode | Pi-Befehl erzeugt Einmal-Link (getestet) | Neues Zertifikat | Passwort |
| Code im Fork | Neues Modul, WebAuthn-Ablauf selbst geschrieben | Keiner; nur Vorlagen unter `deploy/pi/auth/` | Keiner | Keiner |
| Betrieb auf dem Pi | Kein zusätzlicher Dienst | Zwei zusätzliche Dienste, eigene Updates | Eigene kleine CA | Wie bisher |
| Sicherheit | Krypto aus `webauthn-rs`, Ablauf selbst geschrieben und ungeprüft | Verbreitete, gepflegte Projekte | Sehr stark, Bedienung schwach | Erratbares Passwort |

**Entscheidung (Thorben, 2026-12-26): B.** Am 2026-12-25 war A gewählt. Thorben hat danach gefragt, ob es dafür fertige Open-Source-Lösungen gibt. Der lokale Test hat gezeigt, dass B die Anforderungen bis auf den Widerruf pro Gerät erfüllt, ohne eigenen Sicherheitscode.

Begründung:
- Eigener Authentifizierungscode wäre die riskanteste Stelle im Fork. B nutzt Pocket ID (Passkey-only OIDC-Anbieter) und oauth2-proxy, beide weit verbreitet und gepflegt.
- Beide gibt es als native Linux-ARM64-Programme, ohne Docker.
- A bleibt die Ausweichlösung, falls der Widerruf pro Gerät doch zwingend wird.

## Lokaler Test (2026-12-26, Mac, Wegwerf-Aufbau)

Pocket ID v3.4.0, oauth2-proxy v7.15.6 und Caddy v2.11.9 liefen nativ auf dem Mac, Prüfsummen kontrolliert. Getestet in einem automatisierten Brave mit virtuellem Authenticator (Passkeys zwischen Starts exportiert und wieder eingespielt, wie im iCloud-Schlüsselbund). Der Pi blieb unberührt.

**Bestätigt:**
- Ohne Anmeldung leiten Seiten auf Pocket ID um, `/api/*` und ein WebSocket-Upgrade antworten `401`.
- Login: „Mit Passkey anmelden“, Benutzer-Bestätigung (`userVerification: required`), Rückkehr auf die ursprünglich gewünschte Seite.
- Nach Neustart des Browsers **und** aller drei Dienste bleibt das Gerät angemeldet, ohne Abfrage.
- oauth2-proxy setzt `_oauth2_proxy` mit `Max-Age=34560000` (400 Tage), `HttpOnly`. Brave kappt das auf 6 Monate; das ist browserspezifisch.
- Die Auffrischung läuft nach `cookie_refresh` genau einmal und liefert ein neues Cookie. Gleichzeitige Anfragen (Seite und Favicon) zum Auffrisch-Zeitpunkt haben keinen Fehler erzeugt.
- Fremdes Gerät: `pocket-id one-time-access-token <benutzer>` auf dem Server erzeugt einen Link `/lc/<token>`, 1 Stunde gültig. Damit kam ein Gerät ohne Passkey herein.
- „Meine Apps“ → App-Freigabe entziehen: Nach dem Auffrischungs-Intervall muss jedes Gerät wieder Face ID machen.
- Refresh-Token-Leerlauf lässt sich höchstens auf 525600 Minuten (365 Tage) stellen; die Frist beginnt bei jeder Auffrischung neu. Voreinstellung ist 30 Tage.

**Widerlegt oder eingeschränkt:**
- **`forward_auth` funktioniert nicht zuverlässig.** Pocket ID tauscht das Refresh-Token bei jeder Auffrischung aus. Bei Caddy `forward_auth` kommt das neue Cookie aus `/oauth2/auth` nicht beim Browser an. Die nächste Auffrischung scheitert mit `invalid_grant`. Deshalb läuft oauth2-proxy als Reverse-Proxy direkt vor der Seite.
- **Kein Widerruf pro Gerät.** „Abmelden“ und „Von anderen Geräten abmelden“ in Pocket ID beenden nur die Sitzung bei Pocket ID, das Gerät kommt weiter auf die Seite. Wirksam ist nur das Entziehen der App-Freigabe, und das trifft alle Geräte.
- Neue OIDC-Clients sind in Pocket ID standardmäßig auf Gruppen beschränkt („Niemand kann sich anmelden“), bis eine Gruppe erlaubt ist.
- Pocket ID sendet ohne `ANALYTICS_DISABLED=true` Nutzungsstatistiken, fragt die neueste Version ab (`/api/version/latest`) und lädt FIDO-Metadaten.
- oauth2-proxy beendet sich beim Start, wenn Pocket ID noch nicht antwortet.
- Der Einmal-Link öffnet eine volle Pocket-ID-Sitzung des Benutzers. Ist dieser Admin, hat das fremde Gerät für einen Tag Zugriff auf die Pocket-ID-Verwaltung.
- Admin-Aktionen wie Sitzungen widerrufen verlangen in Pocket ID eine frische Passkey-Bestätigung (`sudo_required`).

**Nicht getestet:** echtes Touch ID in Safari, Home-Bildschirm-App auf dem iPhone (insbesondere der Sprung auf `auth.dreier.world` und zurück), „Use another device“ per QR, ein angemeldeter WebSocket durch oauth2-proxy, gleichzeitige Auffrischungen über lange Zeit.

## Entscheidungen

1. **Bauweise:** B, oauth2-proxy im Reverse-Proxy-Modus.
2. **Dauer:** Cookie 400 Tage. Refresh-Token-Leerlauf 365 Tage gleitend. Ein Gerät, das ein Jahr nicht genutzt wird, braucht danach wieder Face ID. Das weicht von den gewünschten 400 Tagen ab, weil Pocket ID nicht mehr erlaubt.
3. **Welche Geräte:**
   - Thorbens Apple-Geräte nutzen denselben Passkey aus dem iCloud-Schlüsselbund. Ein neues Apple-Gerät meldet sich mit Face ID oder Touch ID an, ohne Registrierung.
   - Fremde Geräte kommen per QR („Use another device“, Hybrid-Transport im Browser) oder per Einmal-Link vom Pi herein. Der Link gilt 1 Stunde statt der gewünschten 10 Minuten; Pocket ID gibt die Dauer vor.
4. **Widerruf:** nur „alle Geräte abmelden“ über die App-Freigabe in Pocket ID. Jedes Gerät braucht danach einmal Face ID. Wirksam spätestens nach `cookie_refresh` (1 Stunde). **Weicht von der ursprünglichen Anforderung (Geräteliste mit Einzel-Widerruf) ab.** Für einen einzelnen Besitzer ist das ein Face ID pro Gerät; Thorben bestätigt es vor der Umstellung (Plan, Phase 3).
5. **Rückweg:** Basic Auth wird nach der Umstellung entfernt. Sind alle Geräte weg, erzeugt per SSH `pocket-id one-time-access-token <benutzer>` einen Einmal-Link. Der frühere Wiederherstellungscode entfällt, denn Pocket ID kennt ihn nicht. Ersatz: ein zweiter Passkey außerhalb von iCloud (z. B. Passwortmanager oder Sicherheitsschlüssel), empfohlen, nicht Pflicht.
6. **Konten in Pocket ID:** ein Alltagskonto ohne Admin-Rechte, Mitglied der Gruppe `tradoor`, und ein getrenntes Admin-Konto. Der Einmal-Link wird für das Alltagskonto erzeugt.
7. **App-Anmeldung:** bleibt Telegram. Der Pi läuft nicht im Local-Mode; `TRADOOR_TELEGRAM_TOKEN` startet den Bot für Alarme und App-Anmeldung (`bins/server/src/main.rs:104-107`, `telegram.rs:1-3`, `account.rs:34-131`). Die App-Sitzung gilt 400 Tage gleitend. Eine gemeinsame Anmeldung für Tor und App ist zurückgestellt.

## Entwurf

### Aufbau

```
Browser ──HTTPS──► Caddy (trading.dreier.world) ──► oauth2-proxy 127.0.0.1:4180 ──► Caddy 127.0.0.1:8089 (heutige tradoor-Konfiguration ohne Basic Auth)
        ──HTTPS──► Caddy (auth.dreier.world)    ──► Pocket ID   127.0.0.1:1411
```

- Die öffentliche Seite `trading.dreier.world` reicht alles an oauth2-proxy weiter. oauth2-proxy beantwortet `/oauth2/*` selbst und gibt angemeldete Anfragen an eine innere Caddy-Seite weiter.
- Die innere Seite ist die heutige tradoor-Konfiguration (statische Dateien, `reverse_proxy` auf den tradoor-Server), nur ohne Basic Auth und nur auf `127.0.0.1:8089` gebunden. Sie muss als `:8089` mit `bind 127.0.0.1` stehen, nicht als `http://127.0.0.1:8089`, weil oauth2-proxy den ursprünglichen `Host` weitergibt.
- Pocket ID läuft unter eigener Adresse `auth.dreier.world` (neuer DNS-Eintrag, Zertifikat über Caddy).
- Prozesse auf dem Pi (Updater-Healthcheck) sprechen den tradoor-Server direkt über `127.0.0.1` an und sind nicht betroffen. Das prüft der Plan.
- Am tradoor-Code ändert sich nichts. Die Vorlagen liegen unter `deploy/pi/auth/`; `deploy/pi/` gehört nur dem Fork.

### Pocket ID

- Native Datei `pocket-id_linux_arm64`, eigener System-Benutzer, Daten (SQLite) unter `/var/lib/pocket-id`, systemd-Dienst.
- Umgebung: `APP_URL=https://auth.dreier.world`, `HOST=127.0.0.1`, `PORT=1411`, `TRUST_PROXY=true`, `ANALYTICS_DISABLED=true`, `ENCRYPTION_KEY` aus einer Datei mit Rechten `0600`.
- OIDC-Client `tradoor-gate`: Callback `https://trading.dreier.world/oauth2/callback`, PKCE, auf Gruppe `tradoor` beschränkt, Refresh-Token-Leerlauf 525600 Minuten.
- Kein SMTP. Die Anmeldung per E-Mail-Code bleibt deshalb aus.

### oauth2-proxy

Wichtige Einstellungen (Vorlage im Plan):

```
provider = "oidc"
oidc_issuer_url = "https://auth.dreier.world"
redirect_url = "https://trading.dreier.world/oauth2/callback"
code_challenge_method = "S256"
http_address = "127.0.0.1:4180"
reverse_proxy = true
upstreams = ["http://127.0.0.1:8089/"]
api_routes = ["^/api/", "^/data/"]
scope = "openid email profile offline_access"
email_domains = ["*"]                       # Zugang regelt die Gruppe in Pocket ID
insecure_oidc_allow_unverified_email = true # ohne SMTP sind E-Mails unbestätigt
skip_provider_button = true
cookie_secure = true
cookie_samesite = "lax"
cookie_expire = "9600h"
cookie_refresh = "1h"
```

- `api_routes` sorgt dafür, dass Skript-Anfragen `401` statt einer Umleitung bekommen.
- `cookie_secret` liegt in einer Datei mit Rechten `0600`, nicht im Repo.
- `offline_access` ist nötig, damit Pocket ID ein Refresh-Token ausgibt.
- Cookie ohne `Domain`, also nur für `trading.dreier.world`.

### iOS, Safari und Home-Bildschirm-App

- Safari und die Home-Bildschirm-App haben getrennte Cookie-Speicher. Jede braucht beim ersten Öffnen einmal Face ID.
- Offenes Risiko: Die Home-Bildschirm-App springt beim Login auf `auth.dreier.world`. iOS zeigt fremde Adressen in einer eingebetteten Browser-Ansicht. Ob das Cookie danach in der App ankommt, ist ungetestet und wird vor dem Entfernen der Basic Auth geprüft (Plan, Phase 3). Scheitert es, bleibt Safari als Weg, oder die Home-Bildschirm-App wird mit einem Einmal-Link eingerichtet.
- Manifest und Icons liegen hinter dem Tor. Die Home-Bildschirm-App wird nach der Anmeldung in Safari angelegt.

### Handelsschlüssel

Das Tor gibt nichts heraus, was den Schlüsselspeicher öffnet. Kontoschlüssel und Passphrase bleiben an die App-Anmeldung gebunden (`web/src/trade/keystore.ts`). Das Tor ist eine zusätzliche äußere Schicht.

### Sicherheit

| Bedrohung | Antwort |
|---|---|
| Tor-Cookie gestohlen | httpOnly, Secure, verschlüsselt mit `cookie_secret`. Öffnet nur das Tor, App-Aktionen brauchen weiter die App-Sitzung. Widerruf über die App-Freigabe, wirksam nach höchstens 1 Stunde. |
| Gerät verloren | App-Freigabe entziehen (alle Geräte), danach die eigenen Geräte neu mit Face ID anmelden. Ist der Passkey selbst kompromittiert: Passkey in Pocket ID löschen und neu anlegen. |
| Phishing | WebAuthn ist an den Origin `auth.dreier.world` gebunden. |
| Einmal-Link abgefangen | Gilt 1 Stunde und einmal, nur per SSH erzeugt, für das Alltagskonto ohne Admin-Rechte. |
| Tor umgangen | Caddy reicht alles an oauth2-proxy. Innere Seite, oauth2-proxy, Pocket ID und tradoor-Server lauschen nur auf `127.0.0.1`. Ein Smoke-Skript ruft jeden bekannten Pfad ohne Cookie auf und erwartet `302` oder `401`. |
| Open Redirect | oauth2-proxy akzeptiert nur Ziele auf eigenen bzw. freigegebenen Domains. |
| Pocket ID nicht erreichbar | Angemeldete Geräte kommen bis zur nächsten Auffrischung weiter herein; danach Umleitung auf eine nicht erreichbare Login-Seite. Kein offener Zugang. |
| Veraltete Programme | Der tradoor-Updater kennt die beiden Dienste nicht. Updates per kleinem Skript mit Prüfsummen (Plan, Phase 4). |

## Was der Umsetzer selbst entscheidet

Namen der System-Benutzer und Pfade, Wortlaut der Anleitung, Aufbau des Smoke-Skripts.
