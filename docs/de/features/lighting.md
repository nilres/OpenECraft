# Beleuchtungsberechnung

Das Licht der Leuchten in den Räumen eines Grundrisses berechnen: die Beleuchtungsstärke auf der Nutzebene als Karte, das Leuchtenfeld, das ein Raum braucht, und ein Bericht darüber, was jeder Raum fordert und erreicht.

## Was berechnet wird

Die Berechnung nimmt die Räume so, wie das [Layout](panel-layout.md) sie hat: ihre
Grundrisse, Höhen und Innenwände und die Leuchten, die darin platziert sind. Nichts
wird ein zweites Mal gezeichnet.

- **Leuchten**: die Elemente eines Raums, deren Artikel eine Leuchte der
  Gebäudeinstallation ist. Eine an der Decke kann von ihr abgehängt und gedreht
  werden; ihr Licht ist die Lichtverteilung ihres Artikels
  ([Lichtverteilungen](#lichtverteilungen)).
- **Nutzebene**: die Beleuchtungsstärke wird an den Punkten eines Rasters auf der
  Nutzebene des Raums berechnet, ohne einen Streifen entlang der Wände. Der Abstand
  der Punkte folgt der Größe des Raums (0,2 m in einem Raum von 1 m, 1 m in einem von
  10 m).
- **Direktes Licht**: das Licht jeder Leuchte erreicht jeden Punkt nach dem
  quadratischen Abstandsgesetz, mit der Lichtstärke, die ihre Lichtverteilung in
  dieser Richtung hat; Wände schatten es ab.
- **Reflektiertes Licht**: Decke, Wände und Boden werden in Teilflächen geteilt, die
  das Licht, das sie bekommen, nach ihrem Reflexionsgrad weitergeben, bis nichts mehr
  weiterzugeben ist. Eine Innenwand hält das Licht auf ihrer Seite.
- **Ergebnis**: der Wartungswert der Beleuchtungsstärke im Mittel, am dunkelsten und
  am hellsten Punkt, die Gleichmäßigkeit (dunkelster Punkt durch Mittel), die
  Beleuchtungsstärke der Wände und der Decke, der Lichtstrom, die Leistung und die
  Leistung je Fläche.

Das Ergebnis ist eine Planungshilfe, kein Nachweis nach einer Norm: der Wartungswert
der Beleuchtungsstärke des leeren Raums, ohne Möbel und ohne Tageslicht.

## Lichtverteilungen

Ein Artikel nimmt die Lichtverteilung, die sein Hersteller veröffentlicht, als
EULUMDAT-Datei (`.ldt`) oder IES-Datei (`.ies`) in der Registerkarte *Grafik* des
[Artikeleditors](parts.md), der sie als Polardiagramm mit ihrem Lichtstrom zeigt. Sie
wird mit dem Artikel gespeichert, im Projekt und auf dem Artikelserver. Die generischen
Leuchten des Katalogs haben eine.

| Der Artikel hat | Die Berechnung verwendet |
| --- | --- |
| Eine Lichtverteilung | Die Lichtstärken der Datei, mit der Leuchte gedreht |
| Nur einen Lichtstrom (`Luminous flux: 3600 lm` in seinen technischen Daten) | Eine matte Fläche, die mit diesem Lichtstrom nach unten strahlt; die Ergebnisse nennen sie als geschätzt |
| Keines von beiden | Nichts: die Leuchte bleibt dunkel, und die Prüfung nennt sie |

## Die Eingaben eines Raums

| Eingabe | Bedeutung | Vorgabe |
| --- | --- | --- |
| *Nutzung* | Wofür der Raum da ist: Büro, Besprechungsraum, Korridor, Werkstatt, Wohnzimmer und andere, jede mit der Beleuchtungsstärke und der Gleichmäßigkeit, die sie fordert (`list_lighting_uses`) | Keine |
| *Geforderte Beleuchtungsstärke*, *Geforderte Gleichmäßigkeit* | Eingegebene Werte gehen denen der Nutzung vor | Die der Nutzung |
| *Nutzebene* | Höhe über dem Boden | 750 mm |
| *Randzone* | Streifen entlang der Wände, der nicht zur Nutzebene gehört | 500 mm |
| Reflexionsgrade | Der Decke, der Wände und des Bodens | 0,7, 0,5, 0,2 |
| *Wartungsfaktor* | Der Anteil des Lichts, der mit gealterten Lampen und verschmutzten Flächen bleibt | 0,8 |

Die Werte der Nutzungen sind die für Arbeitsstätten üblicherweise aus EN 12464-1
veröffentlichten (ein Büro 500 lx mit einer Gleichmäßigkeit von 0,6, ein Korridor
100 lx mit 0,4) und übliche Richtwerte für Wohnungen.

## Der Arbeitsbereich Beleuchtung

*Werkzeuge › Beleuchtung* öffnet den Arbeitsbereich *Beleuchtung* mit seiner
Registerkarte ([Benutzeroberfläche](../user-interface.md)).

- Die *Beleuchtungsansicht* zeigt die Räume einer Etage mit ihren Leuchten und der
  Beleuchtungsstärke als Farbbänder, Isolinien und Werte; *3D* zeigt die Räume mit der
  Beleuchtungsstärke ihrer Decken, Wände und Böden. Eine Leuchte an der Decke wird an
  ihren neuen Platz gezogen, und die Karte folgt.
- *Beleuchtungsdaten* enthält die Eingaben des gewählten Raums oder den Platz, die
  Abhängung und die Drehung der gewählten Leuchte.
- *Beleuchtungsergebnisse* listet die Räume mit dem, was gefordert und erreicht ist.

Die Räume werden im Hintergrund berechnet, sobald sie sich ändern.

## Ein Leuchtenfeld

Ist ein Raum gewählt, bietet *Beleuchtungsdaten* unter *Leuchtenfeld* die Leuchten für
die Decke an. *Anordnen* setzt das kleinste regelmäßige Feld der gewählten Leuchte, das
die geforderte Beleuchtungsstärke erreicht, an die Decke, in einem Rückgängig-Schritt.
Die Anzahl wird durch Berechnen von Feldern aus Reihen und Spalten gefunden, nicht aus
einer Tabelle. Die Leuchten, die dort hängen, machen dem Feld Platz oder bleiben und
zählen mit *Leuchten an der Decke behalten* mit.

## Bericht und Export

| Ausgabe | Wo | Inhalt |
| --- | --- | --- |
| Bericht *Beleuchtung der Räume (Beleuchtungsstärke)* (`lighting`) | Fenster *Berichte*, eine Berichtsseite, `report` | Eine Zeile je Raum: Nutzung, geforderte Werte, mittlere und kleinste Beleuchtungsstärke, Gleichmäßigkeit, Leuchten, Lichtstrom, Leistung, Leistung je Fläche und ob der Raum erreicht, was er fordert |
| Export *Beleuchtungsbericht* als PDF (`lighting_report_pdf`) | *Datei › Export*, `export` | Eine Seite je Raum: der Grundriss mit der Karte, ihren Werten und ihrer Legende, die Ergebnisse, die Grundlagen der Berechnung, die Leuchten mit ihren Artikeln und der Hinweis, dass es eine Planungshilfe ist |
| Export *Beleuchtungsbericht* als SVG (`lighting_report`) | *Datei › Export*, `export` | Dieselben Blätter untereinander in einer Zeichnung |
| Export *Räume und Leuchten für DIALux und Relux* als STF (`lighting_stf`) | *Datei › Export*, `export` | Die Räume mit Umriss, Höhe, Nutzebene, Türen und Fenstern und die Leuchten an ihren Plätzen, gedreht wie hier; ein Abschnitt je Leuchtenart mit Hersteller, Bestellnummer, Größe, Leistung und Lichtstrom |
| Export *Räume und Leuchten für DIALux und Relux* als IFC (`lighting_ifc`) | *Datei › Export*, `export` | IFC 2x3: die Gebäude mit einem Geschoss je Etage, ein Raum (Space) je Raum mit der Beleuchtungsstärke, die er fordert, und die Leuchten in ihren Räumen mit ihrem Typ (Hersteller, Bestellnummer, Leistung, Lichtstrom) |

Beide Exporte des Berichts nehmen die Räume, die Leuchten haben oder Licht fordern;
die Option `room` gibt das Blatt eines Raums.

Die beiden Dateien für DIALux und Relux bringen alle Räume und ihre Leuchten in ein
anderes Lichtplanungsprogramm, damit dort keines von beiden ein zweites Mal
gezeichnet wird; `lighting_stf` nimmt die Option `room` ebenfalls. Sie nennen keine
Lichtverteilung: das andere Programm findet die Leuchte über Hersteller und
Bestellnummer, oder ihre LDT- oder IES-Datei wird dort zugewiesen. STF hat keine
öffentliche Beschreibung; die Datei enthält, was offene Exporter des Formats
schreiben. Die IFC-Datei wurde mit dem IFC-Leser von FreeCAD zurückgelesen. Keine
der beiden Dateien wurde bisher in DIALux evo oder ReluxDesktop geöffnet.

## Prüfung

Die Prüfung *Beleuchtung: Räume und Leuchten* der Projektprüfung nennt, sobald ein Raum
für die Berechnung eingerichtet ist: eine Nutzung, die nicht in der Tabelle steht, eine
Nutzebene, die nicht unter der Decke liegt, Leuchten außerhalb des Grundrisses ihres
Raums, Leuchten, die nur aus ihrem Lichtstrom berechnet werden, und Leuchten, die
dunkel bleiben.

## Befehlszeile

Alles, was der Arbeitsbereich tut, ist ein Befehl der
[Befehlszeile](../command-line.md) und des MCP-Servers:

```bash
openecraft-cli new_project --example office_lighting --path office.oec
openecraft-cli list_lighting_uses -p office.oec
openecraft-cli set_room_lighting -p office.oec --room +MR1 --use meeting --plane 750
openecraft-cli import_photometry -p office.oec --path panel.ldt --part PRJ.PANEL-LED-600
openecraft-cli estimate_luminaires -p office.oec --room +MR1 --part PRJ.PANEL-LED-600
openecraft-cli arrange_luminaires -p office.oec --room +MR1 --part PRJ.PANEL-LED-600
openecraft-cli calculate_lighting -p office.oec --room +MR1
openecraft-cli report -p office.oec --kind lighting --format csv
openecraft-cli export -p office.oec --format lighting_report_pdf --path lighting.pdf
openecraft-cli export -p office.oec --format lighting_report --options room=+MR1 --path meeting.svg
openecraft-cli export -p office.oec --format lighting_stf --path office.stf
openecraft-cli export -p office.oec --format lighting_ifc --path office.ifc
```

`list_lighting` listet die Räume mit ihren Eingaben und Leuchten, `set_luminaire`
verschiebt, hängt ab oder dreht eine Leuchte, und `calculate_lighting` mit `--points`
gibt auch den Wert an jedem Punkt des Rasters.

## Das Beispiel

Das Beispielprojekt *19 · Bürobeleuchtung* (`office_lighting`) hat ein Großraumbüro,
einen Korridor und einen Besprechungsraum auf einer Etage: LED-Panels mit eigener
Lichtverteilung in den Büros, Downlights im Korridor, jeder Raum mit dem Feld, das
*Anordnen* ihm gibt, der Installationsplan der Etage und der Bericht der Räume als
Seiten.
