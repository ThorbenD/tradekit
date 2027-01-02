# Tor vor der Seite: Pocket ID und oauth2-proxy

Ersetzt die Basic Auth vor `trading.dreier.world`. Ein Gerät meldet sich einmal mit Face ID oder Touch ID an (Passkey im iCloud-Schlüsselbund) und kommt danach ohne Abfrage herein. Hintergrund und Entscheidungen: `.claude/docs/specs/2026-12-25-device-login-design.md`.

```
Browser ─► Caddy trading.dreier.world ─► oauth2-proxy 127.0.0.1:4180 ─► Caddy 127.0.0.1:8089 ─► tradoor-server 127.0.0.1:8080
Browser ─► Caddy auth.dreier.world    ─► Pocket ID    127.0.0.1:1411
```

Das Tor kann Tradoor zusätzlich eine Account-Anmeldung anbieten. Updater und Healthcheck sprechen den Server weiterhin direkt über `127.0.0.1:8080` an (`/etc/tradoor-update.conf`).

## Tradoor-Konto mit Pocket ID aktivieren

1. Tradoor mit Pocket-ID-Unterstützung bereitstellen. Einen neuen Schlüssel mit `openssl rand -hex 32` erzeugen und als `TRADOOR_POCKET_ID_PROXY_KEY` in einer root-only `EnvironmentFile` der beiden systemd-Dienste `caddy.service` und `tradoor-server.service` hinterlegen. Beide brauchen denselben Wert. In `/var/www/tradoor/.env` zusätzlich `TRADOOR_POCKET_ID_ISSUER=https://auth.dreier.world` setzen. Den bestehenden OIDC-Client und seine Secrets weiterverwenden.
2. Die äußere und innere `trading.dreier.world`-Konfiguration gemäß `Caddyfile.example` ergänzen. Den `admin`-Eintrag in Caddys globalen Block übernehmen. Der äußere Caddy entfernt vom Browser gesendete Identitätsheader und setzt den Proxy-Schlüssel nur für `/api/account` und `/api/account/pocket-id`. `{env.TRADOOR_POCKET_ID_PROXY_KEY}` löst ihn erst bei der Anfrage auf und hält ihn aus dem adaptierten und gespeicherten Caddy-JSON heraus. Die internen Listener bleiben auf Loopback. Die beiden Account-Pfade bleiben bei oauth2-proxy authentifizierungspflichtig. Schlüssel und Identitätsheader aus zusätzlichen Request-Logs heraushalten.

   Über `sudo systemctl edit caddy` das private Verzeichnis für den Admin-Socket einrichten und Caddys `--environ` entfernen, damit der Start die Schlüsselvariable nicht ins Journal schreibt. Den Pfad zur root-only `EnvironmentFile` bei Bedarf anpassen.

   ```ini
   [Service]
   RuntimeDirectory=tradoor-caddy
   RuntimeDirectoryMode=0700
   EnvironmentFile=/etc/tradoor-pocket-id.env
   ExecStart=
   ExecStart=/usr/bin/caddy run --config /etc/caddy/Caddyfile
   ```

   Der vorhandene `ExecReload` übernimmt den Unix-Socket aus dem Caddyfile. Das Verzeichnis und der Socket bleiben dem Caddy-Dienst und root vorbehalten. [Caddy-Admin-Schnittstelle](https://caddyserver.com/docs/caddyfile/options#admin)

3. In `oauth2-proxy.cfg` `pass_user_headers = true`, `prefer_email_to_user = false` und `skip_auth_strip_headers = true` setzen. Die Konfigurationsdateien mit `caddy validate` und `oauth2-proxy --config-test` (mit den systemd-Credentials) prüfen. Nach `sudo systemctl daemon-reload` die betroffenen Dienste neu starten. Lokal prüfen, dass Caddy nicht mehr auf TCP 2019 lauscht und `sudo systemctl reload caddy` über den Unix-Socket funktioniert. Das bestehende Cookie des Tors kann weiter verwendet werden.
4. Vor der ersten Kontoverknüpfung am installierten oauth2-proxy prüfen, dass `X-Forwarded-User` für ein autorisiertes Testkonto dessen exaktes OIDC-`sub` enthält. Dazu den Header am internen Upstream mit dem `sub` desselben Pocket-ID-Logins vergleichen. Keine vollständigen Tokens oder den Proxy-Schlüssel aufzeichnen. [OIDC-Subject in oauth2-proxy 7.15.6](https://github.com/oauth2-proxy/oauth2-proxy/blob/v7.15.6/providers/provider_data.go)
5. In Tradoor aus der bestehenden Sitzung **Settings → Account → Pocket ID → Link** wählen. In einem zweiten Browser zunächst das Tor per Passkey öffnen und unter **Account** mit Pocket ID anmelden. Das vorhandene Konto erscheint auf beiden Geräten. Wer noch kein Tradoor-Konto hat, kann unter **Account** eines anlegen. Gastdaten bleiben unter der bisherigen Browser-ID gespeichert. Zum Wiederfinden lässt sich die ID vorher unter **Settings → Advanced** kopieren.
6. Nach der Verknüpfungsphase `TRADOOR_TELEGRAM_LOGIN=false` setzen und Tradoor neu starten. `TRADOOR_TELEGRAM_TOKEN` bleibt für Benachrichtigungen gesetzt. Prüfen, dass ein zugesandter älterer Login-Link keine neue Anmeldung mehr öffnet und eine Telegram-Testbenachrichtigung ankommt. Bestehende Tradoor-Sitzungen behalten ihre Gültigkeit. Ohne `TRADOOR_ADMIN_OIDC_SUBJECTS` erhält ein reiner Pocket-ID-Login reguläre Konto-Rechte, und die bisherige Einschränkung der Entwicklerfunktionen auf ihren Telegram-Login und den lokalen Modus gilt weiter. Die Ausnahme für die Admin-Seiten beschreibt Schritt 7.
7. Admin über Pocket ID: Die User-ID aus der Datenbank read-only mit Issuer und Kontozuordnung auslesen:

   ```sql
   SELECT split_part(a.subject, E'\n', 1) AS issuer, split_part(a.subject, E'\n', 2) AS sub, a.owner, u.name AS username
   FROM account a LEFT JOIN account_username u ON u.owner = a.owner
   WHERE a.provider = 'pocket-id';
   ```

   Die Zeile wählen, deren `issuer` gleich `TRADOOR_POCKET_ID_ISSUER` ist und deren `sub` in Pocket ID (Administration → Users) die User-ID des gewünschten Benutzers ist. Gemeint ist das OIDC-`sub`, nie Name oder E-Mail. In `/var/www/tradoor/.env` `TRADOOR_ADMIN_OIDC_SUBJECTS=<sub>` setzen (mehrere durch Komma getrennt) und tradoor-server neu starten. Der Server legt dabei einmalig die Fork-Tabelle `pocket_id_session` an (vermerkt in `fork_schema`, keine nummerierte Migration).

   Bei der ersten Aktivierung einmal in Tradoor abmelden und mit „Sign in with Pocket ID“ neu anmelden. Der Server bindet neue Pocket-ID-Sitzungen an ihr Subject, solange die Liste mindestens einen Eintrag enthält. Bei jeder Admin-Anfrage muss das gebundene Subject in der aktuellen Liste stehen und weiterhin als Schlüssel zum Konto gehören. Telegram-Sitzungen und beim Zusammenführen zweier Konten neu ausgestellte Sitzungen erhalten keine Pocket-ID-Bindung.

   Nach einer Listenänderung und einem Neustart verlieren entfernte Subjects sofort den Adminzugriff. Bestehende Bindungen bleiben bis zum Sitzungsende erhalten. Ein neu oder erneut gelistetes Subject kann daher bereits mit einer gebundenen Sitzung Adminzugriff erhalten. Um diese Sitzungen zu widerrufen oder eine Neuanmeldung zu erzwingen, in Tradoor abmelden oder die betreffenden App-Sitzungen invalidieren.

   Die Admin-Seiten (`/online.html`, `/api/admin/*`) verlangen weiterhin zusätzlich `TRADOOR_ADMIN_KEY`. Nur `GET /api/admin/gate` meldet vorab ohne Schlüssel, ob die Sitzung als Admin zählt. Die Admin-Börsen des Order-Systems öffnet der Pocket-ID-Admin nicht, er handelt wie jedes angemeldete Konto. Andere Sitzungen erhalten 403. Ohne die Variable hat niemand über Pocket ID Admin-Rechte. Der bisherige Telegram-Admin-Weg bleibt, wo er eingerichtet ist. Den Namen `rsalianto` kann kein anderes Konto mehr als Erstes wählen.

**Die beiden Sitzungen abmelden.** In den Tradoor-Einstellungen endet die App-Sitzung. Auf einem fremden Gerät danach zusätzlich `/oauth2/sign_out` öffnen, um auch das Tor abzumelden. Bei Geräteverlust zusätzlich wie unten beschrieben die Freigabe für `tradoor-gate` in Pocket ID entziehen.

**Rückweg.** `TRADOOR_TELEGRAM_LOGIN=true` wieder setzen. Bei Bedarf beide `TRADOOR_POCKET_ID_*`-Variablen und `TRADOOR_ADMIN_OIDC_SUBJECTS` aus der Server-Umgebung entfernen (eine Subject-Liste ohne Pocket-ID-Variablen verhindert den Start), die vorherige Caddy- und Proxy-Konfiguration einspielen und die Dienste neu starten. Account-Zuordnungen und Sitzungen bleiben in PostgreSQL erhalten.

| Datei | Ziel auf dem Pi |
|---|---|
| `pocket-id.env.example` | `/etc/pocket-id/pocket-id.env` (root, 0600) |
| `pocket-id.service` | `/etc/systemd/system/` |
| `oauth2-proxy.cfg.example` | `/etc/oauth2-proxy/oauth2-proxy.cfg` (root, 0644) |
| `oauth2-proxy.service` | `/etc/systemd/system/` |
| `Caddyfile.example` | Vorlage für die Blöcke in `/etc/caddy/Caddyfile` |
| `smoke.sh` | läuft von jedem Rechner aus; `install.sh` legt eine Kopie nach `/usr/local/lib/tradoor-auth/` |
| `install.sh` | installiert die Sicherung, das Update-Skript und die beiden Timer |
| `tradoor-auth-backup` | `/usr/local/sbin/`: Sicherung und Wiederherstellung |
| `tradoor-auth-update` | `/usr/local/sbin/`: Versionen prüfen, Updates einspielen, Rückweg |
| `tradoor-auth-backup.service`, `.timer` | täglich gegen 03:30 eine Sicherung |
| `tradoor-auth-watch.service`, `.timer` | montags: neue Versionen ins Journal melden, installiert nichts |
| `tradoor-auth.conf.example` | optional `/etc/tradoor-auth.conf` (Sicherungsort, Anzahl, Adresse der Seite) |

## Einrichten

Basic Auth bleibt dabei aktiv, bis die Umstellung geprüft ist.

1. DNS: `auth.dreier.world` auf den Pi.
2. Programme von den GitHub-Releases holen und die Prüfsumme gegen die Datei des Releases prüfen:
   - `pocket-id_linux_arm64` von `pocket-id/pocket-id`
   - `oauth2-proxy-v<version>.linux-arm64.tar.gz` von `oauth2-proxy/oauth2-proxy`

   Beide nach `/usr/local/bin/` (root, 0755).
3. Benutzer und Verzeichnisse:
   ```sh
   sudo useradd --system --user-group --home-dir /var/lib/pocket-id --shell /usr/sbin/nologin pocket-id
   sudo useradd --system --user-group --no-create-home --shell /usr/sbin/nologin oauth2-proxy
   sudo install -d -o pocket-id -g pocket-id -m 0750 /var/lib/pocket-id
   sudo install -d -m 0755 /etc/pocket-id /etc/oauth2-proxy
   ```
4. Pocket ID: `pocket-id.env.example` nach `/etc/pocket-id/pocket-id.env` (0600), `APP_URL=https://auth.dreier.world` und `ENCRYPTION_KEY` (`openssl rand -base64 32`) eintragen. Unit installieren, `sudo systemctl enable --now pocket-id`.
5. Caddy: den Block `auth.example.com` als `auth.dreier.world` ergänzen, `sudo systemctl reload caddy`.
6. In Pocket ID unter `https://auth.dreier.world/signup/setup`:
   1. Admin-Konto mit Passkey anlegen.
   2. Gruppe `tradoor` anlegen.
   3. Alltagskonto ohne Admin-Rechte anlegen, in die Gruppe `tradoor` aufnehmen.
   4. OIDC-Client `tradoor-gate`: Callback `https://trading.dreier.world/oauth2/callback`, PKCE an, nicht öffentlich, Geräte-Code aus, Refresh-Token-Laufzeit 525600 Minuten (365 Tage, die Höchstgrenze), Zugriff nur für Gruppe `tradoor`. Client-ID und Secret notieren.
   5. Für das Alltagskonto einen Einmal-Link erzeugen (siehe „Fremdes Gerät“), auf dem iPhone öffnen und „Passkey hinzufügen“.
7. oauth2-proxy:
   ```sh
   printf '%s' '<Client-Secret>' | sudo tee /etc/oauth2-proxy/client-secret >/dev/null
   head -c 32 /dev/urandom | base64 | tr '+/' '-_' | tr -d '\n' | sudo tee /etc/oauth2-proxy/cookie-secret >/dev/null
   sudo chmod 0600 /etc/oauth2-proxy/client-secret /etc/oauth2-proxy/cookie-secret
   ```
   `oauth2-proxy.cfg.example` nach `/etc/oauth2-proxy/oauth2-proxy.cfg`, Adressen und Client-ID eintragen. Unit installieren, `sudo systemctl enable --now oauth2-proxy`.

## Umstellen

1. `sudo cp /etc/caddy/Caddyfile /etc/caddy/Caddyfile.basic-auth.bak`
2. Den bisherigen Block `trading.dreier.world` in einen Block `:8089` mit `bind 127.0.0.1` umbenennen und `basicauth` daraus löschen. Die beiden Zeilen `@pages` und `header @pages …` aus der Vorlage in den inneren Block übernehmen. Einen neuen Block `trading.dreier.world` nach der Vorlage anlegen. Steht im alten Block ein `header_up X-Real-IP {remote_host}`, wird es im inneren Block zu `{http.request.header.X-Real-IP}` (siehe Vorlage), sonst sähe tradoor jeden Besucher als `127.0.0.1`.
3. `caddy validate --config /etc/caddy/Caddyfile` und `sudo systemctl reload caddy`.
4. Von einem Rechner außerhalb: `deploy/pi/auth/smoke.sh https://trading.dreier.world`. Jede Zeile muss `ok` sein.
5. Geräte anmelden: iPhone-Safari, die Home-Bildschirm-App, der Mac.

**Zurück zur Basic Auth:** `sudo cp /etc/caddy/Caddyfile.basic-auth.bak /etc/caddy/Caddyfile && sudo systemctl restart caddy`.

## Alltag

- **Neues Apple-Gerät:** Seite öffnen, „Mit Passkey anmelden“, Face ID. Beim allerersten Mal fragt Pocket ID einmal „Weiter zu tradoor-gate“.
- **Safari und Home-Bildschirm-App** haben getrennte Cookies. Jede meldet sich einmal an.
- **Fremdes Gerät ohne deinen Passkey:** entweder auf der Anmeldeseite „Andere Anmeldemöglichkeiten“ und den QR-Code mit dem iPhone scannen, oder per SSH einen Einmal-Link erzeugen. Er gilt 1 Stunde:
  ```sh
  sudo systemd-run --quiet --pipe --wait -p User=pocket-id -p EnvironmentFile=/etc/pocket-id/pocket-id.env \
    -p WorkingDirectory=/var/lib/pocket-id /usr/local/bin/pocket-id one-time-access-token <alltagskonto>
  ```
  `systemd-run` liest die root-only Umgebungsdatei und startet den Befehl als `pocket-id`, wie den Dienst.
  Auf dem fremden Gerät bei „Angemeldet bleiben?“ „Nicht angemeldet bleiben“ wählen. Zum Schluss dort `https://trading.dreier.world/oauth2/sign_out` öffnen und den Browser schließen; sonst bleibt das Gerät bis zu 400 Tage drin.
- **Alle Geräte abmelden** (Gerät verloren): in Pocket ID unter „Meine Apps“ bei `tradoor-gate` die Freigabe entfernen. Spätestens nach 1 Stunde muss jedes Gerät wieder Face ID machen. Einzelne Geräte lassen sich nicht abmelden; „Von anderen Geräten abmelden“ beendet nur die Sitzungen bei Pocket ID selbst, nicht den Zugang zur Seite.
- **Ein Jahr nicht benutzt:** Das Gerät braucht danach wieder Face ID.
- **Alle Geräte und der Passkey weg:** per SSH den Einmal-Link erzeugen (siehe oben) und einen neuen Passkey hinzufügen. Empfohlen ist ein zweiter Passkey außerhalb von iCloud, zum Beispiel in einem Passwortmanager.

## Was ohne Anmeldung antwortet

Nur oauth2-proxys eigene Pfade: `/oauth2/*` (Anmeldung, Rückruf, `/oauth2/ping`) und `/robots.txt` mit `Disallow: /`. Alles andere leitet auf die Anmeldung um oder antwortet `401`.

## Pocket ID nach außen

Mit `ANALYTICS_DISABLED` und `VERSION_CHECK_DISABLED` sendet Pocket ID keine Statistik und fragt nicht nach neuen Versionen. Es lädt weiterhin die FIDO-Metadaten der Passkey-Hersteller.

## Sicherung

`sudo deploy/pi/auth/install.sh` richtet sie ein. Täglich gegen 03:30 schreibt `tradoor-auth-backup` ein Archiv nach `/var/backups/tradoor-auth/` (root, 0600) und behält die letzten 14. Darin sind:

- die Pocket-ID-Datenbanken `pocket-id.db` und `francis.db`, im laufenden Betrieb konsistent kopiert (SQLite-Online-Backup)
- `/var/lib/pocket-id/data/uploads`
- `/etc/pocket-id` (mit `ENCRYPTION_KEY`) und `/etc/oauth2-proxy` (mit Client- und Cookie-Secret)

Das Archiv enthält also alle Geheimnisse des Tors. Nur root darf es lesen, und es darf nicht an einen offenen Ort.

```sh
sudo tradoor-auth-backup                        # jetzt sichern
sudo tradoor-auth-backup list                   # Archive
sudo tradoor-auth-backup verify <archiv>        # entpacken und prüfen, ändert nichts
journalctl -u tradoor-auth-backup               # Läufe des Timers
```

**Wiederherstellen:**

1. Archiv wählen (`sudo tradoor-auth-backup list`) und prüfen: `sudo tradoor-auth-backup verify <archiv>`.
2. `sudo tradoor-auth-backup restore <archiv>`. Das Skript:
   - hält oauth2-proxy und Pocket ID an,
   - legt den heutigen Stand unter `/var/backups/tradoor-auth/before-restore-<zeit>/` ab,
   - spielt Datenbanken, Uploads, `/etc/pocket-id` und `/etc/oauth2-proxy` zurück,
   - startet beide Dienste und lässt `smoke.sh` laufen.
3. Läuft danach etwas nicht, liegt der Stand von vorher im Ordner `before-restore-…`.

Auf einem neuen Pi: zuerst die Programme, Benutzer und Units nach „Einrichten“ (Schritte 2 bis 4 ohne den neuen `ENCRYPTION_KEY`), dann `install.sh`, das Archiv nach `/var/backups/tradoor-auth/` kopieren und `restore`. Der `ENCRYPTION_KEY` kommt aus dem Archiv. Ohne ihn lassen sich die gespeicherten Schlüssel von Pocket ID nicht lesen.

**Offen: eine Kopie auf ein anderes Gerät.** Die Archive liegen auf derselben Platte wie Pocket ID. Sie helfen bei einer kaputten Datenbank oder einem missglückten Update, nicht beim Ausfall der Platte. Bis es eine Kopie auf ein anderes Gerät gibt (zum Beispiel per `rsync` auf den Mac), bleibt bei Plattenverlust nur der Weg über „Einrichten“: neue Konten und neue Passkeys.

## Updates

Montags sieht `tradoor-auth-watch` nach neuen Versionen auf GitHub und schreibt das Ergebnis ins Journal. Es installiert nichts.

```sh
journalctl -u tradoor-auth-watch -n 5           # letzte Meldung
tradoor-auth-update check                       # jetzt prüfen; Exit 10 = es gibt eine neuere Version
sudo tradoor-auth-update install --dry-run      # laden und prüfen, nichts tauschen
sudo tradoor-auth-update install                # beide auf die neueste Version
sudo tradoor-auth-update install pocket-id --version v3.4.0
sudo tradoor-auth-update rollback pocket-id     # von Hand zurück auf die vorige Datei
```

Vor einem Update die Release-Notizen lesen, vor allem bei Pocket ID: Ein Update ändert dort die Datenbank.

`install` macht für jedes Programm:

1. Die Datei vom GitHub-Release laden.
2. Sie gegen die Prüfsummendatei des Releases und gegen den SHA-256-Digest prüfen, den GitHub für die Datei meldet.
3. Prüfen, dass die neue Datei auf dem Pi startet und die erwartete Version nennt.
4. Eine Sicherung anlegen (`tradoor-auth-backup`). Bei Pocket ID kommt eine Kopie von `/var/lib/pocket-id` nach `/var/lib/tradoor-auth/pocket-id-data.prev`.
5. Die bisherige Datei als `/usr/local/bin/<programm>.prev` behalten, tauschen und neu starten.
6. Den Dienst prüfen und `smoke.sh` gegen die Seite laufen lassen.
7. Schlägt etwas fehl: die vorige Datei zurück, bei Pocket ID auch die Daten von vorher (eine ältere Version startet nicht auf einer migrierten Datenbank), neu starten, erneut prüfen.

`TRADOOR_AUTH_TEST_FAIL=1` wertet die Prüfung nach dem Tausch als gescheitert. Damit lässt sich der Rückweg ausprobieren, zusammen mit `FORCE=1` auch ohne neue Version: `sudo FORCE=1 TRADOOR_AUTH_TEST_FAIL=1 tradoor-auth-update install oauth2-proxy`.

