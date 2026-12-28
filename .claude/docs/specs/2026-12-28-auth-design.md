# Pocket ID als Tradoor-Anmeldung

## Login und Migration

Auf dem Pi prüft oauth2-proxy vor der Website bereits den Pocket-ID-Passkey. Tradoor erhält die geprüfte Pocket-ID-Identität und bietet unter Einstellungen → Account die Anmeldung an. Eine vorhandene Pocket-ID-Zuordnung öffnet auf jedem Gerät das gleiche Tradoor-Konto. Die Aktion setzt das reguläre Tradoor-Sitzungscookie.

Wer ein Tradoor-Konto hat, verbindet Pocket ID einmal ausdrücklich aus einer aktiven Tradoor-Sitzung. `account.owner` bleibt gleich. Zeichnungen, Journal, Handelsdaten, Benachrichtigungen und bestehende Sessions bleiben dem Konto zugeordnet. Bei zwei bereits angelegten Konten greift der vorhandene Dialog zur Kontozusammenführung. Die Aktion zum Anlegen eines Kontos vergibt eine eigene Konto-ID. Gastdaten bleiben unter ihrer bisherigen Browser-ID gespeichert.

Telegram bleibt während der Übergangszeit als Anmeldung verfügbar. `TRADOOR_TELEGRAM_LOGIN=false` schaltet die Kontoaktionen des Bots und neue Telegram-Logins ab. Bestehende Sitzungen laufen weiter, bis sie wie bisher enden. Telegram-Benachrichtigungen sowie Discord und der lokale Einzelkontomodus behalten ihre bisherigen Wege.

## Vertrauensgrenze und Berechtigungen

Der äußere Caddy entfernt eingehende Identitätsheader und setzt einen internen, zufälligen Proxy-Schlüssel für die beiden Account-Pfade. Er löst den Schlüssel erst zur Laufzeit auf. Caddys Admin-Schnittstelle liegt auf einem Unix-Socket in einem für den Dienst reservierten Verzeichnis mit Modus `0700`. oauth2-proxy reicht das OIDC-Subject aus seiner geprüften Sitzung als `X-Forwarded-User` durch. Der innere Caddy reicht auf diesen Pfaden Subject und Proxy-Schlüssel weiter. Tradoor akzeptiert nur eindeutige Header mit passendem Schlüssel. `TRADOOR_POCKET_ID_ISSUER` bindet die Zuordnung an den konfigurierten OIDC-Aussteller. In der Datenbank wird `pocket-id` als weiterer Provider für die vorhandenen Account- und Session-Tabellen gespeichert.

Die App bezieht ihre Berechtigungen weiterhin aus der Tradoor-Sitzung. Zum Verknüpfen sind die geprüfte Pocket-ID-Identität und eine gültige Tradoor-Sitzung desselben Browsers erforderlich. Die Kontodaten und App-Sitzungen behalten die vorhandene Autorisierung. Ein Pocket-ID-Login erhält dieselben regulären Rechte wie Discord, einschließlich der bestehenden Einschränkungen für die Entwicklerfunktionen. Die separate Pocket-ID-Websitzung endet über `/oauth2/sign_out`.

Die Konfiguration auf dem Pi wird erst beim späteren Deployment angepasst. Die OIDC- und Proxy-Details sind im [oauth2-proxy-Quellcode (OIDC-Subject)](https://github.com/oauth2-proxy/oauth2-proxy/blob/v7.15.6/providers/provider_data.go) und in der [Headerkonfiguration](https://oauth2-proxy.github.io/oauth2-proxy/configuration/overview/) dokumentiert.
