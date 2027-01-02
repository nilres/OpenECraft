# Symbole und Bibliotheken

Die mitgelieferten Symbolbibliotheken (IEC, NFPA / JIC, GB, GOST, JIS, CH, Fluidtechnik, R&I, einpolig) und der Symboleditor für eigene Symbole.

## Symbolbibliothek IEC 60617

**Symbolbibliothek IEC 60617** (~330 Symbole): Relaisspulen (AC, Stromstoß, gepolt,
Zeitrelais, Zeitschaltuhren, Zähler, Über- / Unterspannungsrelais),
Schließer-/Öffner-/Wechslerkontakte (voreilend / nacheilend, Wischer, anzugs- /
abfallverzögert), Druck- / Zug- / Schlüssel- / Fuß- / Wahlschalter mit Rückstellung oder
Rastung und Schaltstellungsdiagrammen, Not-Halt mit Dreh- / Zug- / Schlüsselentriegelung,
Nocken- / Rollen- / Druck- / Strömungs- / Füllstand- / Bimetallschalter, induktive,
kapazitive, magnetische und optoelektronische Sensoren, Schmelzsicherungen (NH),
Sicherungsschalter und -trennschalter, Trennschalter und Lasttrennschalter,
Leistungsschalter, Fehlerstromschutzschalter, Motorschutzschalter, Überlastrelais, AC- /
DC- / EC-Motoren und Lüfter, Meldeleuchten, Leuchten (L, N, PE), Signalleuchten, Sirenen,
anzeigende, schreibende und zählende Messgeräte, Stromwandler,
1- und 3-phasige Transformatoren (Schaltgruppen) und Spartransformatoren, Gleichrichter
und Umrichter, Klemmen, Spleiße und Leitungsverbinder, SPS-Ein-/Ausgänge, Potenziale, Unterbrechungspunkte sowie
Elektronik: Widerstände, Kondensatoren (auch gepolt), Dioden, Z- und Fotodioden, LEDs,
NPN- / PNP-Transistoren, N-Kanal-MOSFET, Thyristor, Triac, NTC-Thermistor,
Fotowiderstand, Optokoppler und Brückengleichrichter.

## Symbole für Installationspläne

**Symbole für Installationspläne** (IEC 60617-11): Aus-, Wechsel-, Kreuz-, Serien- und
Jalousieschalter, Dimmer, Taster, Leuchtenauslass, Wandleuchte, Einbauleuchte, Strahler,
Leuchtstofflampe und Notleuchte, Steckdosen mit PE (einfach, doppelt, dreifach, mit
Schalter, spritzwassergeschützt, CEE-Drehstrom), Abzweigdose, Geräteanschlussdose, Daten-
und Antennendose, Heizelement, Raumthermostat, Motor, Lüfter, Türsprechstelle, Klingel,
Rauchwarnmelder, Bewegungsmelder, Fenster- oder Türkontakt und Verteiler, jeweils mit
einem Anschlusspunkt für das Kabel oben. Installationsplan-Seiten zeichnen ein
Betriebsmittel mit dem Plansymbol seines Artikels (*Plansymbol* in den Montagedaten des
Artikels, Befehl `set_plan_symbol`, Liste `plan_symbols`) oder dem seiner Art.

## Gerätefamilien

Eine **Gerätefamilie** hält ein Betriebsmittel einer Installation mit allem zusammen,
in dem es vorkommt: eine *Schutzkontakt-Steckdose*, einen *Installationsschalter*, einen
*Leitungsschutzschalter*. Sie hat

- **Varianten**, die Formen des Geräts (einfache, doppelte, dreifache Steckdose; 1- bis
  4-poliger Leitungsschutzschalter), genau eine davon gewählt, jede ein eigener Artikel;
- **Optionen**, womit es ausgestattet sein kann (Klappdeckel IP44, USB-Ladegerät,
  Hilfsschalter), beliebig viele davon: ein Zeichen neben dem Plansymbol, ein
  Zubehörartikel, Werte von Eigenschaften, für alle Varianten oder für einige
  erhältlich (*Erhältlich für*); Optionen einer Gruppe schließen sich gegenseitig aus;
- **Zeichnungen**: ein Schaltplansymbol und ein Installationsplansymbol mit der
  gemeinsamen Grafik und einer Ebene je Variante und Option, und das 3D-Modell des
  Artikels jeder Variante;
- **Produktserien** (Hersteller, Muster der Bestellnummer wie `{variant}` oder
  `{usb?=U|N}`), je Projekt gewählt, und Eigenschaftswerte, die ihre Betriebsmittel
  annehmen.

Eine Familie kann auf einer Basisfamilie aufbauen und übernimmt deren Varianten,
Optionen und vorgeschlagene Texte. Die eingebauten Familien decken die generischen
Installationsartikel ab (Steckdosen, CEE, Schalter, Leuchten, Anschlussdosen,
Leitungsschutzschalter, Schmelzsicherungen, Fehlerstromschutzschalter); eigene werden in der
Bibliothek des Benutzers und, wenn sie benutzt werden, im Projekt gehalten
(Eigenschaftsdatenbank, Dateien von Eigenschaftsbibliotheken). Ein aus einer Familie
platziertes Betriebsmittel ist eines ihrer ersten Variante; seine Variante und Optionen
werden in seinen Eigenschaften oder seinem Kontextmenü (*Gerätefamilie*) geändert, im
Schaltplan wie im Gebäude: Artikel, Zubehör, Symbole und Anschlusspunkte folgen.
Befehle: `list_device_families`, `device_family`, `define_device_family`,
`remove_device_family`, `set_device_variant`, `set_product_series`; `place_installation`
nimmt `family`, `variant`, `options` und `text`; `device_family` gibt auch die eigenen
Felder der Familie aus (`own`), sodass sie Feld für Feld nachgebaut werden kann.
Eine Familie entsteht auch Schritt für Schritt wie im Symboleditor, ohne verborgene
Felder (Plugin `device_families`): `new_device_family`, `set_device_family`,
`add_family_parameter`, `set_family_value` (auch sein Schlüssel, seine Auswahl, sein Platz,
der Platz seines Parameters und die Varianten, für die er erhältlich ist), `set_family_variant`
(Name, Schlüssel, Platz und die Varianten, über die sie gezeichnet wird), `remove_family_parameter`,
`family_drawing`, `draw_family`, `add_family_body`, `set_family_body` (mit `value`: was
der Wert an einem übernommenen Körper ändert), `set_family_connection` (die Anschlüsse
der Familie: Namen und Bedingungen; ihre Punkte werden von selbst platziert und nur verschoben) und
`set_family_element` (ein Element einer Zeichnung unter einer Bedingung, mit einem Wert
ausgeblendet oder verschoben, oder ein Anschlusspunkt verschoben).

Die Steckdose Typ F hat Klappdeckel (IP44), USB-Ladegerät und Überspannungsschutz
(ein eigenes Modul, eine Stelle mehr) als Optionen jeder Variante, im
Installationsplan, in den Zeichnungen des Symboleditors und in 3D; im Installationsplan stehen die Zeichen *USB* und *SPD* über dem Symbol, zwischen Wand und Dose. Eine Basisfamilie wie *Steckdose* hält nur, was die auf
ihr aufbauenden Familien teilen: Sie hat keine eigene Variante, wird im
Einfügezentrum nicht angeboten und steht im Symboleditor unter *Grundfamilien*. Dort
wird eine neue Familie leer, als *Kopie dieser Gerätefamilie* oder als *Gerätefamilie,
die auf dieser aufbaut* angelegt; *Löschen* entfernt eine eigene Familie nach Rückfrage, eine
eingebaute wird auf ihren eingebauten Stand zurückgesetzt. Ist die eingebaute Familie neuer
als die Fassung des Nutzers, sagt es der Symboleditor und bietet *Eingebaute übernehmen*
oder *Meine behalten* an.

Steckdosen sind Unterputz oder Aufputz (Optionsgruppe *Montageart*), mit oder ohne
Klappdeckel, IP44 oder IP55 (Optionsgruppe *Schutzart*; IP55-Gehäuse sind grau). Ein
**Preset** ist eine benannte Kombination aus Variante und Optionen einer Familie: die
*Steckdose außen* von Typ F und Typ E ist Aufputz mit Klappdeckel, IP55. Das
Einfügezentrum listet jedes Preset unter seiner Familie, und die Eigenschaften eines
Geräts bieten die Presets seiner Familie an; Presets entstehen in der *Übersicht* einer
Familie im Symboleditor, neben Name, Basisfamilie, vorgeschlagenen Texten, Werten,
Produktserien und Produkten. Geräte der früheren Familie *Schutzkontakt-Steckdose, außen
/ Feuchtraum* werden als Typ F mit diesen Optionen gelesen. Ein Gerät kann eine andere
Produktserie nehmen als die, die das Projekt für seine Familie gewählt hat
(*Produktserie* in seinen Eigenschaften): sein Artikel und die Stückliste folgen ihr.
*Neu › Basisfamilie* legt eine Familie ohne Varianten an, auf der andere aufbauen (auf
deren Hauptseite als *Basisfamilie* wählen); eine eingebaute Familie gehört zum
Programm: sie kann nicht gelöscht, nach einer Änderung nur zurückgesetzt werden.
Die *Steckdose Typ E (FR/BE)* steht neben Typ F, mit Erdungsstift statt
Schutzkontaktbügeln; die Installationsplansymbole nach IEC 60617 zeichnen beide gleich.
Der Symboleditor zeigt, woher eine Familie kommt (eingebaut, deine Bibliothek, das
geöffnete Projekt), und in seiner 3D-Ansicht, worauf das Teil montiert wird, mit dem
Ursprung seines Modells: die Tragschiene TS35, wo der Schaltschrankaufbau es aufsetzt,
oder die Wand.

