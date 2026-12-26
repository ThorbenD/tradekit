# Tor vor der Seite: Pocket ID und oauth2-proxy

Ersetzt die Basic Auth vor `trading.dreier.world`. Ein Gerät meldet sich einmal mit Face ID oder Touch ID an (Passkey im iCloud-Schlüsselbund) und kommt danach ohne Abfrage herein. Hintergrund und Entscheidungen: `.claude/docs/specs/2026-12-25-device-login-design.md`.

```
Browser ─► Caddy trading.dreier.world ─► oauth2-proxy 127.0.0.1:4180 ─► Caddy 127.0.0.1:8089 ─► tradoor-server 127.0.0.1:8080
Browser ─► Caddy auth.dreier.world    ─► Pocket ID    127.0.0.1:1411
```

Der tradoor-Code weiß nichts vom Tor. Updater und Healthcheck sprechen den Server direkt über `127.0.0.1:8080` an (`/etc/tradoor-update.conf`) und sind nicht betroffen.

| Datei | Ziel auf dem Pi |
|---|---|
| `pocket-id.env.example` | `/etc/pocket-id/pocket-id.env` (root, 0600) |
| `pocket-id.service` | `/etc/systemd/system/` |
| `oauth2-proxy.cfg.example` | `/etc/oauth2-proxy/oauth2-proxy.cfg` (root, 0644) |
| `oauth2-proxy.service` | `/etc/systemd/system/` |
| `Caddyfile.example` | Vorlage für die Blöcke in `/etc/caddy/Caddyfile` |
| `smoke.sh` | läuft von jedem Rechner aus |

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

**Zurück zur Basic Auth:** `sudo cp /etc/caddy/Caddyfile.basic-auth.bak /etc/caddy/Caddyfile && sudo systemctl reload caddy`.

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
