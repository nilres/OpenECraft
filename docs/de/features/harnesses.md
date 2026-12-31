# Kabelbäume

Kabelbäume mit 3D-Topologie, Schutz- und Befestigungselementen, KBL-Export, der
Kabelbaum-Schnittstelle für Maschinen und Nagelbrettzeichnungen (*Verbindungen ›
Kabelbäume…*). Das Beispielprojekt `conveyor` hat einen Türkabelbaum.

## Kabelbäume und ihre Leitungen

Einzelne Punkt-zu-Punkt-Verbindungen (`-S1:13 – -K1:A1`) werden Kabelbäumen zugeordnet
(`-WH1`), unabhängig von den anderen Verbindungen desselben Potenzialabschnitts;
Zuordnungen folgen umbenannten Betriebsmitteln, fehlende Verbindungen werden von der
Prüfung gemeldet. Die Auswertung *Kabelbaumdaten* listet ihre Leitungen mit Länge (im
Schaltschrankaufbau verlegt oder die im Kabelbaum eingetragene Länge) und Endenbehandlung auf, das
Kabelbaumfenster zeigt die Steckverbinder mit ihrer Pinbelegung und den
Bündeldurchmesser.

## 3D-Kabelbaumgeometrie

Knoten und Segmente mit Mittellinien, abgeleitet aus den 3D-Verlegungen des
Schaltschrankaufbaus (Steckverbinder außerhalb davon um einen gemeinsamen Knoten
angeordnet) oder im Kabelbaum gespeichert und bearbeitet (Positionen, Biegeradien,
Nagelbrettlängen, Stützpunkte); jede Leitung wird durch die Segmente geführt, jedes
Segment hat seinen Bündeldurchmesser; Band, Schläuche, Wellrohre, Geflechtschläuche und
Schrumpfschlauch auf (Teilen von) Segmenten, Clips, Kabelbinder, Tüllen und Halter an
Positionen; die Prüfung meldet unterbrochene Topologien und zu kleine Biegeradien;
Export des Bündels in 3D (glTF, JT, SolidCraft).

## KBL

VDA 4964, Schema KBL 2.4 SR-1, in den Tests gegen das Schema geprüft: ein Container je
Kabelbaum mit allgemeinen Leitungen und Kabeln (Adern), Steckverbindergehäusen mit
Slots und Kammern, Kontakten, Dichtungen und Blindstopfen, Leitungsschutz,
Befestigungen, Zubehör, Beipackteilen, Baugruppen und Komponenten, den Verbindungen
zwischen Kontaktpunkten, Schaltplanverbindungen (Potenzialen), Verdrahtungsgruppen,
Projektoptionen als Modulen, Revisionen, Freigaben, Einheiten, Standardtoleranzen und
der 3D-Topologie (Exporter `kbl`, `kbl_zip`).

## Kabelbaum-Schnittstelle

Für Maschinen und Werkzeuge ([harness-interface.md](../../harness-interface.md)): die
vollständigen Kabelbaumdaten als JSON (`harness_json`, Befehl `harness_data`) und die
Leitungsfertigungsliste für Schneide-, Abisolier- und Crimpautomaten
(`harness_processing`, CSV in Fertigungsreihenfolge mit Zuschnittlängen,
Abisolierlängen, Kontakten und Dichtungen), auch in den Formaten von Komax
(`wire_komax`, CSV), Schleuniger (`wire_schleuniger`, XML) und Rittal Wire Terminal
(`wire_rittal`, CSV); das Plugin *Kabelbäume* bearbeitet
Topologie, Schutzelemente, Befestigungen, Endenbehandlung und weitere Teile von der
Kommandozeile und über MCP.

Auch die Einzeladern eines Schaltschranks kommen in diese vier Listen: `source` wählt
`harness`, `panel` (die im Schaltschrankaufbau verlegten Leitungen, die zu keinem Kabelbaum
gehören und keine Kabelader sind) oder `all`, `enclosure` einen Schrank. Ohne sie enthalten
die Listen die Kabelbäume, in einem Projekt ohne Kabelbäume die Schrankleitungen. Die Längen
sind die der Verlegung im Schrank, Abisolierlängen und Aderendhülsen die der Leitungsenden;
bei einer Zwillingshülse steht der Artikel bei der ersten ihrer beiden Leitungen.
Verbindungen, die der Schaltschrankaufbau nicht verlegen konnte, haben keine Länge und
fehlen: zuerst die offenen Leitungen prüfen.

**Texte auf den Leitungen:** Ein Automat, der auf die Leitungen druckt, bekommt je einen Text für Anfang, Ende und Mitte
jeder Leitung (`text_from`, `text_to`, `text_middle` der Listen für Komax, Schleuniger und Rittal). `{wire}`, `{from}`,
`{to}`, `{harness}`, `{color}` und `{section}` stehen für die Werte der Leitung: `{wire} {to}` druckt ihre Nummer und ihr
Ziel. Die Liste hat dann die Spalten `TextFrom`, `TextTo` und `TextMiddle`; ein Exportprofil behält die Texte je Automat.

**Nur Neues:** Das Projekt kann festhalten, welche Leitungen der Automat bekam. *Neue
Leitungen speichern…* unter *Layoutbereich › Bearbeitung* speichert die Leitungen, die seit
der letzten Liste neu oder geändert sind, und hält sie fest (Parameter `scope=new` der vier
Listen, danach `mark_wires_exported`). Eine Leitung gilt als geändert, wenn Nummer, Farbe,
Querschnitt, Zuschnittlänge, Abisolierlängen, Kontakte oder Dichtungen abweichen, nicht wenn
ein Gerät umbenannt wird. `wire_removals` listet die exportierten Leitungen, die nicht mehr
gebraucht werden: `deleted` (gelöscht), `changed` (der zuvor gefertigte Stand) und
`not_routed` (noch verbunden, aber im Schaltschrankaufbau ohne Weg). *Ausgebaut*
(`forget_exported_wires`) entfernt die gelöschten und geänderten, `wire_export_status` zählt
alle. Die Produktions-Leitungsliste (`wire_list`) enthält immer jede Leitung.

## Nagelbrettzeichnungen

Maßstäbliche Nagelbretter: das Bündel als Äste von einem gemeinsamen Knoten zu den
Steckverbindern, jeder so lang, wie es die Leitungslängen erfordern, und so dick wie
sein Bündel, mit Nägeln, Astlängen und der Pintabelle jedes Steckverbinders, auf A3 im
kleinsten Normmaßstab, der passt (Kabelbaumfenster › *Nagelbrett (SVG)…*, Exporter
`nailboard`, Befehl `harness_nailboard`).