**Parameter.** Eine Familie hat Parameter mit Typ: eine Anzahl (die Steckplätze einer
Steckdose, 1 bis 4: ab zwei zeigt ihr Installationsplan-Symbol einen Strich und die Zahl),
Auswahlen mit genau einem Wert (*Montageart*: Unterputz oder Aufputz, immer eine;
*Schutzart*: keine, IP44 mit Klappdeckel, IP55 mit Klappdeckel), Optionen mit ja oder nein
(USB-Ladegerät, Überspannungsschutz) und zuletzt die Produktserie. Einfügezentrum und
Eigenschaften zeigen sie als scrollbare Liste (Zahlenfeld, Häkchen, Auswahl), das
Kontextmenü *Gerätefamilie* hat ein Untermenü je Parameter. Im Symboleditor sind die
Optionen eines Parameters ein Ordner von Ebenen, sortiert durch Ziehen innerhalb des
Ordners; bei einem Ordner, dessen Optionen kombinierbar sind, ist *Schließen sich aus*
ausgeschaltet. Eine Ebene kann je Steckplatz wiederholt werden und mit der Anzahl wachsen,
und Texte eines Symbols übernehmen die Werte des Geräts: `{count}`, `{Degree of protection}`.
Auch das 3D-Modell einer Familie sind Daten: Körper (Quader, Zylinder, Umrisse) ab dem
Montagebezug, jeder mit einer Bedingung auf die Parameter, wiederholt oder mit der Anzahl
wachsend; die Steckdosen sind daraus gebaut, und die 3D-Ansicht des Symboleditors listet
die Körper einer Familie mit den Einstellungen des gewählten. Der Reiter *3D* des
Menübands legt einen Quader, Zylinder oder eine Extrusion an, löscht, dupliziert und
sortiert den gewählten Körper und stellt ein, wie er mit den Körpern davor verknüpft wird
(*Verbinden*, *Abziehen*, *Gemeinsames behalten*: exakt für jede Form, ein Zylinder als
das Prisma mit 24 Seiten, als das er gezeichnet wird) und wie oft er da ist (*Einmal*,
*Einmal je Anzahl*, *Wächst mit der Anzahl*). Die Namen der eingebauten Körper erscheinen
in der Sprache des Programms, eigene Namen wie eingegeben.
Der Editor öffnet mit der Startseite *Bibliothek*, alle Familien als Baum; der Pfad über
der Zeichnung (*Bibliothek › Steckdose › Schutzkontakt-Steckdose*) führt zurück, *Ansicht der
Familie* wechselt zwischen *Übersicht*, *2D* und *3D*, und die Registerkarten des Menübands heißen ebenso: *2D* nur in einer Zeichnung und *3D* nur in 3D.

Das **Einfügezentrum** listet die Familien als Baum (jede Familie, darunter die auf ihr
aufbauenden; unter ihrem Namen ihre Parameter: *Anzahl der Steckdosen 1–4 · Schutzart · …*) und platziert sie im Schaltplan; ist die Gebäudeansicht in einem Raum
aktiv, ist es auch das Einfügezentrum des Raums: die Familien und die Artikel, die an
seine Wände kommen (Dosen, Schalter, Leuchten, Heizung, Abzweigdosen), die
Schutzeinrichtung, für die die Artikel in den Schaltplan kommen, Variante und Optionen
des Artikels, der gerade platziert wird, und der Text an seinem Symbol; ein Klick auf
die Wand platziert ihn in seiner Montagehöhe (*Einfügen › Dosen, Schalter, Heizung*
öffnet es). Auch im Schaltplan zeigt eine Familie, die gerade platziert wird, das
3D-Modell ihres Artikels und Variante und Optionen vor dem Klick; *Bearbeiten* öffnet
die Familie im Symboleditor.

Der **Symboleditor** (*Stammdaten › Symboleditor* oder *Im Symboleditor bearbeiten* in
der Eigenschaftsdatenbank) bearbeitet die Familien und Symbole der Bibliothek des
Benutzers und nimmt das ganze Fenster ein, solange er offen ist; das Projekt wartet. Er
hat ein Menüband wie das Hauptfenster (*Gerätefamilie*, *Bibliothek*, *Bearbeiten*,
*Zeichnen*, *Ansicht*), die Zeichnung in der Mitte, links den Bereich *Struktur* und
rechts den Bereich *Parameter*. Die Bereiche sind Registerkarten
wie die des Hauptfensters: an einen anderen Platz gezogen, geteilt, als Fenster im
Editor schwebend (Bereichsmenü *…*) und wieder angedockt; *Struktur*
schließt mit dem Kreuz ihrer Registerkarte und öffnet wieder aus dem Menüband.
*Struktur* listet, was die Ansicht zeigt: in der 3D-Ansicht die Körper des Modells,
nach ihrer Bedingung gruppiert (*Immer* zuerst), jeder mit Symbol, Name und Art, in einer Zeichnung ihre Elemente und Anschlusspunkte; darunter zeigt der Bereich *Eigenschaften*, eine eigene angedockte Registerkarte, die Eigenschaften des Gewählten. Ein Klick in die Liste wählt das Element in der Ansicht,
ein Klick auf einen Körper in der 3D-Ansicht wählt ihn in der Liste (magenta markiert, wie das Gewählte in den Zeichnungen).

*Parameter* zeigt jeden Parameter der Familie als Ordner. Eine **Anzahl** (die
Steckdosen einer Steckdosenkombination) hat einen kleinsten, einen größten und einen
Standardwert und den Versatz, um den jedes weitere Stück in den Zeichnungen und im
3D-Modell verschoben wird; die Varianten der Anzahlen entstehen daraus und werden nicht
einzeln gespeichert. Eine **Auswahl** ist *genau eine* (immer einer ihrer Werte, der
Standard, wenn keiner gewählt ist, etwa Unterputz oder Aufputz) oder *höchstens eine*
(kein oder ein Wert, etwa die Schutzart); ihre Werte sind die Ebenen des Ordners, nur
in ihm verschoben, dort hinzugefügt, umbenannt und gelöscht, und nur einer von ihnen
lässt sich anhaken. Art und Standard stehen grau neben dem Namen des Ordners
(*Montageart · genau eine · Standard: Unterputz*). Ein **Ja/Nein** ist eine Ebene (ein
USB-Ladegerät). *Neuer Parameter* fügt eine Anzahl, eine Auswahl genau einer, eine
Auswahl höchstens einer oder ein Ja/Nein hinzu. Die Grundebene *Gemeinsame Grafik* ist,
was jedes Gerät der Familie zeigt. Jede Karte zeigt ihr Installationsplan- und
Schaltplansymbol und ihr 3D-Modell mit den gezeigten Werten; ein Klick auf das 3D-Bild
zeigt es sofort. *Bibliothek speichern* behält die Änderungen; Schließen mit
ungespeicherten Änderungen fragt, ob gespeichert, verworfen oder weitergearbeitet werden
soll, und das Speichern von Familien, die das offene Projekt benutzt, fragt, ob sie dort
ersetzt werden sollen.

Die Übersicht einer Familie legt fest, worauf ihre Geräte **montiert** sind (Wand,
Decke, Boden, Erdreich im Freien, Hutschiene, Montageplatte eines Gehäuses; auf einer
Grundfamilie aufgebaut übernimmt sie deren Montage) und den **Nullpunkt** ihres
3D-Modells: den Punkt, der am Montagebezug sitzt (bei Unterputz die Wandoberfläche in
der Mitte der Dose; x nach rechts, y nach oben, z aus der Wand). Die 3D-Ansicht zeigt
die Montage; den Nullpunkt zeigt und setzt das Werkzeug *Nullpunkt wählen*, mit einem
Klick auf das Modell oder eingegeben in seinem kleinen Menü; oben rechts hat die Ansicht
einen Ansichtswürfel, seine Achsen heißen x (rot), y (grün) und z (blau). Die Übersicht listet auch die
Familien, die auf der Familie aufbauen, jede als Verweis.

Als **Parameter** besteht eine Familie aus ihrer Anzahl (`count`), jeder Auswahl und
jeder Ja/Nein-Option: `device_family` listet sie mit ihren Werten und Vorgaben,
`set_device_variant` nimmt sie als `values` (`{"count": 2, "usb": true}`); ein neues
Gerät übernimmt die Vorgaben. Die Bibliothek des Benutzers hält je Familie und je
Symbol eine lesbare JSON-Datei (`library/families/<key>.json`,
`library/symbols/<key>.json`, ihre Reihenfolge in `library/index.json`); eine
Bibliothek einer früheren Version wird beim ersten Start übernommen, und ihre
gespeicherten Varianten von Anzahlen werden zur Anzahl. Jedes gezeichnete Element eines
Symbols hat einen Namen (`e1`, `e2`, …): was eine Option ausblendet oder ändert, verweist
über diesen Namen darauf und bleibt richtig, wenn Elemente umsortiert oder gelöscht
werden.

