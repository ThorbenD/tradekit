# Geräte-Login ohne Passwort: Passkey-Tor statt Basic Auth

Umsetzung: `.claude/docs/plans/2026-12-25-device-login.md`.

## Anlass

Thorben: „Ist passwortloses Login für ausgewählte Geräte je Account möglich? Jedes Mal einloggen nervt.“ Produktion ist der Raspberry Pi unter `https://trading.dreier.world` (Fork ThorbenD/tradoor, main auf v0.15.0.1).

## Ursache: Caddy-Basic-Auth, nicht die App-Sitzung

**Die App-Sitzung ist nicht schuld.**
- Eine angemeldete tradoor-Sitzung liegt in einem httpOnly-Cookie `tradoor_session`: `Max-Age` 400 Tage, `SameSite=Strict`, `Secure`.
- Solange das Konto genutzt wird, verlängert sie sich höchstens stündlich. Sie endet nur durch Abmelden (`bins/server/src/session.rs:42-66`, Verlängerung in `middleware`, `session.rs:286-308`).
- Gespeichert wird nur der SHA-256 des Tokens, in `account_session` (`migrations/V33__account_session.sql`).
- Beim Start lädt `Sessions::load` alle Sitzungen aus PostgreSQL (`session.rs:121-128`). Ein Neustart des Pi oder ein Update beendet also keine Sitzung.

**Der Grund ist das Tor davor.** Ein unauthentifizierter `curl` gegen die Seite liefert überall `HTTP/2 401`, `server: Caddy`, `www-authenticate: Basic realm="restricted"`. Das gilt für `/`, `/api/health`, `/health`, `/manifest.webmanifest` und `/api/account/local`; geprüft am 2026-12-25 nur lesend. Diese Basic Auth steht in der Caddy-Konfiguration auf dem Pi, nicht im Repo. Thorben hat bestätigt: Dieses Tor ist die lästige Abfrage. Es soll bleiben, nur ohne Benutzername und Passwort.

**Warum Basic Auth ständig neu fragt:**
- Safari und WebKit merken sich Basic-Auth-Zugangsdaten nur für die laufende Sitzung. Nach Beenden der App, nach Speicherdruck und in einer Home-Bildschirm-App (eigener Prozess, eigener Speicher) kommt der Dialog wieder.
- Auch das Manifest und die Icons liegen hinter dem Tor. Die Home-Bildschirm-Installation lädt sie deshalb nicht sauber.

**Es ist kein trivialer Konfigurationsfehler.** Ein Fix im Repo gibt es nicht. Basic Auth einfach zu entfernen würde das gewollte Tor aufgeben.

**Nebenbefund (ITP):** Safari löscht nach 7 Tagen ohne Besuch Speicher, den Skripte geschrieben haben, also `localStorage` und IndexedDB. Ausgenommen sind Home-Bildschirm-Apps. Betroffen wären die Sitzungsmarke der App (`web/src/lib/owner.ts:19`) und der Schlüsselspeicher (`web/src/trade/keystore.ts`, IndexedDB `tradoor-trade`). Das httpOnly-Cookie vom Server ist davon nicht betroffen. Für Geräte, auf denen gehandelt wird, empfiehlt sich deshalb die Home-Bildschirm-App. Das ist eine Notiz, nicht Teil dieser Änderung.

## Warum nicht die MAC-Adresse

Thorbens Frage war, ob man Geräte über die MAC-Adresse erkennen kann. Das geht aus drei Gründen nicht:

1. Kein Browser gibt einer Webseite die MAC-Adresse heraus, auch nicht per JavaScript.
2. Über das Internet ist sie nicht sichtbar. Sie gilt nur im lokalen Netzsegment. Beim Pi kommt nur die öffentliche IP des Routers oder Mobilfunkanbieters an, und Caddy sieht keine MAC.
3. iOS und macOS nutzen pro WLAN eine zufällige, private MAC, und jede MAC lässt sich mit einem Befehl fälschen.

Die sichere Form von „dieses Gerät darf rein“ ist ein **Passkey**. Das ist ein Schlüsselpaar, das im Gerät bzw. im iCloud-Schlüsselbund liegt und mit Face ID oder Touch ID freigegeben wird. Dazu kommt ein langlebiges, widerrufbares Geräte-Cookie.

## Ziele

