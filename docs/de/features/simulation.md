# Schaltungssimulation

Die Schaltungen eines Projekts laufen lassen: Taster und Schalter betätigen, Relais, Leuchten, Motoren, SPS und Zylinder reagieren sehen, Spannungen und Ströme ablesen.

## Was simuliert wird

Die Simulation nimmt die Schaltung aus dem Schaltplan, wie er gezeichnet ist: die
Verbindungen, die Funktionen der Betriebsmittel und die Daten ihrer Artikel.
Vorzubereiten ist nichts.

- **Quellen**: Potentiale mit einer Spannung (`+24V`, `L1` bis `L3`, `N`), Netzteile
  und Transformatoren speisen ihre Stromkreise. Gleichstrom-, Einphasen- und
  Drehstromkreise werden berechnet; jedes Potential hat seine Spannung und jedes
  Betriebsmittel seinen Strom und seine Leistung.
- **Schaltgeräte**: Taster, Schalter, Not-Halt, Sensoren und Schutzgeräte werden von
  Hand betätigt; Relais und Schütze ziehen nach ihren Zeiten an und fallen ab,
  anzugs- und rückfallverzögerte Kontakte folgen nach der Zeit des Artikels.
- **Verbraucher**: Leuchten leuchten, Motoren laufen und zeigen, ob sie im Rechts-
  oder Linkslauf drehen, Ventilspulen schalten. Dioden und LEDs leiten nur in einer
  Richtung.