**Eine Familie bearbeiten.** Der Bereich *Struktur* links listet in 3D die Körper des
Modells und in einer Zeichnung alle ihre Elemente, gruppiert danach, wann sie gezeichnet
werden (*Immer (gemeinsame Grafik)*, jeder Wert, *Anzahl > 1*; eine je Stück einmal
gezeichnete Ebene ist mit *je Stück* markiert). Darunter zeigt der Bereich *Eigenschaften*, eine eigene angedockte Registerkarte (die Linie dazwischen lässt sich ziehen), die Einstellungen des Gewählten: eines Körpers, eines
Elements, sonst des bearbeiteten Werts und des Symbols. Dort bekommt ein Element seine
*Bedingung*: immer, ab einer Stückzahl oder mit einem Wert; es kommt in diese Ebene.
*Parameter* rechts enthält nur noch die Parameter: jeder Ordner ist zuerst zu und zeigt
das 3D-Modell, das Installationsplan- und das Schaltplansymbol seiner Vorgabe. Die
Vorgabe einer Auswahl ist ihr unterster Wert (*höchstens einer*: oder keiner): die Werte
bauen von unten nach oben aufeinander auf. *Parameter löschen* löscht den Parameter des
gewählten Werts; ein einzelner Wert wird per Rechtsklick darauf gelöscht (*Wert
löschen*). Der Ordner der Anzahl hat den Versatz jedes weiteren Stücks je Zeichnung mit
dem Menü *Ebenen je Stück*, das die je Stück einmal gezeichneten Ebenen ankreuzt.
Die Zeichenfläche bearbeitet, die Vorschau zeigt das Ergebnis. Die Zeichenfläche zeigt die Elemente der bearbeiteten Ebene oder des bearbeiteten Werts in ihren Farben und mit *Kontext zeigen* (das Auge unter den Symbolen unten rechts an der Zeichenfläche) grau und gelb gestreift und nicht wählbar den Rest der Grundkonfiguration (was je Stück wiederholt wird, grau und türkis quer gestreift); die Körper und Elemente, die der bearbeitete Wert ändert (herausgerückt, gewachsen, gefärbt, geänderte Elemente anderer Ebenen), sind grau und violett schraffiert und wählbar; jedes Element einer Ebene ist bei jeder Anzahl zu sehen, die Variablen mit den angezeigten Werten ersetzt (mit *Variablen ersetzen*; das Feld des Textes behält `{count}`), keine Kopien. In 3D zeigt sie die Körper ebenso, die weiteren Stücke eines wiederholten Körpers blass (ein Klick auf eines wählt den Körper; ein Klick trifft, was zu sehen ist, auch wo ein Körper eines anderen Werts ihn ausschneidet), und mit *Montage zeigen* die Wand oder die Hutschiene, immer durchscheinend; die Werkzeuge *Auswählen*, *Verschieben* (M, die Pfeile des gewählten Körpers; zurück mit V oder Esc) und *Nullpunkt wählen* stehen in der Menübandgruppe *Werkzeug*. *Vorschau* zeigt das Gerät, wie es eingefügt wird, die Grundkonfiguration mit dem bearbeiteten Wert: sein 3D-Modell in den oberen zwei Dritteln, beide Zeichnungen nebeneinander im unteren Drittel, auch wenn der Bereich verkleinert wird. Sie schwebt oder wird über das Menü ihres Reiters links oder rechts angedockt und dort auch geschlossen; ihre Symbole schalten *Vererbung kennzeichnen* (Übernommenes grau und gelb gestreift, vom Wert Geändertes grau und violett schraffiert; dieselben Muster in den Bildern der Karten und auf der Zeichenfläche), *Wiederholte kennzeichnen* (grau und türkis quer gestreift), *Variablen ersetzen*, *Montage zeigen* und *Mit der Ansicht drehen*, *Stück* legt die Stückzahl nur der Vorschau fest, das Menü *Werte* zeigt eine beliebige Kombination von Werten (*Alle Werte*: jedes Ja/Nein und der oberste Wert jeder Auswahl; eine Auswahl von genau einem als Auswahl, von höchstens einem mit *Keine*, ein Ja/Nein mit Häkchen; *Wie die Zeichenfläche* kehrt zur Grundkonfiguration zurück), und die Legende erscheint nur, solange eine Färbung an ist. Ihr kleiner Ansichtswürfel wird wie der große angeklickt. Die Bilder der Karten in *Parameter* sind fest: die Grundkonfiguration mit nur diesem Wert; ein Klick auf eine Karte bearbeitet den Wert. *Eigenschaften* zeigt das gewählte Element, sonst die bearbeitete Ebene mit ihren Zeichnungen, sonst einen Hinweis; die Einstellungen der Symbole einer Familie stehen in ihrer Übersicht. Der Strich mit der Zahl der eingebauten Steckdosen ist eine eigene Ebene (*Anzahl > 1 (Zahlmarke)*), die nicht mitwiederholt wird, wenn *Anzahl > 1* je Stück wiederholt wird. Ein ganzer Parameter wird mit den Pfeilen seines Kopfs oder an seinem Griff aus sechs Punkten gezogen verschoben; die Einstellungen eines Werts, einer Variante oder der gemeinsamen Grafik stehen im Menü eines Rechtsklicks auf ihre Karte; Art und Standard eines Parameters stehen unter seinem Namen; die Bilder aller Karten beginnen an derselben Stelle. Der Schritt `piece` eines je Stück wiederholten Elements, in einer Zeichnung wie im 3D-Modell, setzt jedes weitere Stück um die Breite eines Stücks weiter statt um einen eigenen Schritt; einen eigenen Schalter dafür gibt es nicht. Der Kopf eines Ordners ist grau wie die Werte, seine Werte lassen sich nur innerhalb des Ordners nach oben und unten verschieben, und eine Auswahl wird nicht zu Werten, die jeder ja oder nein sind. Die Farbe, die ein Wert einem Körper gibt (grau bei IP55), wird in den Eigenschaften des Körpers gesetzt, während der Wert bearbeitet wird (*Farbe mit …*), und steht dort unter *Durch Werte geändert*. Eine Basisfamilie, die nicht platziert wird, zeigt in ihren Bildern keine Zeichnungen; *Parameter* sagt, dass die auf ihr aufbauenden Familien ihre Parameter und Körper übernehmen. Ein in der 3D-Ansicht oder der Zeichnung gewählter Körper oder ein Element wird in der Liste von *Struktur* gezeigt. Die Felder einer Größe, einer Lage und eines Schritts heißen x, y und z; die Namen der Anschlusspunkte stehen in der Textfarbe. Das Installationsplansymbol liegt mit seinem Nullpunkt an der Wand, die Oberseite zur Wand, auf der Zeichenfläche als schraffierte Linie *Wand* gezeigt; die gestrichelten Leitungen des Plans setzen an seinem ersten Anschlusspunkt an. Eine ältere Zeichnung steht 4 mm von der Wand ab, bis *Nullpunkt an die Wand* in der Übersicht sie dorthin verschiebt; *Nullpunkt verschieben um* verschiebt ihn weiter (`draw_family` mit `zero`). Mit *Kontext zeigen* zeigt die Zeichenfläche auch die Ebenen der Anzahl, die die Grundkonfiguration weglässt, jede mit der Anzahl, ab der sie gezeichnet wird; ein Klick auf ein solches Element bearbeitet seine Ebene (*Anzahl > 1*) und wählt es. Ein Doppelklick auf ein schraffiertes Element der Zeichenfläche ändert es im bearbeiteten Wert. Die Seite der Familie legt nur fest, wie viele Anschlüsse es gibt, ihre Namen und Bedingungen; jeder bekommt seinen Punkt von selbst, im Schaltplansymbol über der linken oberen Ecke und am 3D-Modell oben links auf der Vorderseite. Die Punkte stehen in *Struktur* (*Anschlusspunkte*), werden dort oder mit einem Klick auf ihren Ring in 3D gewählt und mit ihren Pfeilen bzw. durch Ziehen in der Zeichnung verschoben; gelöscht werden sie nicht, *Zurück an den Platz von selbst* in *Eigenschaften* setzt einen zurück. Nur *Entf* löscht, nicht die Rücktaste. Ein Körper, der angelegt wird, während ein Wert bearbeitet wird, gehört nur zu diesem Wert. Jede Einstellung eines Körpers kann von Werten abhängen: *Durch Werte geändert* in seinen Eigenschaften listet die Änderungen (Farbe, Lage, Größe) je unter ihrer Bedingung, *Änderung durch einen Wert hinzufügen* fügt eine hinzu, vorbelegt mit dem bearbeiteten Wert; ein übernommener Körper zeigt alle Einstellungen unter *Alle Einstellungen des Körpers*. *Wiederholen* kennt auch *Nach den Stücken* (um die Anzahl weitergerückt, das Überspannungsschutzmodul). Während ein Textfeld der Zeichnung oder ein Feld eines Ausdrucks bearbeitet wird, werden die Variablen (`{count}`, die Parameter) in einer Liste darunter angeboten, die das getippte Wort enthalten; ein Klick setzt eine ein. Übernommenes ist als übernommen markiert (gelb), auch wenn es je Stück wiederholt wird; Türkis markiert nur die Kopien in der Vorschau. Eine Kopie, deren Körper alle gelöscht sind, hat ein leeres Modell; die Wand um ein Modell ist so groß wie das Modell. In 3D zählen die Lagen der Körper vom Nullpunkt,
dessen Achsen mit dem Modell gezeigt werden, solange *Nullpunkt wählen* an ist, von seinen Körpern verdeckt; die Ansicht wird mit der mittleren Maustaste verschoben und am Mauszeiger gezoomt; ein gewählter Körper hat Pfeile entlang
x, y und z, die ihn beim Ziehen verschieben und an den Punkten der anderen Körper
einrasten, und *Nullpunkt wählen* rastet an Ecken und den Mitten von Kanten und Flächen
ein. Maße sind nie unter null, der Schritt eines Körpers kann seine eigene Breite, Höhe
oder Tiefe sein, *Herausgerückt um* rückt ihn aus der Wand (vor ein Aufputzgehäuse),
Bedingungen und Zahlen werden schon beim Eingeben geprüft (das Menü *+* listet die
Werte mit ihrem Parameter), und die Unterputz- oder Aufputzdose ist ein Körper des
Geräts wie jeder andere: Sie kann gezeichnet oder weggelassen werden, und allein der
Nullpunkt bestimmt, wie das Gerät in der Wand liegt (die Vorderansicht lässt weg, was
hinter der Wandoberfläche liegt). Typ E zeigt seinen Erdstift und Typ F seine
Schutzkontaktbügel, in 3D und in der Bibliothek.

**Farben (eine Regel).** Was der Ebene selbst gehört, wird normal gezeichnet; was sie unverändert aus der Grundform, der Variante, auf der sie aufbaut, oder der Basisfamilie übernimmt, ist blau (*übernommen*), und die Legende liest dieselbe Tabelle wie die Zeichnung. In der Grundform ist nichts übernommen: was die angezeigten Werte hinzufügen oder ändern, ist grün. Grün ist, was gegenüber dem Geerbten geändert ist: was der bearbeitete Wert oder die bearbeitete Variante ändert (über ihre Ebene, eine Bedingung, ihre Gruppe oder eine Regel gleichermaßen; in der Grundform, was die angezeigten Werte ändern, etwa der mit der Anzahl wachsende Rahmen) und was eine Familie, die auf einer anderen aufbaut, an ihrer Basis geändert hat; *Struktur* markiert ein solches Element oder einen solchen Körper (*in dieser Familie geändert*). Die Karte eines Werts zählt alles, was der Wert hinzufügt, ändert oder ausblendet. Die Zeile über der Zeichenfläche sagt *Von der Option ausgeblendet: n*, *In Variante X ausgeblendet: n* oder *In dieser Familie ausgeblendet: n*. Löschen folgt auf jedem Weg einer Regel (Entf, Menü, *Struktur*, in jeder Stufe, 2D und 3D): in der Grundform, oder was nur im bearbeiteten Wert oder in der bearbeiteten Variante existiert, wird gelöscht; alles andere wird dort nur ausgeblendet (in Experte durch *Sichtbar: Nein*), mit einer Meldung, die *Rückgängig*, *Ganz löschen* und *Entscheidung merken* bietet. Grau (dunkle Flächen, helle Linien und Kanten) gibt es nur zweimal: für die weiteren Stücke dessen, was je Stück wiederholt wird (ab dem zweiten Stück, gestrichelt, auch die Linien der Schalter), und mit *Unsichtbare blass zeigen* für das, was nicht zur gezeigten Variante gehört oder in ihr ausgeblendet ist. Das erste Stück eines Anschlusses je Stück (L1) gehört wie N und PE zur Grundform. Die Regel gilt gleich auf der Zeichenfläche in 2D und 3D, in den Bildern der Karten, in *Weitere Ansichten* und in der Legende, in jeder Stufe; *Änderungen markieren*, *Geerbtes markieren* und *Wiederholte kennzeichnen* schalten das Grün, das Blau und das Grau der weiteren Stücke.