- Unbekannte Besucher kommen weiterhin an nichts heran: weder an die Seite noch an `/api`, `/data`, statische Dateien, Manifest oder WebSockets.
- Ein freigegebenes Gerät öffnet die Seite ohne Abfrage. Face ID oder Touch ID kommt nur, wenn das Geräte-Cookie fehlt: bei der ersten Anmeldung, nach Widerruf, auf neuem Gerät oder in einem neuen Browser-Kontext.
- Eine Geräteliste mit Name, angelegt, zuletzt genutzt und Browser. Jeder Eintrag lässt sich einzeln widerrufen, und die Wirkung ist sofort da.
- Ein Rückweg, wenn alle Geräte verloren sind.
- Der Fork bleibt gut mit upstream mergebar.

## Nicht-Ziele

- Die App-Anmeldung über Telegram ändert sich nicht (siehe Phase 5, optional und zurückgestellt).
- Kein Mehrbenutzer-System. Das Tor kennt einen Besitzer, nämlich Thorben.
- Keine Änderung am Schlüsselspeicher.

## Anti-Ziele (wäre ein Fehlschlag, auch wenn es „funktioniert“)

- Ein Pfad, der ohne Tor erreichbar ist, außer der Tor-Seite selbst.
- Gerätevertrauen, das die Handelsschlüssel leichter öffenbar macht.
- Eine Ausnahme nach IP-Adresse oder Netz („im Heim-WLAN offen“).
- Ein Rückweg, der wieder ein dauerhaftes Passwort im Netz ist.
- Ein Upstream-Merge, der an Migrationen oder Kerndateien Konflikte erzeugt.

## Ansätze

| | A: Eigenes Passkey-Tor im tradoor-Server, Caddy `forward_auth` | B: Fertiger FOSS-Proxy (z. B. Authelia mit Passkey-Login), Caddy `forward_auth` | C: Client-Zertifikate (mTLS) in Caddy | D: Basic Auth behalten |
|---|---|---|---|---|
| Ablauf am iPhone | Einmal Face ID, danach 400 Tage gleitend nichts | Einmal Face ID im Authelia-Portal, danach Sitzungsdauer laut Authelia-Konfiguration | Zertifikat per Profil installieren, danach nichts; kein Face ID | Benutzername und Passwort bei fast jedem Start |
| Geräteliste und Widerruf | Ja, mit Name und zuletzt genutzt, sofort wirksam | Passkeys verwaltbar, Sitzungen pro Gerät kaum sichtbar | Nur über eine Sperrliste (CRL), mühsam | Nein, nur Passwort ändern |
| Rückweg | Befehl auf dem Pi und Wiederherstellungscode | Passwort plus Benachrichtigung (SMTP oder Datei) | Neues Zertifikat ausstellen | Passwort |
| Code im Fork | Neues, abgekapseltes Modul plus eine kleine Seite; per Umgebungsvariable aus | Keiner | Keiner | Keiner |
| Betrieb auf dem Pi | Kein zusätzlicher Dienst | Zweiter Dienst mit eigener Konfiguration, eigenen Updates und eigener Datenbank | Eigene kleine CA | Wie bisher |
| Sicherheit | WebAuthn (phishingfest, Gerät und Biometrie); Krypto aus `webauthn-rs`; die Ablauflogik schreiben wir selbst | Weit genutzt und geprüft | Sehr stark, aber Bedienung schwach | Passwort ist erratbar und wird bei jedem Start eingegeben |
| Single Sign-on mit der App | Möglich (Phase 5, zurückgestellt) | Nein | Nein | Nein |

**Entscheidung (Thorben, 2026-12-25): A.**

Gründe für A:
- Es ist der einzige Ansatz mit echter Geräteliste und sofortigem Widerruf.
- Es läuft ohne zweiten Dienst auf dem Pi. Das passt zu „nativ, FOSS, kein Docker“.
- Später ist eine einzige Abfrage für Tor und App möglich.

B ist die solide Ausweichlösung, falls kein eigener Auth-Code in den Fork soll. C scheitert an der Bedienung auf iOS, D ist das Problem selbst.

## Entscheidungen

Punkte 1 bis 4 hat Thorben am 2026-12-25 bestätigt (über den Orchestrator). Punkt 5 ist aus der Umgebung des Pi und dem Code abgeleitet.

1. **Bauweise:** A (siehe oben).
2. **Wie lange ein Gerät freigegeben bleibt:** 400 Tage gleitend, wie die App-Sitzung. Bei Nutzung wird höchstens stündlich verlängert. Nach 400 Tagen ohne Nutzung läuft die Freigabe auch serverseitig ab. Face ID kommt nur, wenn kein gültiges Geräte-Cookie da ist.
3. **Welche Geräte:**
   - Thorbens Apple-Geräte nutzen denselben Passkey aus dem iCloud-Schlüsselbund. Ein neues Apple-Gerät meldet sich also einfach mit Face ID oder Touch ID an.
   - Fremde Geräte (Windows, Android ohne geteilten Passkey) kommen nur per Einmal-Link oder QR-Code dazu. Den erzeugt ein schon freigegebenes Gerät oder der Pi. Er gilt 10 Minuten und nur einmal.
   - Geräteübergreifende Anmeldung per QR (Hybrid-Transport) erlaubt der Browser ohnehin. Sie gilt als normale Passkey-Anmeldung.