- **SPS**: Die Ein- und Ausgänge der SPS gehören zur Schaltung, und ein Programm in
  Strukturiertem Text läuft zwischen ihnen ([die SPS und ihr Programm](#die-sps-und-ihr-programm)).
- **Bewegungen**: Die Zylinder des Fluidplans und die Bewegungen des Projekts fahren
  und betätigen ihre Positionsschalter ([Bewegungen](#bewegungen-zylinder-und-anlagenteile)).

Werte, für die das Projekt keine Daten hat, etwa die Leistung einer Leuchte ohne
Artikel, werden angenommen und im Bericht *Simulation: angenommene Werte* gelistet.

## Der Arbeitsbereich Simulation

*Werkzeuge › Simulation* öffnet den Arbeitsbereich, **F5** startet und beendet die
Simulation. Solange sie läuft, zeigt die Seite die Schaltung in Farben:

| Farbe | Bedeutung |
| --- | --- |
| Rot | Spannungsführend: Eine Quelle erreicht den Draht |
| Blau | Rückleiter |
| Grau | Spannungsfrei: Keine Quelle erreicht den Draht |
| Orange | In Betrieb: eine Leuchte, die leuchtet, ein Motor, der läuft, eine Spule, die ein ist |
| Grün | Betätigt: ein Kontakt mit dem Weg, den er schließt, ein Zylinder, der seinen Anfang verlassen hat |
| Magenta | Ein Betriebsmittel mit einem Fehler |

- Ein Klick auf einen Taster drückt ihn kurz, **Umschalt+Klick** hält ihn gedrückt.
  Ein Klick auf einen Schalter, ein Schutzgerät oder einen Sensor schaltet ihn um.
- *Pause* hält die Zeit an, *Einzelschritt* lässt 10 ms vergehen und *Zurücksetzen*
  beginnt im Ruhezustand. *Simulationsgeschwindigkeit* verlangsamt die Zeit bis auf
  1/100, um einem Relais beim Anziehen zuzusehen.
- Das Fenster *Simulationssteuerung* listet die Betriebsmittel mit Zustand, Spannung
  und Strom, die Bewegungen und die Szenarien des Projekts.
- Solange die Simulation läuft, lassen sich die Seiten nicht bearbeiten: mit F5
  beenden, die Schaltung ändern und wieder starten. Ein Projekt, das ein Befehl
  ändert, beginnt wieder im Ruhezustand.

## Spannungen, Ströme und das Zeitdiagramm

Der Mauszeiger über einem Draht oder einem Symbol liest dort Spannung, Strom und
Leistung ab, wie ein Messgerät. Perlen laufen in Stromrichtung die Drähte entlang.

Das Fenster *Zeitdiagramm* zeichnet die Zustände der Betriebsmittel, die Ein- und
Ausgänge der SPS und den Weg der Bewegungen über der Zeit. **Alt+Klick** auf einen
Draht oder ein Symbol nimmt dessen Spannung oder Strom als Messstelle auf, ein
zweiter Alt+Klick nimmt sie wieder weg.

*Export* speichert die Seite oder alle Seiten im simulierten Zustand (SVG, PDF), das
Zeitdiagramm (SVG) und die aufgezeichneten Werte (CSV).

## Szenarien

Ein Szenario ist eine Liste von Schritten, die Betriebsmittel betätigen, Zeit
vergehen lassen und sagen, was erwartet wird. Ein Projekt behält seine Szenarien; sie
werden im Fenster *Simulationssteuerung* geschrieben und abgespielt, und die
Projektprüfung spielt jedes ab und meldet, was es nicht erwartet hat. Eine später
geänderte Schaltung wird so mit jeder Prüfung wieder getestet.

```text
press -S3; wait 0.2; release -S3
wait 0.3
expect -K1 on; expect -M1 forward; expect -P1 works
expect -K1 current > 0.05
```

| Schritt | Was er tut |
| --- | --- |
| `press -S1`, `release -S1` | Drückt einen Taster und lässt ihn los |
| `set -S1 on`, `set -S1 off` | Stellt einen Schalter, ein Schutzgerät oder einen Sensor |
| `wait 0.5`, `wait 200ms` | Lässt Zeit vergehen |
| `expect -K1 on`, `off`, `works`, `idle` | Der Zustand eines Betriebsmittels, oder ob ein Verbraucher arbeitet |
| `expect -M1 forward`, `reverse` | Die Drehrichtung eines Motors |
| `expect -P1 voltage > 20`, `current < 1`, `power > 2` | Eine Spannung (V), ein Strom (A) oder eine Leistung (W) |
| `set Reset on`, `set Level 40`, `free Reset` | Setzt eine Variable der SPS von Hand und gibt sie wieder frei |
| `expect Fault on`, `expect Count = 3` | Eine Variable der SPS |
| `fault -M1 short`, `open`, `earth`, `repair -M1` | Baut einen Fehler in ein Betriebsmittel ein und behebt ihn |
| `set -MM1 100`, `expect -MM1 on`, `expect Part > 50` | Stellt eine Bewegung (Prozent ihres Weges) und erwartet, wo sie ist |

Schritte werden durch `;` oder Zeilenumbrüche getrennt; eine Zeile, die mit `#`
beginnt, ist ein Kommentar.

## Die SPS und ihr Programm

Die Eingänge der SPS lesen die Spannungen der Schaltung, ihre Ausgänge speisen sie.
Das Fenster *SPS-Programm* enthält ein Programm in **Strukturiertem Text**
(IEC 61131-3) und seine Zykluszeit; das Programm nennt die Ein- und Ausgänge bei
ihrem symbolischen Namen oder ihrer Adresse.

```text
VAR
    Eject : TP;
    Stuck : TON;
END_VAR
Eject(IN := Part_present AND Motor_running, PT := T#300ms);
Valve := Eject.Q;
Stuck(IN := Part_present, PT := T#2s);
IF Stuck.Q THEN
    Fault := TRUE;
ELSIF Reset THEN
    Fault := FALSE;
END_IF;
```

- Die Sprache kennt Zuweisungen, `IF`, `CASE`, `FOR`, `WHILE` und `REPEAT`, die
  Zeitglieder `TON`, `TOF` und `TP`, die Zähler `CTU` und `CTD`, die Flanken `R_TRIG`
  und `F_TRIG` und die Flipflops `SR` und `RS`.
- Solange die Simulation läuft, listet das Fenster die Eingänge, Ausgänge und
  Variablen mit ihren Werten. Ein Wert wird dort von Hand gesetzt, und ein Klick auf
  einen Ein- oder Ausgang auf der Seite setzt ihn ebenfalls; der nächste Klick gibt
  ihn wieder frei.
- Ohne Programm sind die Ausgänge, was von Hand gesetzt wird.
- Die Projektprüfung meldet ein Programm, das sich nicht lesen lässt, mit seiner
  Zeile.

## Schutzgeräte und Fehler

Ein Leitungsschutzschalter, eine Sicherung oder ein Motorschutzschalter mit einem
Artikel löst aus, wie seine Kennlinie es sagt: Er trägt eine Überlast eine Zeit lang
und öffnet einen Kurzschluss sofort. Der Kurzschlussstrom des Einspeisepunkts
([elektrische Berechnungen](calculations.md#elektrische-berechnungen-und-nachweise))
begrenzt, was das Netz liefert.

Ein Fehler wird mit der rechten Maustaste im Fenster *Simulationssteuerung* in ein
Betriebsmittel eingebaut, oder durch den Schritt eines Szenarios: ein
**Kurzschluss**, eine **Unterbrechung** oder ein **Erdschluss**. Die Seite zeigt das
Betriebsmittel in Magenta, und der Editor meldet, welches Schutzgerät bei welchem
Strom ausgelöst hat.

## Bewegungen: Zylinder und Anlagenteile

Eine Bewegung ist, was die Schaltung bewegt. Sie braucht ihre Zeit und betätigt
Positionsschalter auf einem Teil ihres Weges.

- **Zylinder** des [Fluidplans](fluid-and-process.md#fluidtechnik) fahren von
  selbst: Ein Zylinder fährt aus, solange die Spule seines Ventils ein ist, und fährt
  durch seine Feder oder die zweite Spule zurück. Die mit dem Zylinder verknüpften
  Positionsschalter sind an den Enden seines Weges betätigt.
- **Bewegungen des Projekts** beschreiben den Rest der Anlage: einen Schlitten, ein
  Teil auf einem Förderband, einen Füllstand. *Simulationssteuerung › Bewegungen ›
  Neue Bewegung* nimmt die Betriebsmittel, die sie vorwärts und zurück bewegen (ein
  Motor im Linkslauf bewegt sie zurück), die Zeit für den Weg und die
  Positionsschalter mit dem Teil des Weges, auf dem sie betätigt sind, in Prozent:
  `-BG1 95-100, -BG2 0-5`.
- Das Fenster zeigt, wo eine Bewegung ist, und sein Schieber stellt sie von Hand
  dorthin. Das Zeitdiagramm zeichnet ihren Weg, und der Mauszeiger über einem
  Zylinder liest seine Position ab.

## Berichte, Prüfungen und die Kommandozeile

- Berichte: *Simulation: Spannungen und Ströme* (die Schaltung im Ruhezustand und
  nach jedem Szenario), *Simulation: Szenarien* und *Simulation: angenommene Werte*.
- Prüfungen: *Simulationsszenarien*, *SPS-Programm der Simulation* und *Bewegungen
  der Simulation* gehören zur [Projektprüfung](reports-and-checks.md#projektprüfung).
- Die [Kommandozeile und der MCP-Server](../command-line.md) simulieren ohne Fenster:
  `simulate` spielt Schritte oder ein Szenario ab und antwortet mit dem Zustand der
  Schaltung, `simulation_step` geht Schritt für Schritt weiter.
  `set_simulation_scenario`, `set_plc_program` und `set_simulation_motion` schreiben,
  was das Projekt behält.
- [Plugins](../plugins.md#rust-plugins) fügen Gerätemodelle hinzu, die der
  Simulation sagen, was ein Symbol in der Schaltung ist.

```bash
openecraft-cli -p conveyor.oec simulate --steps "press -S3; wait 0.5; expect -M1 forward"
openecraft-cli -p conveyor.oec simulate --scenario "Part ejected"
openecraft-cli -p conveyor.oec export --format simulation_timing --options "scenario=Part ejected" --path timing.svg
```

## Beispiele und Grenzen

Das Beispiel *4 · Förderband mit SPS und Schaltschrank* hat Szenarien, ein
SPS-Programm und ein Teil, das auf dem Förderband wandert; *5 · Elektropneumatische
Presse* bewegt ihre Zylinder über ihre Ventile.

Die Simulation berechnet eingeschwungene Zustände zwischen den Schaltereignissen. Sie
lässt aus, was geschieht, während ein Kontakt prellt oder ein Motor anläuft, den
Spannungsfall der Leitungen sowie Drücke und Durchflüsse in Schläuchen und Rohren.
Sie unterstützt die Planung und ersetzt nicht die Prüfung der Anlage.