**Ergebnis, Anzeige und weitere Stücke.** *Ergebnis* (ein Symbol unten rechts an der Zeichenfläche) zeigt nur, was das Gerät mit den angezeigten Werten hat, so wie es ist: Kontext an, keine Färbung, nichts blass; ausgeschaltet stehen die Schalter wie vorher. *Anzeige folgt der Bearbeitung* ist vorgegeben an: der bearbeitete Wert oder die bearbeitete Variante wird immer angezeigt. Ausgeschaltet behält die Zeichenfläche die unter *Angezeigte Werte* gewählten Werte, während etwas anderes bearbeitet wird, und ein Hinweis darüber sagt es, mit *Wieder der Bearbeitung folgen*. Das Ziehen eines weiteren Stücks (2D oder 3D) ändert den Schritt dessen, was es wiederholt: Stück n liegt n − 1 Schritte weiter, also ändert sich der Schritt um den Zug geteilt durch n − 1. Eine Variante, die auf einer anderen aufbaut, sagt es an ihrer Karte und in ihren Einstellungen (*baut auf … auf*); eingestellt wird es unter *Vererbt von*. Wird in einer Familie, die auf einer anderen aufbaut, ein Körper der Basisfamilie gelöscht, wird er nur in dieser Familie ausgeblendet; die 3D-Zeichenfläche sagt es, und *Was diese Familie anders macht als die Basis* führt jeden ausgeblendeten Körper mit einem Pfeil auf, der ihn wieder zeigt. Die Zeichnungen übernehmen ebenso Element für Element: eine neue Variante beginnt nur auf der Grundform (auch wenn die Zeichnung erst angelegt wird), und *Vererbt von* ist der einzige Weg, sie auf einer anderen aufzubauen. Wird ein übernommenes Element gelöscht, während eine Variante oder ein Wert bearbeitet wird, wird es dort ausgeblendet (eine Meldung bietet *Ganz löschen* und *Entscheidung merken*); in einer Familie, die auf einer anderen aufbaut, nur in dieser Familie, die Zeichenfläche sagt es, die Übersicht führt es mit seinem Pfeil auf (`show_family_element`, `remove_family_element` mit `on` `schematic` oder `plan`), und die Änderung eines Elements macht nur dieses zum eigenen der Familie (grün); der Zähler *n ausgeblendet* zählt diese mit. Eine Zeichnung, die eine frühere Version ganz gespeichert hat, übernimmt von da an Element für Element. Die Schalter der Anzeige sind kleine Symbole unten rechts an der Zeichenfläche, in 2D und 3D gleich, nicht im Menüband: *Kontext zeigen*, *Montage zeigen*, *Lage ohne die Regeln* (wo eine Regel ein Element bei den angezeigten Werten verschiebt oder in der Größe ändert, ist seine Lage ohne die Regel gestrichelt), *Ergebnis*, *Anzeige folgt der Bearbeitung* und *Weitere Ansichten*; die Färbungen schaltet man an ihrer Zeile der Legende (das Auge davor; eine ausgeschaltete Färbung behält ihre Zeile). Ein Element, das eine Regel bei den angezeigten Werten verschiebt oder in der Größe ändert, wird dort gezeichnet und gewählt, wo die Regel es hinsetzt; seine eigene Lage, die seine Felder und Griffe bearbeiten, ist gestrichelt, solange es gewählt ist. Ein gedrehter Text wird entlang seiner Buchstaben gerahmt. Der Nullpunkt einer Zeichnung ist dort markiert, wo seine Regeln ihn hinsetzen. Wo Fenster möglich sind (nicht im Browser), öffnet sich der Symboleditor in einem eigenen Fenster; Schließen des Fensters schließt den Editor. Mit dem Schloss gekoppelt folgt das 3D-Bild der *Weiteren Ansichten* der Blickrichtung der 3D-Ansicht, nicht ihrem Zoom: jedes Bild passt für sich ein. Die Zeile unter der Zeichenfläche nennt Werkzeug, was bearbeitet wird, und den nächsten Schritt; Maus und Tasten stehen in der Hilfe (*Tasten*), wie die dauernden Erklärungen der Bereiche. Der Wechsel von Experte nach unten zeigt als Bild, wie viele Regeln wieder Ebenen-Karten werden und wie viele Regeln bleiben, nur lesbar mit Schloss, jede Regel in den Farben der Übersicht.

**Stufen, Bedingungen und Stückzahl.** Der Symboleditor hat drei Stufen, oben rechts im Menüband umgeschaltet: *Einfach* (nur die Grundform, ohne Parameter), *Erweitert* (Vorgabe: ein Wert eines Parameters ist eine Ebene, die Elemente zeigt, verbirgt, ergänzt und ändert) und *Experte* (eine eigene Bedingung an jedem Körper, Element und Anschluss, `a|b`, `!a`, `count>1` und Konstanten; was Erweitert nicht ausdrücken kann, wird dort schreibgeschützt gezeigt). Eine Familie öffnet in der Stufe, die sie braucht. Während ein Wert bearbeitet wird, sagt ein violetter Balken über der Zeichenfläche *Ebene: IP55 · Neue Elemente und Änderungen gelten nur bei IP55*, und ein violetter Rahmen umgibt die Zeichenfläche; was andere Ebenen zeichnen, ist grau und blass, was der Wert ändert, grün, die weiteren Stücke grau gestrichelt. Die Stückzahl von–bis ist eine Eigenschaft der Familie oben in *Parameter* (`set_family_pieces`); ein Körper oder ein Element wiederholt sich *Einmal*, *Je Stück*, *Wächst mit* oder *Nach den Stücken*, gewählt in seinen Eigenschaften, die in der Reihenfolge der Abhängigkeit stehen (die Farbe nur bei einem hinzugefügten Körper). Der Schritt eines Körpers und eines Anschlusses ist eine Zahl oder, aus der Liste unter dem Feld jedes Teils gewählt, während es bearbeitet wird, ein Name: `piece` (ein Stück des Geräts) und bei einem Körper `width`, `height` oder `depth`; *Wie oft* bietet `count` und `count-1`, eine Bezeichnung oder ein Text `{n}`, die Nummer der Kopie; ein Anschluss wächst nicht mit. Eine unterhalb ihrer Stufe nur angezeigte Formel (*berechnet*) hat den Link *In Erweitert bearbeiten* oder *In Experte bearbeiten*, der mit dem gewählten Element dorthin wechselt. Ein Anschluss hat Potential, Richtung, Spannung und Querschnitt, von der Basisfamilie übernommen, bis sie gesetzt werden (*eigener Wert*, zurück mit dem Pfeil) (`set_family_connection`); auf einer Hutschiene liegen die Eingänge oben und die Ausgänge unten. Ein Nullpunkt kann nur für einen Wert gelten (`set_family_zero`), Körper und Elemente können Gruppen mit einer Bedingung bilden (`set_family_group`), und `set_family_element` nimmt `when`, `repeat`, `offset` und `group`. Die Werkzeuge *Auswählen* (V), *Verschieben* (M), *Nullpunkt* (O) und *Anschluss* (C) stehen in den Registerkarten *2D* und *3D* an derselben Stelle; Anschlüsse sind in 2D und 3D ein roter Ring mit ihrem Namen, und *Perspektive* oder *Orthogonal* schalten die 3D-Ansicht um, die ihren Platz behält, während sich die Werte ändern.

**Dialoge, Meldungen und Prüfungen.** *Neu* fragt im Dialog *Neu in der Bibliothek* den Namen der Familie und worauf sie aufbaut, auf nichts oder auf eine Familie der Bibliothek, deren Parameter, Elemente und Zeichnungen sie erbt. *Neuer Parameter* fragt Art, Namen, Werte (*+ Wert*) und Vorgabe auf einmal (`add_family_parameter` mit `values`, `keys` und `default`). Nachdem ein Element auf eine andere Ebene gelegt oder ein Wert, eine Variante, ein Parameter oder eine Familie gelöscht oder verschoben wurde, bietet eine kurze Meldung unten rechts *Rückgängig* an. Beim ersten Mal, wenn Ebenen, die Stückzahl oder die Bedingungen erscheinen, sagt eine Karte mit dem ersten Satz ihrer Hilfe, was sie tun; *Verstanden* blendet sie dauerhaft aus, *Mehr in der Hilfe* öffnet das Thema. Die Prüfung *Gerätefamilien* (`device_families`) meldet eine Bedingung, die keinen Wert der Familie nennt, zwei Werte einer Auswahl, die zusammen verlangt werden und so nie gelten, einen Wert ohne Element und ohne Änderung, eine Auswahl von genau einem Wert ohne Vorgabe und einen Anschluss außerhalb des 3D-Modells; der Symboleditor listet sie unter der Struktur als *Probleme* oder *Hinweise*. Eine Familie für Wand oder Decke zeigt die Wand nur bei der Variante, die die Wand nennt. `set_family_connection` nimmt `at_with` (die Werte, mit denen der Punkt aus `at` gilt: der Punkt bewegt sich nur mit ihnen) und `terminals` (wie viele Leiter seine Klemme aufnimmt).

**Gruppen, Übersicht und Vererbung.** Ein Element, das sich ohne Bedingung je Stück wiederholt, bleibt in der Grundform: keine eigene Ebene, kein Moduswechsel. *Neue Gruppe* über der Liste der Körper (oder *Neue Gruppe* als Ebene eines Elements) legt eine Gruppe an, die beim bearbeiteten Wert sichtbar ist; ein Rechtsklick auf ihren Titel benennt sie um, legt fest, wann sie sichtbar ist, oder löscht sie, und ein Körper kommt in seinen Eigenschaften in eine Gruppe. Suche und die Filter *Alle*, *Mit dem Wert* (mit dem, was der Wert ausblendet, am Ende), *Mit Bedingung*, *Geerbt* und *Eigene* grenzen die Liste ein. Die Seite der Familie hat eine *Übersicht der Bedingungen* (jeder Körper bei der Grundform und jedem Wert: ✔, –, grün, wenn geändert) und, bei einer Familie auf einer anderen, *Was diese Familie anders macht als die Basis*, jedes mit einem Pfeil, der es zurücknimmt. Während ein Wert bearbeitet wird, setzt das Werkzeug *Nullpunkt* den Nullpunkt nur dieses Werts (Aufputz ein anderer als Unterputz), *Zurücksetzen* gibt ihm wieder den der Grundform. Die Hilfe des Editors (*Hilfe* im Menüband oder das *?* neben der Stufe, bei *Parameter* und *Struktur*) hat zu jedem davon ein Thema mit Bild.

