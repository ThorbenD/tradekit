# Chart Views Implementation Plan

**Ziel** ist eine eigene Auswahl für vollständige Chart-Ansichten mit Desktop- und Telefon-Einstieg.

**Entwurf** liegt in [Chart Views](../specs/2026-12-29-chart-views-design.md).

## Ansicht definieren und speichern

- [x] In `web/src/workspace/views.test.ts` die vollständige Velo-Konfiguration, den Ersatz alter Stile und die Speicherung nach einem Konflikt prüfen. Den Test am bisherigen Verhalten rot sehen.
- [x] In `web/src/workspace/views.ts` die Velo-Ansicht als vollständigen Patch abbilden. Die UI wendet den Patch einmal per `patchPanel` an. Beim Anwenden die lokale Pane-Faltung des gewählten Charts öffnen.
- [x] Die ersetzte Merge-Logik und ihre Tests aus `boards.ts` und `boards.test.ts` entfernen. Die voreingestellten Day- und Swing-Boards behalten ihre bestehenden Pfade.

## Einstieg und Abnahme

- [x] Die Auswahl mit vorhandenem Dialogmuster umsetzen. „Views“ neben „Indicators“ und im Handy-Menü anbieten. Den alten Eintrag in „Built-in“ entfernen. Bei zwei Handy-Charts den Fokus beim Öffnen des Menüs bewahren.
- [x] Tests, Typprüfung, Build und alle 11 Budgets prüfen. Den gebauten Stand in Orca mit einem älteren Chart auf Desktop und Telefon öffnen und die Ansicht über Reload prüfen. Nichts in Produktion anwenden.
- [x] Den Fix auf dem Arbeitsbranch committen und die Ergebnisse im vorhandenen Bericht ergänzen.
