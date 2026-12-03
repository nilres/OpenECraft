# Simulation des circuits

Faire fonctionner les circuits d'un projet : actionner boutons et interrupteurs, voir réagir relais, voyants, moteurs, automate et vérins, lire tensions et courants.

## Ce qui est simulé

La simulation prend le circuit du schéma tel qu'il est dessiné : les connexions, les
fonctions des appareils et les données de leurs articles. Il n'y a rien à préparer.

- **Sources** : les potentiels avec une tension (`+24V`, `L1` à `L3`, `N`), les
  alimentations et les transformateurs alimentent leurs circuits. Les circuits
  continus, monophasés et triphasés sont calculés ; chaque potentiel a sa tension et
  chaque appareil son courant et sa puissance.
- **Appareils de commutation** : boutons-poussoirs, interrupteurs, arrêts d'urgence,
  capteurs et appareils de protection s'actionnent à la main ; relais et contacteurs
  s'enclenchent et retombent après leurs temps, et les contacts temporisés au travail
  et au repos suivent après le temps de l'article.
- **Récepteurs** : les voyants s'allument, les moteurs tournent et montrent s'ils
  tournent en marche avant ou arrière, les bobines de distributeurs commutent. Les
  diodes et les LED ne conduisent que dans un sens.
- **Automate** : les entrées et les sorties de l'automate font partie du circuit, et
  un programme en texte structuré s'exécute entre elles ([l'automate et son programme](#lautomate-et-son-programme)).
- **Mouvements** : les vérins du schéma fluidique et les mouvements du projet se
  déplacent et actionnent leurs interrupteurs de position ([mouvements](#mouvements-des-vérins-et-des-parties-de-linstallation)).

Les valeurs pour lesquelles le projet n'a pas de données, comme la puissance d'un
voyant sans article, sont supposées et listées dans le rapport *Simulation : valeurs
supposées*.

## L'espace de travail Simulation

*Outils › Simulation* ouvre l'espace de travail, **F5** lance et termine la
simulation. Tant qu'elle tourne, la page montre le circuit en couleurs :

| Couleur | Signification |
| --- | --- |
| Rouge | Sous tension : une source atteint le fil |
| Bleu | Conducteur de retour |
| Gris | Hors tension : aucune source n'atteint le fil |
| Orange | En service : un voyant allumé, un moteur qui tourne, une bobine activée |
| Vert | Actionné : un contact avec le chemin qu'il ferme, un vérin qui a quitté son départ |
| Magenta | Un appareil avec un défaut |

- Un clic sur un bouton-poussoir l'enfonce un instant, **Maj+clic** le garde enfoncé.
  Un clic sur un interrupteur, un appareil de protection ou un capteur le bascule.
- *Pause* arrête le temps, *Pas à pas* laisse passer 10 ms et *Réinitialiser* repart
  du repos. *Vitesse de la simulation* ralentit le temps jusqu'à 1/100, pour regarder
  un relais s'enclencher.
- Le panneau *Commande de la simulation* liste les appareils avec leur état, leur
  tension et leur courant, les mouvements et les scénarios du projet.
- Les pages ne se modifient pas tant que la simulation tourne : la terminer avec F5,
  modifier le circuit et la relancer. Un projet modifié par une commande repart du
  repos.

## Tensions, courants et chronogramme

Le pointeur sur un fil ou un symbole y lit la tension, le courant et la puissance,
comme un appareil de mesure. Des perles courent le long des fils dans le sens du
courant.

Le panneau *Chronogramme* trace les états des appareils, les entrées et les sorties
de l'automate et la course des mouvements en fonction du temps. **Alt+clic** sur un
fil ou un symbole ajoute sa tension ou son courant comme point de mesure, un second
Alt+clic le retire.

*Export* enregistre la page ou toutes les pages dans l'état simulé (SVG, PDF), le
chronogramme (SVG) et les valeurs enregistrées (CSV).

## Scénarios

Un scénario est une liste d'étapes qui actionnent des appareils, laissent passer le
temps et disent ce qui est attendu. Un projet garde ses scénarios ; ils s'écrivent et
se jouent dans le panneau *Commande de la simulation*, et le contrôle du projet joue
chacun d'eux et signale ce qu'il n'attendait pas. Un circuit modifié plus tard est
ainsi testé de nouveau à chaque contrôle.

```text
press -S3; wait 0.2; release -S3
wait 0.3
expect -K1 on; expect -M1 forward; expect -P1 works
expect -K1 current > 0.05
```

| Étape | Ce qu'elle fait |
| --- | --- |
| `press -S1`, `release -S1` | Enfonce et relâche un bouton-poussoir |
| `set -S1 on`, `set -S1 off` | Positionne un interrupteur, un appareil de protection ou un capteur |
| `wait 0.5`, `wait 200ms` | Laisse passer le temps |
| `expect -K1 on`, `off`, `works`, `idle` | L'état d'un appareil, ou si un récepteur fonctionne |
| `expect -M1 forward`, `reverse` | Le sens de rotation d'un moteur |
| `expect -P1 voltage > 20`, `current < 1`, `power > 2` | Une tension (V), un courant (A) ou une puissance (W) |
| `set Reset on`, `set Level 40`, `free Reset` | Règle une variable de l'automate à la main et la libère |
| `expect Fault on`, `expect Count = 3` | Une variable de l'automate |
| `fault -M1 short`, `open`, `earth`, `repair -M1` | Met un défaut dans un appareil et le retire |
| `set -MM1 100`, `expect -MM1 on`, `expect Part > 50` | Place un mouvement (pour cent de sa course) et attend où il se trouve |

Les étapes sont séparées par `;` ou des retours à la ligne ; une ligne qui commence
par `#` est un commentaire.

## L'automate et son programme

Les entrées de l'automate lisent les tensions du circuit, ses sorties l'alimentent.
Le panneau *Programme d'automate* contient un programme en **texte structuré**
(IEC 61131-3) et son temps de cycle ; le programme nomme les entrées et les sorties
par leur nom symbolique ou leur adresse.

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

- Le langage connaît les affectations, `IF`, `CASE`, `FOR`, `WHILE` et `REPEAT`, les
  temporisateurs `TON`, `TOF` et `TP`, les compteurs `CTU` et `CTD`, les fronts
  `R_TRIG` et `F_TRIG` et les bascules `SR` et `RS`.
- Tant que la simulation tourne, le panneau liste les entrées, les sorties et les
  variables avec leurs valeurs. Une valeur s'y règle à la main, et un clic sur une
  entrée ou une sortie de la page la règle aussi ; le clic suivant la libère.
- Sans programme, les sorties sont ce qui est réglé à la main.
- Le contrôle du projet signale un programme illisible, avec sa ligne.

## Appareils de protection et défauts

Un disjoncteur, un fusible ou un disjoncteur moteur avec un article déclenche comme
le dit sa caractéristique : il supporte une surcharge un certain temps et ouvre un
court-circuit aussitôt. Le courant de court-circuit du point d'alimentation
([calculs électriques](calculations.md#calculs-électriques-et-vérification))
limite ce que fournit le réseau.

Un défaut se met dans un appareil avec le bouton droit de la souris dans le panneau
*Commande de la simulation*, ou par l'étape d'un scénario : un **court-circuit**, une
**coupure** ou un **défaut à la terre**. La page montre l'appareil en magenta, et
l'éditeur indique quel appareil de protection a déclenché à quel courant.

## Mouvements des vérins et des parties de l'installation

Un mouvement est ce que le circuit déplace. Il prend son temps et actionne des
interrupteurs de position sur une partie de sa course.

- Les **vérins** du [schéma fluidique](fluid-and-process.md#fluidique) se déplacent
  d'eux-mêmes : un vérin sort tant que la bobine de son distributeur est activée et
  revient par son ressort ou par la seconde bobine. Les interrupteurs de position
  liés au vérin sont actionnés aux extrémités de sa course.
- Les **mouvements du projet** décrivent le reste de l'installation : un chariot,
  une pièce sur un convoyeur, un niveau. *Commande de la simulation › Mouvements ›
  Nouveau mouvement* prend les appareils qui le font avancer et reculer (un moteur
  en marche arrière le fait reculer), le temps de la course et les interrupteurs de
  position avec la partie de la course sur laquelle ils sont actionnés, en pour
  cent : `-BG1 95-100, -BG2 0-5`.
- Le panneau montre où se trouve un mouvement, et son curseur l'y place à la main.
  Le chronogramme trace sa course, et le pointeur sur un vérin lit sa position.

## Rapports, contrôles et ligne de commande

- Rapports : *Simulation : tensions et courants* (le circuit au repos et après chaque
  scénario), *Simulation : scénarios* et *Simulation : valeurs supposées*.
- Contrôles : *Scénarios de simulation*, *Programme d'automate de la simulation* et
  *Mouvements de la simulation* font partie du [contrôle du projet](reports-and-checks.md#contrôle-du-projet).
- La [ligne de commande et le serveur MCP](../command-line.md) simulent sans
  fenêtre : `simulate` joue des étapes ou un scénario et répond avec l'état du
  circuit, `simulation_step` avance étape par étape. `set_simulation_scenario`,
  `set_plc_program` et `set_simulation_motion` écrivent ce que le projet garde.
- Les [plugins](../plugins.md#plugins-rust) ajoutent des modèles d'appareils qui
  disent à la simulation ce qu'est un symbole dans le circuit.

```bash
openecraft-cli -p conveyor.oec simulate --steps "press -S3; wait 0.5; expect -M1 forward"
openecraft-cli -p conveyor.oec simulate --scenario "Part ejected"
openecraft-cli -p conveyor.oec export --format simulation_timing --options "scenario=Part ejected" --path timing.svg
```

## Exemples et limites

L'exemple *4 · Convoyeur avec automate et armoire électrique* a des scénarios, un
programme d'automate et une pièce qui avance sur le convoyeur ; *5 · Presse
électropneumatique* déplace ses vérins par leurs distributeurs.

La simulation calcule des régimes établis entre les événements de commutation. Elle
laisse de côté ce qui se passe pendant qu'un contact rebondit ou qu'un moteur
démarre, la chute de tension des fils, ainsi que les pressions et les débits dans
les tuyaux. Elle soutient la conception et ne remplace pas l'essai de
l'installation.