**Eingebaute Familien, Nullpunkt je Wert und gemeinsame Gruppen.** Die Zeichnungen der eingebauten Gerätefamilien sind Zeichnungen des Symboleditors (Element für Element mit seinen Operationen neu gezeichnet); ein Gerät einer eingebauten Familie wird mit ihnen gezeichnet, und das Bearbeiten einer Familie beginnt mit ihnen. Der Installationsschalter behält seine sieben Varianten. Mit dem Werkzeug *Nullpunkt* über der Ebene eines Werts bekommt der Wert auch in der Zeichnung einen eigenen Nullpunkt (Aufputz ein anderer als Unterputz), markiert durch einen Ring und mit *Zurücksetzen* zurückgenommen; `draw_family` setzt ihn mit `layer_zero`. In *Experte* zeigt das Feld *Sichtbar wenn* die Werte mit ihren Namen (ein Klick nimmt einen heraus, *+* fügt einen hinzu, *Schlüssel* schreibt die Bedingung mit den Schlüsseln). Der Schritt eines je Stück wiederholten Elements nimmt den Namen `piece` aus der Liste unter seinem Feld. Der Schritt eines Anschlusses gilt für das 3D-Modell und die Zeichnungen getrennt; seine Zeile sagt, wofür er gilt, und zeigt den anderen. Die Achsen eines Felds für Position, Größe oder Schritt gehen in einem schmalen Bereich in der nächsten Zeile weiter. In 3D liegt das Raster hinter dem Modell, seine Linien durch den Nullpunkt; die blass gezeichneten weiteren Stücke behalten ihre Kontur. Die Hilfe hat eine Suche und listet jede Taste aus den Tabellen der Befehle, der Werkzeuge und der weiteren Tasten; ihr Fenster behält wie jedes Fenster des Editors Platz und Größe und rollt seinen Inhalt. In der Struktur stehen Suche und Filter über einer Linie, die Knöpfe *Alle Gruppen aufklappen*, *Alle Gruppen zuklappen* und *Neue Gruppe* darunter; eine in die untere Hälfte einer anderen Zeile gezogene Zeile kommt unter sie. Eine Gruppe, die in 3D oder in einer Zeichnung angelegt, umbenannt oder mit einer anderen Bedingung versehen wird, ist es auch in den anderen (*Neue Gruppe*, gefunden über ihren Namen). Die eingebauten Familien sind allein mit den Befehlen des Plugins angelegt, so wie ein Mensch sie zeichnet: wenige benannte Körper in Gruppen, die Steckdose Typ E baut auf Typ F auf, jede Familie hat ein 3D-Modell. `add_family_variant` legt eine Variante mit Schlüssel und Artikel an, `set_family_variant` setzt auch den Artikel, `set_family_preset` nimmt den Schlüssel der Vorgabe und `draw_family` zeichnet einen Bogen durch drei Punkte (`{"Arc": {"a", "m", "b"}}`) wie das Bogenwerkzeug; ein Parameter, der mit Namen angelegt wird, bekommt seinen Schlüssel aus dem Namen. Der Schritt eines Anschlusses in einer Zeichnung nimmt auch `piece`. Die Hilfe listet jede Variable auf ihren Seiten *Bedingungen* und *Anzahl und Wiederholen*.

**Erweitert und Experte, Werte und ihre Markierungen.** In *Erweitert* sind die Werte Ebenen rechts: was beim Bearbeiten eines Werts gezeichnet, verschoben oder geändert wird, gilt mit diesem Wert, und *Entf* blendet ein Element oder einen Körper der Grundform bei dem Wert aus (die Meldung *Element bei IP55 ausgeblendet* bietet *Rückgängig*). In *Experte* gibt es rechts keine Ebenen, nur *Parameter* und die *Übersicht der Bedingungen*: eine Bedingung wird in *Sichtbar wenn* und mit *bei …* neben Farbe, Ort und Größe gesetzt (eine Änderung dieses Felds unter dem Wert). Die Grundform ist überall die unterste Karte; das Feld *Gilt in* und das Auge entfallen. Ein Klick auf ein graues Element einer anderen Ebene beim Bearbeiten eines Werts oder einer Variante wählt es dort nur aus (auch ein Klick darauf in *Struktur*: die Zeile bleibt); die erste Bearbeitung – ein Feld seiner Eigenschaften, Ziehen oder ein Doppelklick – macht es zu einer Änderung dieses Werts oder dieser Variante: es wird dann wie ein eigenes verschoben und bearbeitet, und seine Eigenschaften bieten *Änderung entfernen* und *Bei IP55 ausblenden*. *Struktur* markiert ein Element der Grundform, das ein Wert ändert, mit dem Namen des Werts und eines, das er ausblendet, mit *ausgeblendet: IP55*. Ein Rechtsklick auf einen Körper in der 3D-Ansicht öffnet dasselbe Menü wie in *Struktur*; die Menüs der Zeichenfläche und der *Struktur* nennen das Element und beginnen mit denselben Knöpfen (duplizieren, löschen, drehen, spiegeln, *In den Vordergrund* (Strg+Pos1) und *In den Hintergrund* (Strg+Ende) ganz nach vorn bzw. hinten im Stapel, *Nach oben* und *Nach unten* um einen Platz). Ein Körper, der abzieht, ist auf der Zeichenfläche stark durchsichtig in Rot mit gestrichelten Kanten gezeichnet. Die Übersicht der Bedingungen sagt, was ein Wert an einem Körper ändert (Farbe, Ort, Größe). Eine Bedingung mit zwei Werten eines Parameters ist nie wahr: *Experte* sagt das und bietet *Einer von beiden* (a oder b); die Karte eines Werts, der nichts zeichnet, ändert oder ausblendet, sagt, dass er noch ohne Wirkung ist. Die Größe eines Stücks kommt nur aus der Grundform.

**Regeln, weitere Ansichten, Probleme und Fensterrahmen.** In *Experte* hat jede Einstellung eines Körpers, Elements oder Anschlusses rechts *wenn*; ein Klick öffnet das Fenster ihrer Regeln. In *Erweitert* öffnet dasselbe *wenn* dasselbe Fenster für Regeln mit einer Bedingung (ein Wert eines Parameters); eine Regel, die mehr sagt, ist dort nur lesbar. Die Marke der Regeln einer Einstellung ist ein gelbes Kästchen mit ihrer Zahl, in den Eigenschaften und in *Struktur*. Eine Regel sagt: solange ihre Bedingung zutrifft, hat die Einstellung ihren Wert. Eine Bedingung wird zusammengeklickt oder als Text geschrieben (`&&`, `||`, `!`, Klammern, `==`, `!=`, `<`, `<=`, `>`, `>=`, die Namen der Parameter und Variablen wie `count`, `width`, `height`, `depth` und `piece`). Unten steht der Grundwert (*sonst*); von den zutreffenden Regeln gilt die genaueste (die mehr Parameter einschränkt), von zwei gleich genauen die obere, und der Griff ändert die Reihenfolge. Eine Regel, die nie zutrifft oder nie wirkt, weil eine genauere immer mit ihr gilt, ist markiert, und die *Übersicht der Regeln* (*Hilfe › Regeln*) listet alle Regeln der Familie als Tabelle (eine Spalte je Wert eines Parameters, ein von einer Regel gesetzter Wert in ihrer Farbe; ein Klick auf eine Zeile führt zu ihrer Einstellung) mit diesen Hinweisen. *Ebenen in Regeln umwandeln* macht aus den Ebenen von Erweitert Regeln; in Erweitert ist, was nur Experte ausdrücken kann, schreibgeschützt. Ein Anschlusspunkt des Installationssymbols (*Leitungsansatz*) kann wie jeder Anschluss Regeln haben, der Nullpunkt einer Zeichnung wie der Nullpunkt des Modells. *Parameter* hat die Liste *Angezeigte Werte* mit Suchfeld: sie wählt die Werte, die Zeichenfläche und Vorschau zeigen, und ändert nichts an der Familie; *Weitere Ansichten* listet nur die Ansichten, die noch nicht gezeigt werden. Der Reiter *Probleme ({})* und die Hinweise auf der Zeichenfläche nennen, was eine Familie daran hindert, festgelegt zu sein (nicht lesbare Regeln, Bedingungen ohne Wert, ein Anschluss außerhalb des 3D-Modells) und was nur ein Hinweis ist (ein Wert ohne Wirkung). Jedes Fenster des Editors hat denselben Rahmen: Schließen mit noch nicht übernommenen Eingaben fragt *Übernehmen*, *Verwerfen* oder *Weiter bearbeiten* (Enter übernimmt, Esc bearbeitet weiter). In der Zeichnung, in 2D und in 3D, legen ein *Schritt (mm)* und das Raster fest, wie weit ein Klick oder die Pfeiltasten das Gewählte verschieben (Umschalt: zehn Schritte; Anschlusspunkte bleiben im 4-mm-Raster), und *Am Raster fangen* im Rastermenü einer Zeichnung schaltet das Fangen aus und ein; das Werkzeug *Nullpunkt* (O) arbeitet in beiden gleich. Befehle: `set_family_rule` (eine Regel an `body`, `connection`, `group`, `zero`, `line_stub` oder einem Element einer Zeichnung, `which` `zero` ihr Nullpunkt), `family_rules`, `check_family_expression`, `set_family_level` und `family_problems`, das auflistet, was Editor und Projektprüfung zeigen; `make_family_rules` (*Ebenen in Regeln umwandeln*), `leave_out_family_drawing` (eine Zeichnung oder das 3D-Modell weggelassen) und `take_builtin_family` (zurück zur eingebauten Familie, oder mit `keep` die eigene Fassung behalten). Das Zeichen der Regeln ist ein kleines Verzweigungszeichen neben jedem Feld (in Erweitert und Experte, in 2D und 3D): gefüllt mit der Zahl seiner Regeln, wenn das Feld welche hat; ein Klick legt eine Regel für genau diese Einstellung an oder zeigt ihre Regeln; Einstellungen ohne eigenes Feld stehen unter *Hängt von den Parametern ab*. Die Eigenschaften eines Elements oder Körpers nennen unter *Ausgeblendet in*, in welchen Werten oder Varianten es ausgeblendet ist, jeweils mit einem Verweis dorthin und *Dort wieder zeigen*; ein solches Ausblenden erscheint nicht noch einmal als Bedingung. Die Schritte einer Bedingung im Fenster der Regeln werden mit Strg+Z rückgängig gemacht und mit Strg+Y wiederholt, danach die übernommenen Regeln, wie jede andere Änderung. Ein Element einer anderen Ebene, in 2D gewählt, wird in *Struktur* markiert, die dorthin rollt. Die Legende steht in 2D und 3D gleich in der Zeichenfläche unten links; ein Schalter der Anzeige, der dort nichts bewirken kann, wird nicht gezeigt, und *Variablen ersetzen* ist auch ein Schalter der Zeichenfläche, wo ein Text Variablen hat, dieselbe Einstellung wie in *Weitere Ansichten*. Die Griffe eines gedrehten Textes drehen sich mit; das Werkzeug *Nullpunkt* beendet beim Einschalten jede andere Wahl. Was hier gezeichnet und in einer anderen Variante oder einem anderen Wert ausgeblendet ist, ist auf der Zeichenfläche orange, in 2D und 3D gleich, mit einer Zeile der Legende, die es wie die anderen Farben schaltet; auch *Ergebnis* schaltet es aus. Die Auswahlen des Editors sind die Felder des einen Satzes: eine Auswahl aus einer Liste, mehrere Werte einer Liste (worauf ein Gerät montiert ist), eine Bedingung über mehrere Zeilen.

### Der Familieneditor in Bildern

![Der Symboleditor mit der Familie Steckdose in 3D: links Struktur, in der Mitte das Modell, rechts Parameter](../../images/symbol-editor-family.png)

1. Das **Menüband** hat die Gruppen der Familie (Speichern, Import, Export), die Ansicht der
   Familie (Übersicht, 2D, 3D), Bearbeiten und Hilfe; die Reiter *2D* und *3D* bringen die
   Werkzeuge der Ansicht.
2. **Struktur** listet die Körper oder Elemente der Ansicht, nach ihrer Bedingung gruppiert;
   **Eigenschaften** darunter zeigt die Einstellungen des Gewählten.
3. Die **Zeichenfläche** in der Mitte, darüber der Pfad der Familie.
4. **Parameter** zeigt für jeden Wert eine Karte mit ihren Bildern; ein Klick auf eine Karte
   bearbeitet diesen Wert.