4. **Rückweg:**
   - Basic Auth wird nach der Umstellung entfernt. Es gibt kein dauerhaftes Passwort mehr.
   - Wenn alle Geräte weg sind, erzeugt ein Befehl auf dem Pi per SSH einen Einrichtungslink: `tradoor-server gate enrol --name <Gerät>`.
   - Zusätzlich gibt es beim ersten Einrichten einen einmaligen Wiederherstellungscode zum Ausdrucken oder für den Passwortmanager. Er ist 128 Bit lang und wird nur als Hash gespeichert. Er erlaubt genau eine neue Passkey-Registrierung und wird dabei ersetzt.
5. **App-Anmeldung auf dem Pi:** kein Local-Mode. Die Umgebungsdatei des Pi enthält kein `TRADOOR_LOCAL_PASSWORD`, nur `TRADOOR_TELEGRAM_TOKEN`; der Orchestrator hat das nur lesend und nur anhand der Variablennamen geprüft. Laut Code startet dieser eine Token den Bot für **beides**: Alarme **und** die Anmeldung in der App mit Telegram (`bins/server/src/main.rs:104-107`, Start in `main.rs:283-301`, Modulkommentar `telegram.rs:1-3`, Bestätigung im Chat `telegram.rs:482` mit `account.rs:34-131`). Die App-Anmeldung läuft also über Telegram.
   - Sie ist selten: Die App-Sitzung gilt 400 Tage gleitend, eine Anmeldung kommt nur einmal pro neuem Browser-Kontext.
   - Folge: Phase 5 wird **zurückgestellt**. Statt der Local-Mode-Variante ist sie als „Tor-Passkey öffnet auch eine App-Sitzung des verknüpften Telegram-Kontos“ beschrieben. Sie wird erst gebaut, wenn Thorben nach Phase 4 sagt, dass ihn die Telegram-Anmeldung noch stört.

## Entwurf

### Aufbau

```
Browser ──HTTPS──► Caddy ──forward_auth GET /gate/check──► tradoor-server (gate)
                     │        2xx: weiter    302/401: Antwort an den Browser
                     └──► statische Dateien / reverse_proxy wie bisher
```

- Caddy fragt vor jeder Anfrage `GET /gate/check` am tradoor-Server auf `127.0.0.1`. Das gilt für Seite, Assets, `/api`, `/data` und das WebSocket-Upgrade. Ausgenommen ist nur `/gate/*`, also Tor-Seite, Skript, Icon und WebAuthn-Endpunkte.
- `/gate/check` liest das Cookie `tradoor_gate`. Ist es gültig, antwortet es mit `204`. Sonst antwortet es mit `302` auf `/gate/?next=<Pfad>`, wenn `Accept` HTML verlangt (Seitenaufruf), und mit `401` für alles andere.
- Die Caddy-Vorlage kommt als `deploy/pi/Caddyfile.gate.example` ins Repo. `deploy/pi/` gehört nur dem Fork. Die echte Caddy-Konfiguration bleibt auf dem Pi.
- Prozesse auf dem Pi selbst (Updater-Healthcheck, lokale Dienste) sprechen den Server direkt über `127.0.0.1:8080` an und gehen nicht durch Caddy. Das Tor betrifft sie nicht. In Phase 4 wird geprüft, dass der Updater nicht über die öffentliche Adresse prüft.

### Server-Modul `gate`