![Ein Wert der Steckdose in Bearbeitung: über dem Modell die Ebene, ein mit dem Wert ausgeblendetes Element und der Knopf zum Wieder-Zeigen, unten die Legende](../../images/symbol-editor-value.png)

Während ein Wert bearbeitet wird, gehören neue Elemente und Änderungen nur ihm. Die Legende
unten auf der Zeichenfläche nennt die Farben: übernommen, vom Wert geändert, je Stück
wiederholt und vom Wert ausgeblendet; ein Klick auf eine Farbe schaltet sie aus. Die Zeile
über der Zeichnung sagt, was der Wert ausblendet, und bietet *Wieder zeigen*, in 2D wie in
3D. Eine Meldung nach dem Löschen steht über der Legende. *Strg+Z* in einem Feld nimmt die
ganze Eingabe des Felds zurück.

![Der NEOZED-Sicherungssockel D02 der Familie Schmelzsicherung in 3D: Sockel, Kragen, Schraubkappe und Kennmelder je Pol](../../images/symbol-editor-fuse.png)

Jede eingebaute Familie hat ein 3D-Modell ihres eigenen Geräts: die Schmelzsicherung ist ein
NEOZED-Sicherungssockel D02 mit einer Schraubkappe je Pol oder ein NH-Sicherungsunterteil NH00
bis NH3 (Unterteil, zwei Kontakte, Sicherungseinsatz und Griff), der Leitungsschutzschalter hat
seinen Hebel, der Fehlerstromschutzschalter seine Prüftaste. Ein Gerät mit mehreren Polen baut
einen Pol und wiederholt ihn nach der Polzahl, die seine Variante mitbringt (*Polzahl*), wie eine
Steckdose ihre Steckdoseneinsätze.
*Hilfe* im Menüband oder das *?* eines Bereichs öffnet die Hilfe des Editors mit einer Suche
über ihre Themen.

## Symboleditor und Bibliotheken

Neben den IEC-Symbolen gibt es NFPA- / JIC-Symbole
(40: Spulen, Zeitrelaisspulen, Kontakte, verzögert schließende und öffnende Kontakte,
Überlastkontakte, Hauptkontakte, Taster, Not-Halt, Wahl-, Fuß-, Grenz-, Schwimmer-, Druck-,
Temperatur-, Strömungs- und Näherungsschalter als Schließer und Öffner, Leistungsschalter,
Trennschalter, Schmelzsicherungen, Meldeleuchten,
Hupen, Magnetspulen, Steuertransformatoren, Motoren, Widerstände mit der Zickzacklinie und
Kondensatoren mit der gebogenen Platte), Fluidtechnik-Symbole (ISO 1219: Pumpen, Kompressor, Hydraulikmotor, einfach und
doppelt wirkende Zylinder, 3/2-, 4/2- und 5/2-Wegeventile, Rückschlag-, Druckbegrenzungs-,
Kugel- und Stromregelventile, Druckregler, Wartungseinheit, Filter, Speicher, Kühler,
Manometer, Behälter, Schalldämpfer), einpolige / Übersichtssymbole (Querverweise auf das
Betriebsmittel, nicht Teil
der Netzliste) und Black Boxes / SPS-Boxen. Nationale Sätze für China (GB), Russland und
die GUS (GOST) und Japan (JIS) tragen die Kennbuchstaben nach GB/T 7159 (`KM`, `KA`,
`QF`, `SB`, `HL` …), GOST 2.710 (`KM`, `KK`, `QF`, `SB`, `HL` …) und JIS C 0401
(`MC`, `MCCB`, `PBS`, `PL`, `THR` …), sodass platzierte Betriebsmittel als `-KM1`,
`-MCCB1` nummeriert werden; gezeichnet sind sie wie die IEC-Symbole, die GB/T 4728 und
JIS C 0617 übernehmen
(die ESKD-Proportionen der GOST-Zeichnungen werden nicht nachgebildet). Der Schweizer Satz
(CH) zeichnet die Klemme, die PE- und N-Klemme und die Klemme mit vier Anschlusspunkten
quadratisch statt rund; sie behalten den Kennbuchstaben `X` und verhalten sich in
Klemmenleisten, Nummerierung und Berichten wie die IEC-Klemmen. Eigene Symbole werden im Symboleditor gezeichnet
(Linien, Polylinien, Polygone, Bögen, Halbkreise, Rechtecke, Kreise, Texte, Kennzeichen- / Beschriftungsfelder, Anschlusspunkte im
4-mm-Raster, Funktion wie Hauptfunktion, Kontakt, Klemme, SPS-Punkt) oder von einem
mitgelieferten Symbol kopiert; sie werden im Projekt gespeichert und als
Bibliotheksdateien ausgetauscht.

Ein Symbol kann **Eingaben** haben: Parameter wie die Anzahl der Steckplätze oder USB, jeweils
mit einer Art (ja / nein, Zahl, Text), einer Vorgabe und den möglichen Werten. Im Symboleditor
bekommen Anschlusspunkte und Grafiken eine Bedingung darüber (`usb`, `outlets >= 2`): Sie sind
da, solange sie gilt, und eine Vorschau zeigt jede Kombination. Die Eigenschaften eines
platzierten Symbols zeigen seine Eingaben als Felder (Befehl `set_symbol_inputs`). Eine
Änderung behält Kennzeichen und Leitungen; eine, die einen Anschlusspunkt mit einer Leitung
entfernen würde, wird abgelehnt und nennt die Leitung. Das Installationssymbol *Steckdose, 1-
bis 4-fach* zeichnet so einfach bis vierfach mit und ohne USB und IP44. Die Prüfung *Eingaben
von Symbolen* listet Eingaben ohne Wert.

Die Liste der Normen des Projekts entscheidet, wie die mitgelieferten Symbole gezeichnet
werden (Befehl `set_standards`, mit `--kind symbol` auch nur für Symbole): mit `ch` vorn
wird jede Klemme quadratisch gezeichnet, mit `nfpa` erhalten Spulen, Kontakte, Taster,
Schalter, Leistungsschalter, Schmelzsicherungen, Leuchten, Ventile, Widerstände und Kondensatoren
ihre NFPA-Zeichnungen. Die
platzierten Symbole bleiben, wie sie sind, und ihre Anschlusspunkte verschieben sich nicht.
Ein Symbol, das die Liste nicht zeichnet, wird gezeichnet, wie IEC es zeichnet, und die
Prüfung *Elemente aus Normen weiter unten in der Liste* nennt es;
`pin_library_item --kind symbol` hält ein Symbol in einer anderen Norm. GB, GOST und JIS
zeichnen wie IEC; ihre Kennbuchstaben sind die Schemata von Kennbuchstaben GB/T 7159,
GOST 2.710 und JIS C 0401. Das Einfügezentrum bietet die alten Schlüssel der nationalen
Sätze und der NFPA-Symbole mit IEC-Gegenstück (`gb_coil_km`, `ch_term`, `nfpa_no`) nicht
mehr an: Seiten, die sie setzen, werden wie bisher gezeichnet, und `adopt_standard_keys`
schreibt sie auf die IEC-Schlüssel um und stellt ihre Norm nach vorn, solange das Projekt
nur einen Satz verwendet und nichts anders gezeichnet würde.

**US-Konventionen** sind in einem neuen Projekt aus, es ist metrisch. *Datei › Neu ›
Neues Projekt aus Vorlage* hat die Option *US: Zoll, NFPA-Symbole und Leitersprossen* (Befehl
`adopt_us_conventions`): Längen, Koordinaten und neue Bemaßungen werden in Zoll angegeben
(Projekteigenschaft *Maßeinheiten*), der Schaltschrankaufbau zeigt Zoll, die NFPA-Symbole kommen vor den anderen Normen, und
die Seiten ohne eigenen Rahmen erhalten den Rahmen *Tabloid Leiter (NFPA)* (11 x 17 in).
Seine Zeilen sind Sprossen, nach der Seite nummeriert, die linke Leiter hinab und dann die
rechte: Seite 20 hat die Sprossen 2001 bis 2030 und 2031 bis 2060, und Querverweise und
Gerätenummern nach Position nennen die Sprosse. Im Editor der Plotrahmen macht
*Leitersprossen* jeden Rahmen zu einem solchen, mit der ersten Sprosse (0 oder 1) und der
Wahl, ob die Nummern mit der Seite beginnen. Die Spaltenleiste und die Zeilenleiste haben je
ein eigenes Maß (*Spalten- / Zeilenleisten*; `strip` und `row_strip` von `set_frame`), sodass
die Sprossennummern Platz haben, ohne dass die Spaltenleiste hoch wird.

**Eine Leiter an beliebiger Stelle einer Seite** wird mit *Einfügen › Text › Leitersprossen*
platziert und braucht keinen Leiterrahmen. Sie ist ein Text, der an jeder ihrer Sprossen
steht, vom angeklickten Punkt abwärts, und wird als Ganzes ausgewählt, verschoben, kopiert
und gelöscht. Ihre Eigenschaften geben die erste Sprosse an (eine beliebige Nummer, sodass
eine zweite Leiter die erste fortsetzen kann), die Anzahl der Sprossen, ihren Abstand und ob
die Nummern mit der Seite beginnen; `{rung}` im Text ist die Nummer. Querverweise und
Gerätenummern nach Position nennen ein Symbol nach der Sprosse links von ihm: von den Leitern
links davon zählt die nächste, die auf seiner Höhe eine Sprosse hat, wobei jede Sprosse bis
zur Hälfte des Abstands zur nächsten reicht. Neben, über und unter allen Leitern gibt der
Plotrahmen den Ort an wie bisher. Mit Leitern von 10 Sprossen im Abstand von 20 mm am linken
Rand (ab 1) und in der Mitte (ab 11) der Seite 20 ist eine Spule rechts der mittleren Leiter
an deren dritter Sprosse `/2013`. Eine Leiter ist kein Betriebsmittel: sie hat kein
Kennzeichen und steht in keiner Betriebsmittelliste. Befehlszeile / MCP: `add_text` und
`update_text` mit `rungs` (wie viele; 0 macht daraus einen gewöhnlichen Text),
`rung_distance`, `first_rung` und `rungs_after_page`.

**Symbol bearbeiten** im Kontextmenü eines platzierten Symbols oder, für das ausgewählte,
unter *Stammdaten › Symbole* öffnet den Symboleditor mit seiner Definition: eine Änderung dort gilt für jede Platzierung des Symbols im
Projekt.
Ein eingebautes Symbol wird an einer Kopie geändert: **Symbol ins Projekt kopieren und bearbeiten** im Kontextmenü kopiert es in die
Symbole des Projekts, zeichnet die ausgewählten Symbole mit der Kopie und öffnet sie im Symboleditor
(`copy_symbol_to_project`); sie behalten die Funktionsdefinition des eingebauten Symbols, sodass Prüfungen, Auswertungen und
die Simulation sie wie zuvor behandeln. Für alle Platzierungen auf einmal listet der Symboleditor die eingebauten Symbole,
die die Seiten verwenden: **In das Projekt kopieren und alle N Platzierungen bearbeiten** zeichnet jede von ihnen mit einer
Kopie, ein Rückgängig-Schritt (`copy_symbol_for_all`); Platzierungen auf freigegebenen Seiten, auf Seiten, die ein anderer
Benutzer hält, und auf Seiten, die ein Arbeitsabschnitt behält, bleiben, wie sie sind; der Editor nennt vorher, wie viele ein Abschnitt behält.
**Importieren… › Zeichnung oder Bild (DXF, DWG, SVG, PNG, JPEG)…** importiert eine Zeichnung (DXF, DWG, SVG) oder ein Bild (PNG, JPEG): ein Dialog
fragt nach der Größe (Maßstab, Breite oder Höhe; die Proportionen bleiben) und ob daraus ein neues, nach der Datei
benanntes Symbol wird oder ob sie an das geöffnete angehängt wird. Ein Bild wird zu einem Bild von 40 mm Breite,
wenn nichts anderes gewählt ist, eine Zeichnung zu ihren Linien, Formen und Texten; die linke obere
Ecke ist der Einfügepunkt, die Anschlusspunkte werden danach darauf gesetzt. Der Befehl
`create_symbol_from_image` tut dasselbe (nicht für DWG) mit einer eigenen Größe und benannten
Anschlusspunkten (`pins` als `VIN:0,8;GND:40,8`, in mm von der linken oberen Ecke, y nach
unten, im 4-mm-Raster, jeder mit eigenem Namen und eigenem Punkt); er antwortet mit dem,
was dem Symbol noch fehlt. Die Formen einer Zeichnung behalten
ihre Farben, Linienbreiten und Linienarten. Eine Bilddatei darf bis zu
4 MiB groß sein.
**DXF:** *Exportieren… › Das ausgewählte Symbol als DXF-Zeichnung* schreibt das ganze
Symbol für andere CAD-Programme: Linien, Umrisse, Kreise, Füllungen und Texte mit ihren Farben und
Linienbreiten, einen dynamischen Text und jede Zeile eines Attributblocks als Text wie `<LABEL>`,
die Anschlusspunkte als Blöcke `OEC_PIN` mit Feldern und die Brücken als Linien der Ebene
`OEC_BRIDGE`; was kein Objekt einer Zeichnung aufnimmt, etwa Bedingungen, steht in verborgenen
Feldern. Bei einem Symbol mit PNG- oder JPEG-Bildern fragt ein Dialog, ob sie als Dateien neben der
Zeichnung geschrieben werden oder die Zeichnung eine Datei mit Platzhaltern ist. Der Dialog bietet
auch die **Rasterpunkte** um das Symbol an, um Anschlusspunkte im CAD-Programm auszurichten: Sie
liegen auf dem gesperrten Layer `OEC_GRID` und werden nie zurückgelesen. *Importieren…*
liest eine solche Zeichnung zurück, auch nach Änderungen in einem CAD-Programm, und die
Zeichnung jedes anderen Programms als Grafik eines neuen Symbols; enthält das geöffnete
Symbol Objekte, fragt der Editor, ob die Zeichnung daran angehängt wird. Eine Zeichnung
darf bis zu 20 MB und 50.000 Objekte haben.
**SVG:** *Exportieren… › Das ausgewählte Symbol als SVG-Zeichnung* schreibt das Symbol für Zeichenprogramme
und Webseiten, seine Bilder in der Datei. *Importieren… › Zeichnung oder Bild (DXF, DWG, SVG, PNG, JPEG)…* liest eine solche Zeichnung als ganzes
Symbol zurück, mit Anschlusspunkten und Einstellungen, auch wenn ein anderes Programm sie geändert hat. Die Texte
neben einem Anschlusspunkt sind seine Bezeichnung und seine Felder; wer sie ändert, ändert den Anschlusspunkt:
`DESIGNATION_SIDE` (`auto`, `left`, `right`, `above`, `below`), `CONTACT_DIRECTION` (`all` oder einige von
`up right down left`), `INTERNAL` (`yes`, `no`), `FLUID_PORT` (`none`, `supply`, `pressure`, `working`, `exhaust`,
`return`, `pilot`, `suction`, `leakage`, `measuring`, `passage`) und `WHEN` (seine Bedingung). Eine kopierte Gruppe
ist ein neuer Anschlusspunkt. Inkscape zeigt die Ebenen *Graphics*, *Bridges* und *Connection points*; eine Linie auf
*Bridges* von einem Anschlusspunkt zu einem anderen ist eine Brücke. Mit *Rasterpunkte* kommt das
Raster als gesperrte Ebene dazu, die nicht importiert wird.
Aus anderen Zeichnungen
kommen Verläufe als Umrisse; Transparenz, Filter und Masken werden nicht gelesen.
Ein ausgewähltes Element zeigt **Griffe** wie die Formen einer Seite: die Ecken und
Kantenmitten von Rechtecken, die Ecken von Bildern (das Seitenverhältnis bleibt), die
Enden und Eckpunkte von Linien und Polylinien, Enden und Mitte eines Bogens, vier Punkte eines Kreises für seinen
Radius. Sein runder **Drehgriff** dreht es in Schritten von 15° (1° mit gehaltener
Alt-Taste): Grafiken und Bilder um ihre Mitte, Texte, Felder und Attributblöcke um ihre
Position. Breite und Höhe von Rechtecken und Bildern und die Länge von Linien lassen sich
in seinen Eigenschaften eintippen.
Ein Rechteck, Polygon oder Kreis hat eine **Kontur** und eine **Füllung** mit je eigener Farbe; die
Kontur hat eine Linienbreite, kann gestrichelt sein und bei einer gefüllten Form entfallen. Solange ein
Zeichenwerkzeug gewählt ist, gelten die Eigenschaften für das, was es als Nächstes zeichnet; bei
mehreren ausgewählten Elementen zeigen sie, was alle haben, und eine Änderung gilt für alle.
Das Kontextmenü der Auswahl ändert ihren Platz in der Zeichenreihenfolge (**Reihenfolge**) und richtet sie
aus (**Ausrichten**, **Verteilen**); solange nichts ausgewählt ist, zeigt der Bereich die Eigenschaften des Symbols selbst.
Ein **Artikelbild** (Werkzeug *Artikelbild*, zwei Ecken seines Bereichs) hält den Platz
für das Produktbild eines Artikels des Betriebsmittels frei, wie ein Feld den eines
Textes: das Bild seines Hauptartikels, des Artikels an einer Position seiner
Artikelliste oder des Artikels der Funktion. Das Bild füllt so viel des Bereichs, wie
sein Seitenverhältnis zulässt, mittig und aufrecht, sodass ein Symbol auf einer
Übersichts-, Netzwerk- oder Busseite jeden Artikel zeigt; ein Artikel ohne Bild zeigt
das dafür gewählte Ersatzbild oder nichts. Es wird auf der Seite und in den PDF- und
SVG-Exporten gezeichnet (ein DXF-Export enthält seinen Rahmen) und folgt einem neuen
Bild des Artikels sofort.
Ein platziertes Symbol der Bibliothek (ein eigenes oder ein importiertes EPLAN-Symbol)
lässt sich größer oder kleiner zeichnen: **Maßstab** in seinen Eigenschaften (oder
`update_symbol` mit `scale`, 0,1 bis 10)
skaliert seine Grafik und seine Anschlusspunkte, während seine Texte ihre Größe behalten,
sodass importierte Symbole zur Zeichnung passen; die Leitungen an seinen Anschlusspunkten
folgen.
Ein platziertes Symbol lässt sich durch ein anderes Symbol der Bibliothek **ersetzen**:
**Symbol ersetzen…** im Kontextmenü der ausgewählten Symbole oder die Schaltfläche neben
dem Namen in ihren Eigenschaften öffnet eine Auswahl mit einer Vorschau jedes passenden
Symbols, die der gleichen Kategorie zuerst und, sofern nicht abgeschaltet, die mit gleich
vielen Anschlüssen und der gleichen Funktionskategorie (Kontakte für einen Kontakt);
Symbole mit mehr Anschlüssen und zurückgezogene werden nicht angeboten; eine Suche mit `*` und `?` grenzt sie ein, ein Doppelklick oder die
Eingabetaste ersetzt, alle ausgewählten Symbole in einem Rückgängig-Schritt
(`update_symbol` mit `symbol`, `list_symbol_replacements` listet die passenden Symbole). Sein
Betriebsmittelkennzeichen, seine Bezeichnung (SPS-Adresse, Klemmennummer), sein
Funktionstext, seine Anschlussbezeichnungen, die platzierten Eigenschaften und die
Artikel bleiben, und die Leitungen an seinen Anschlusspunkten folgen denen des neuen
Symbols in ihrer Reihenfolge. Ein Symbol der Bibliothek übernimmt den Maßstab des
alten, sofern sein Schlüssel keinen anderen angibt (`user:x@0.5`). Anschlusspunkte, die
das neue Symbol nicht hat, lassen ihre Leitungen offen; eine Funktionsdefinition, die
nicht zum neuen Symbol passt, wird entfernt. Potenziale, Unterbrechungsstellen,
Verbindungsknoten und Grafiken werden nur mit Symbolen ihrer eigenen Art getauscht, da
ihre Bezeichnung das Netz benennt; Geräteboxen und Symbole, deren eigenes
Bibliothekssymbol fehlt, werden nicht getauscht.
Ein Symbol, das nicht mehr verwendet werden soll, wird **zurückgezogen**: **Zurückgezogen: nicht mehr zum Platzieren
angeboten** in seinen Eigenschaften im Symboleditor (Befehl `retire_symbol_definition`, mit `retired` false wird es wieder
angeboten). Das Einfügezentrum, seine Favoriten und Symbol ersetzen lassen es weg, auch wenn genau sein Name gesucht wird;
der Symboleditor führt es weiterhin auf. Die Seiten, auf denen es platziert ist, bleiben, wie sie sind, und werden kopiert
und eingefügt; ein Befehl, der seinen Schlüssel nennt, platziert es, ebenso die Artikel und Makros, die es verwenden.
`list_symbols` nennt es nur bei der Suche nach genau seinem Schlüssel oder Namen, mit `retired`. Ein in der Stammbibliothek
zurückgezogenes Symbol ist mit dem nächsten Abgleich auch im Projekt zurückgezogen; eine Kopie davon (*Duplizieren*) ist es nicht.
**Löschen** im Symboleditor entfernt ein Symbol, das nicht platziert ist (Befehl `delete_symbol_definition`). Nennen Artikel
des Projekts es, in einer Funktion, als eigenes Symbol oder auf Installationsplänen, listet der Editor sie vorher auf und
fragt nach; der Befehl listet sie in seiner Antwort (`parts`). Die Artikel behalten den Schlüssel, und das eingebaute Symbol
der Art steht dafür. Ein neuer Name (`rename_symbol_definition`) ändert an den Artikeln nichts, denn sie nennen das Symbol
mit seinem Schlüssel.
**Alle N Symbole dieses Typs ersetzen** in dieser Auswahl ersetzt stattdessen alle
Platzierungen dieses Symboltyps im Projekt (ein Maßstab wird übergangen), jede
behält ihren Maßstab, in einem Rückgängig-Schritt (`replace_symbol_for_all`); Platzierungen auf freigegebenen
Seiten, auf Seiten, die von anderen Benutzern gesperrt sind, und auf Seiten, die ein Arbeitsabschnitt hält, bleiben
unverändert; die Auswahl nennt vorher, wie viele ein Abschnitt hält.
Ohne etwas auf den Seiten zu markieren, listet der Bereich **Symbole massenweise ersetzen**
(Menüband **Stammdaten**, Gruppe **Symbole**, oder **Ansicht › Fenster**) jedes im Projekt
platzierte Symbol mit der Anzahl seiner Platzierungen (`list_symbol_types`). Wird eines
gewählt, listet er seine Platzierungen nach Seiten mit ihren Betriebsmittelkennzeichen und
Funktionstexten, alle angehakt: **Keine**, **Alle**, **Nur aktuelle Seite** und das Kästchen
einer Seite ändern das, **Anzeigen** springt zu einer Platzierung. Die Symbole, die zu allen
passen, werden wie in der Auswahl angeboten, und **N Symbole ersetzen** zeichnet die
angehakten Platzierungen in einem Rückgängig-Schritt mit dem gewählten; Platzierungen auf
freigegebenen und generierten Seiten und auf von anderen Benutzern gesperrten Seiten werden
gezählt und bleiben unverändert.
**In anderer Darstellungsart platzieren** (Kontextmenü eines ausgewählten Symbols eines
Betriebsmittels oder das Menüband neben **Symbol ersetzen…**) zeichnet seine
Funktion ein weiteres Mal: Der nächste Klick auf eine Seite platziert das Einliniensymbol
eines Mehrliniensymbols (oder umgekehrt), auf einer Übersichtsseite das eigene Symbol der
Funktion. Das neue Symbol zeigt die Daten der Funktion (`place_function`); eine Ablehnung
(eine schon gezeichnete Art, eine Seite, die sie nicht zulässt) wird gezeigt.
Der Wert einer Zeile eines Attributblocks kann berechnet werden: Eine **Blockeigenschaft**
des Projekts hat ein Format. **Format…** (in der Zeile des Attributblocks, in der
**Eigenschaftsdatenbank** oder im Menüband) bearbeitet es als Text oder, auf der
Registerkarte **Elemente**, als Liste seiner Teile und Variablen: Jede Zeile hat ihr Feld,
eine Eigenschaftsauswahl für eine Eigenschaft und Knöpfe zum Verschieben und Löschen;
**Eigenschaft hinzufügen** fügt eine Eigenschaft als neuen Teil an, und **Hinzufügen** bietet
Texte, Funktionen, Bedingungen, einen **Trenntext** (in einem Join) und Variablen. Fehler und
die geschätzten Schritte erscheinen bei jeder Änderung; ein Speichern ist ein Rückgängig-Schritt.