- Es liegt in `bins/server/src/gate/` (`mod.rs`, `store.rs`, `webauthn.rs`, `page.rs`). Eingeschaltet wird es nur mit `TRADOOR_GATE_ORIGIN=https://trading.dreier.world`. Ohne diese Variable gibt es keine Routen und keine Tabellen; für upstream ändert sich dann nichts.
- In `main.rs` hängt es mit einer Zeile Router-Merge und einer Zeile Start dran. Das sind die einzigen Berührungen mit upstream-Dateien. Dazu kommt die Crate `webauthn-rs` in `bins/server/Cargo.toml`.
- Die Tabellen kommen **nicht als refinery-Migration** (`V72…`), damit es keine Nummernkollision mit upstream gibt. Das Modul legt sie beim Start selbst an, mit `CREATE TABLE IF NOT EXISTS`, alle mit Präfix `gate_`:
  - `gate_credential`: `id` (Credential-ID, base64url, PK), `passkey` (JSONB, serialisiertes `webauthn_rs::Passkey`), `name`, `created_at`, `last_used_at`.
  - `gate_device`: `token_hash` (SHA-256, PK), `credential_id` (FK → `gate_credential`, `ON DELETE CASCADE`), `name`, `agent` (User-Agent, auf 200 Zeichen gekürzt), `created_at`, `last_seen_at`.
  - `gate_enrol`: `code_hash` (PK), `kind` (`link` | `recovery`), `name`, `expires_at` (NULL beim Wiederherstellungscode), `used_at`.
  - `gate_meta`: eine Zeile mit der WebAuthn-Benutzer-ID.
- Wie in `session.rs` hält das Modul die lebenden Geräte-Token-Hashes im Speicher (`RwLock<HashMap>`). So kostet `/gate/check` keinen Datenbankzugriff. `last_seen_at` wird höchstens stündlich geschrieben. Ein Widerruf entfernt den Eintrag sofort aus Speicher und Tabelle.

### Cookie

```
tradoor_gate=<64 hex>; Path=/; Max-Age=34560000; HttpOnly; Secure; SameSite=Lax
```

- Es ist an den Host gebunden, ohne `Domain`. `Path=/` ist nötig, weil das Tor auch Seite und Assets schützt.
- `Lax` statt `Strict`: Ein Link aus Telegram oder Mail auf die Seite soll ohne Abfrage öffnen. Das Cookie gewährt nur Lesezugang zum Tor und keine Aktionen in der App, denn App-Aktionen brauchen weiterhin `tradoor_session` (Strict) plus Header. Das Risiko durch Cross-Site-Anfragen ist deshalb gering.
- Das Cookie ist unabhängig von `tradoor_session`. Abmelden in der App schließt das Tor nicht, und ein Widerruf am Tor meldet in der App nicht ab. Nach einem Widerruf kommt allerdings keine Anfrage mehr durch.

### WebAuthn

- Die Kryptografie macht `webauthn-rs`, die Passkey-API.
- RP-ID ist `trading.dreier.world`, Origin ist `TRADOOR_GATE_ORIGIN`.
- `userVerification: required`, also Face ID oder Touch ID bzw. Geräte-PIN.
- Die Credentials sind auffindbar (Discoverable/Resident). Bei der Anmeldung gibt es deshalb kein Benutzername-Feld, nur „Mit Passkey anmelden“.
- Es gibt einen Besitzer. Die Benutzer-ID ist fest und zufällig, beim ersten Start erzeugt und in einer Tabelle `gate_meta` (eine Zeile) gespeichert. Der Name ist „tradoor (trading.dreier.world)“.
- Der Challenge-Zustand bleibt im Speicher, ist 5 Minuten gültig und an ein kurzes `gate_ceremony`-Cookie gebunden.
- Endpunkte:
  - `POST /gate/register/start` und `/gate/register/finish`: nur mit gültigem Einrichtungscode (Link, Pi-Befehl oder Wiederherstellungscode) oder von einem schon freigegebenen Gerät.
  - `POST /gate/login/start` und `/gate/login/finish`: Bei Erfolg wird eine neue `gate_device`-Zeile angelegt und das Cookie gesetzt. Danach geht es mit `302` auf `next`, aber nur auf einen relativen Pfad, der mit `/` beginnt und nicht mit `//`.
  - `GET /gate/devices` (Seite) und `GET /gate/api/devices`: die Geräteliste, nur mit gültigem Cookie.
  - `POST /gate/api/devices/{id}/revoke`, `POST /gate/api/passkeys/{id}/revoke`, `POST /gate/api/enrol-link`: ebenfalls nur mit gültigem Cookie.
- CSRF-Schutz für alle `POST` unter `/gate/`:
  - `Origin` muss gleich `TRADOOR_GATE_ORIGIN` sein.
  - Der Body ist JSON mit `Content-Type: application/json`.
  - Dazu kommt `SameSite`.
- Ratenbegrenzung wie in `local.rs:41-47`: Fehlversuche bei Einrichtungscode und Anmeldung höchstens 8 pro Adresse und 64 insgesamt pro 15 Minuten. Die Adresse kommt aus `X-Forwarded-For` der eigenen Caddy-Verbindung.

### Tor-Seite