Ein Format kann auch eine **Liste** definieren, etwa die E/A-Punkte einer Karte oder die Anschlusspunkte eines
Betriebsmittels: Es beginnt mit `each point in connection_points`, und jede weitere Zeile ist ein Teil eines Eintrags
(`name: point.name`). Jeder Eintrag hat dann eigene Texte (`user.points[2].name`). Das Eigenschaftsraster zeigt die Liste
in einer Zeile, die sich zu ihren Einträgen öffnet, und **Alle platzieren** unter **Eigenschaftsplatzierung** setzt alle Texte in Zeilen
neben das Symbol. Die Registerkarte **Galerie** der **Eigenschaftsdatenbank** hat vorgefertigte Formate, etwa eine
SPS-E/A-Tabelle, eine SPS-E/A-Liste oder die Verdrahtung eines Betriebsmittels, mit einer Vorschau; eines gehört erst
nach **Zum Projekt hinzufügen** zum Projekt.

Die Registerkarte **Eigenschaftsdefinitionen** zählt, wo jede Benutzereigenschaft verwendet wird, und filtert die Liste
nach verwendeten, unbenutzten oder veralteten. **Verwendung suchen** listet die Objekte mit einem Wert und die Formate,
Bibliothekselemente, Einstellungen und Revisionen, die die Eigenschaft nennen; **Anzeigen** geht zu einem Objekt auf
seiner Seite. **Unbenutzte entfernen** entfernt genau die Eigenschaften, die nichts verwendet, in einem
Rückgängig-Schritt; eine verwendete kann nicht gelöscht werden. Eine als **Veraltet** markierte Eigenschaft behält und
zeigt ihre Werte, wird aber nicht mehr zur neuen Verwendung angeboten.

Der Funktionstext enthält nur, was eingegeben wurde. **Automatischer Funktionstext** zeigt diesen Text und, wo keiner
eingegeben wurde, was ein Format ergibt; ohne Format ist es der Pfadfunktionstext der Spalte. **Format des automatischen
Funktionstexts** wird für das Projekt, in einer Funktionsdefinition oder für eine einzelne Funktion gesetzt. Mit
`connection_points.signal_target` folgt es dem Signal durch Klemmen, Stecker und Abbruchstellen, auch auf andere Seiten,
bis zum ersten Betriebsmittel, das es unterbricht: Ein SPS-Eingang zeigt dann den Text seines Sensors.
`enter_automatic_function_texts` trägt die Texte ein, wo keiner eingegeben ist, damit sie bei Änderungen der Schaltung
bleiben.

Auch der Symboleditor zeigt die Einträge einer Liste: Wählen Sie einen für eine Zeile eines Attributblocks, und
**Wiederholen** kopiert die ausgewählten Texte, Rahmen und Linien für die folgenden Einträge, wie unten für die
E/A-Punkte. **Position als Querverweis** ist der Ort einer Funktion so kurz wie ein Querverweis auf der Seite, die ihn
zeigt (`/4.2`).

Das Symbol einer SPS-Karte oder ihre Übersicht kann die E/A-Punkte des Betriebsmittels zeigen: **E/A-Punkt: Adresse
[n]**, **E/A-Punkt: Beschreibung [n]** und **E/A-Punkt: Position [n]** sind die Adresse, der Funktionstext und der
Querverweis des n-ten Punkts, nach Adresse sortiert. Sie folgen den Punkten, an denen die Werte geändert werden; eine
Nummer, zu der die Karte keinen Punkt hat, zeigt nichts. Ein Symbol mit allen Kanälen einer Karte zeigt stattdessen
die Adresse und den Kommentar seines n-ten Kanals, ohne Position. Die Position ist ein Link zum Punkt: Strg + Klick im
Editor, ein Klick im PDF. **Texte eines E/A-Punkts hinzufügen** (Kontextmenü des Symboleditors) setzt die drei Texte
des nächsten Punkts. Sind sie ausgewählt, kopiert **Wiederholen** unter **E/A-Punkte** die Auswahl, auch Rahmen und
Linien, für die angegebene Anzahl der Punkte und im angegebenen Abstand.

## Ein Symbol beitragen

Die mitgelieferten Symbole sind Bibliotheksdateien im Quellcode, eine JSON-Datei pro Symbol im Ordner seiner Norm:
`crates/openecraft-model/library/<standard>/symbol/` (`iec`, `nfpa`, `ch` oder `general`). Zur Laufzeit werden sie nur
gelesen; ein Projekt ändert eine Kopie davon. Ein neues mitgeliefertes Symbol ist eine solche Datei, seine
Artikelnummer und die Übersetzungen seines Namens; es braucht keine Änderung am Rust-Code:

1. Das Symbol im Symboleditor eines Projekts zeichnen und dort prüfen (Anschlusspunkte im Raster, Funktion,
   Kennbuchstabe).
2. **Als mitgeliefertes Symbol exportieren…** unter seinen Eigenschaften: Norm, Schlüssel (Standard: der Schlüssel
   ohne `user:`), Kategorie des Einfügezentrums und für ein Gerät die Funktionsvorlage (Standard: die des integrierten
   Symbols, das es kopiert) wählen, dann **Exportieren…**. Die Datei ist die, die ein Projektordner für das Symbol unter
   diesem Schlüssel schreibt, ohne seine Bibliothek und seinen Sortierschlüssel.
3. Die Datei in den Ordner ihrer Norm legen. Die Reihenfolgedatei `symbol.order.json` daneben kann bleiben, wie sie
   ist: Ein Symbol, das sie nicht nennt, folgt den genannten.
4. `cargo run -p openecraft-model --example number_items` gibt dem Symbol seine feste Artikelnummer, eine Zeile am Ende
   von `crates/openecraft-model/src/item_schemes/symbols.tsv`.
5. Den Namen des Symbols mit seiner deutschen, französischen und spanischen Übersetzung in eine Katalogdatei eintragen
   (`crates/openecraft-i18n/src/catalog/common/required.tsv`) und `cargo run -p openecraft-i18n --example tidy`
   ausführen.
6. Einen Pull Request mit diesen Änderungen öffnen; `cargo test` prüft die Datei (kanonisch, nach ihrem Schlüssel
   benannt, im Ordner ihrer Norm), ihre Nummer und ihren Namen.

Die Kommandozeile macht dasselbe:

```
openecraft-cli -p plant export_symbol_file --key user:acme_lamp --folder crates/openecraft-model/library --standard iec --category loads --function_kind Signal
```

Ein Schlüssel, den ein mitgeliefertes Symbol in anderen Normen hat, ergibt eine weitere Zeichnung davon in der
gewählten Norm, wie es die quadratischen Schweizer Klemmen von `ch` sind: Sie behält die Anschlusspunkte des
Schlüssels (dieselben Bezeichnungen an denselben Stellen), seine Funktionsvorlage und seine Klasse, damit ein Projekt,
das seine Norm wechselt, seine Verbindungen behält, und sie behält die Artikelnummer des Schlüssels. Abgelehnt werden
ein Schlüssel, den die gewählte Norm schon zeichnet, in `general` ein Schlüssel, den eine andere Norm zeichnet
(Allgemein enthält die Symbole, die keine andere Norm zeichnet), ein alter Schlüssel eines nationalen Satzes oder von
NFPA, ein Symbol mit Problemen, die der Editor zeigt, die Kategorie *Benutzersymbole* und ein Gerätesymbol ohne
Funktionsvorlage.

Die Dateien sind die einzige Quelle der mitgelieferten Symbole: Ein mitgeliefertes Symbol wird in seiner Datei
geändert, und von dort wird sein Name gegen den Katalog und die Schriften geprüft. Die alten Schlüssel der nationalen
Sätze und von NFPA (`gb_coil_km`, `ch_term`, `nfpa_no`) stehen in `symbol.aliases.json` neben dem Ordner der Norm,
deren Zeichnung sie nennen.