- Unter `/gate/` liegt eine eigene, kleine HTML-Seite mit `gate.js`. Sie ist vom App-Bundle unabhängig, denn das App-Bundle liegt hinter dem Tor.
- Sie hält sich an die bestehende CSP (`script-src 'self'`) und ist ruhig und schlicht gestaltet. Zu sehen sind ein Titel, eine Schaltfläche „Mit Passkey anmelden“, darunter klein „Wiederherstellungscode eingeben“ und Fehlertext.
- `/gate/devices` zeigt eine Liste: Gerätename, Browser, zuletzt genutzt, die Schaltfläche „Widerrufen“, außerdem „Neues Gerät hinzufügen“ (Link und QR, 10 Minuten gültig) und die Passkeys mit „Löschen“. Das eigene Gerät ist markiert.
- Die App bekommt nur einen Link „Geräte für diese Seite verwalten“, und zwar nur, wenn der Server meldet, dass das Tor aktiv ist. Mehr ändert sich am App-Code nicht.

### iOS, Safari und Home-Bildschirm-App

- Safari und die Home-Bildschirm-App haben getrennte Cookie-Speicher. Jede bekommt beim ersten Öffnen einmal Face ID und erscheint als eigenes Gerät in der Liste. Der Passkey ist derselbe.
- Passkeys funktionieren in Home-Bildschirm-Apps ab iOS 16.
- ITP kappt nur Cookies, die Skripte schreiben, und Cookies, die ein Drittanbieter unter fremder IP setzt. Ein vom selben Host gesetztes httpOnly-Cookie hält die vollen 400 Tage.
- Weil auch das Manifest hinter dem Tor liegt, legt man die Home-Bildschirm-App nach der Anmeldung in Safari an. Die Seite selbst lädt danach normal.

### Handelsschlüssel

- Das Tor gibt nichts heraus, was den Schlüsselspeicher öffnet. Der Kontoschlüssel (Schicht 3 in `web/src/trade/keystore.ts`) kommt weiterhin nur an einen Browser, der in der App angemeldet ist. Die Passphrase (Schicht 4) und ihre Sperre nach Zeit bleiben unverändert.
- Das Tor ist eine zusätzliche äußere Schicht.
- Die zurückgestellte Phase 5 (App-Sitzung per Tor-Passkey) setzt eine App-Sitzung nur nach einer frischen Passkey-Prüfung mit `userVerification`. Ein bloßes Geräte-Cookie reicht dafür nicht. So wird aus einem gestohlenen Geräte-Cookie keine App-Sitzung.

### Sicherheit

| Bedrohung | Antwort |
|---|---|
| Geräte-Cookie gestohlen | Es ist httpOnly und Secure und für Skripte unerreichbar. Im Speicher liegt nur sein Hash. Es öffnet nur das Tor, App-Aktionen brauchen weiter die App-Sitzung. In der Liste ist „zuletzt genutzt“ mit Browser zu sehen, der Widerruf wirkt sofort. |
| Gerät verloren | Widerruf des Geräts von einem anderen Gerät aus oder per Pi-Befehl. Wird der Passkey (iCloud) selbst als verloren betrachtet: Passkey löschen, das entfernt alle Geräte dieses Passkeys mit. |
| Phishing | WebAuthn ist an den Origin gebunden. Eine fremde Seite bekommt keine gültige Signatur. |
| Einrichtungslink abgefangen | Er gilt 10 Minuten und einmal. Der Code wird als Hash gespeichert, Fehlversuche sind begrenzt. |
| Wiederherstellungscode | 128 Bit, nur als Hash gespeichert, nur einmal nutzbar und danach ersetzt, Fehlversuche begrenzt. |
| Open Redirect über `next` | Nur relative Pfade, die mit `/` beginnen und nicht mit `//` oder `/\`. |
| Tor umgangen | Caddy schützt alles außer `/gate/*`. Der tradoor-Server lauscht nur auf `127.0.0.1`. Ein Test in Phase 4 ruft jeden bekannten Pfad ohne Cookie auf und erwartet überall `302` oder `401`. |
| Rotation | Kein Rotieren bei jeder Anfrage, weil es mit mehreren Tabs fehleranfällig ist. Stattdessen gibt es einen serverseitigen Leerlauf-Ablauf (400 Tage), Widerruf, und eine neue Anmeldung erzeugt ein neues Token. |

## Was der Umsetzer selbst entscheidet

Die genaue Fehlertext-Formulierung (Deutsch und Englisch über `tl`), die Form des QR-Codes (eine kleine, abhängigkeitsfreie Bibliothek oder serverseitig als SVG) und die Aufteilung innerhalb von `bins/server/src/gate/`.
