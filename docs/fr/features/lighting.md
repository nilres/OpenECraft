# Calcul d'éclairage

Calculer la lumière des luminaires dans les salles d'un plan : l'éclairement sur le plan utile sous forme de carte, le champ de luminaires dont une salle a besoin, et un rapport de ce que chaque salle demande et atteint.

## Ce qui est calculé

Le calcul prend les salles telles que l'[implantation](panel-layout.md) les a : leurs
plans, leurs hauteurs et leurs murs intérieurs, et les luminaires qui y sont placés.
Rien n'est dessiné une seconde fois.

- **Luminaires** : les éléments d'une salle dont l'article est un luminaire de
  l'installation du bâtiment. Celui du plafond peut être suspendu sous lui et tourné ;
  sa lumière est la distribution lumineuse de son article
  ([distributions lumineuses](#distributions-lumineuses)).
- **Plan utile** : l'éclairement est calculé aux points d'une grille sur le plan utile
  de la salle, sans une bande le long des murs. La distance des points suit la taille
  de la salle (0,2 m dans une salle de 1 m, 1 m dans une salle de 10 m).
- **Lumière directe** : la lumière de chaque luminaire atteint chaque point selon la
  loi de l'inverse du carré, avec l'intensité que sa distribution lumineuse a dans
  cette direction ; les murs lui font de l'ombre.
- **Lumière réfléchie** : plafond, murs et sol sont divisés en éléments de surface qui
  renvoient la lumière qu'ils reçoivent, selon leur facteur de réflexion, jusqu'à ce
  qu'il ne reste rien à renvoyer. Un mur intérieur garde la lumière de son côté.
- **Résultat** : l'éclairement à maintenir en moyenne, au point le plus sombre et au
  point le plus clair, l'uniformité (point le plus sombre sur la moyenne), l'éclairement
  des murs et du plafond, le flux lumineux, la puissance et la puissance par surface.

Le résultat est une aide à la planification, pas une vérification selon une norme :
l'éclairement à maintenir de la salle vide, sans mobilier et sans lumière du jour.

## Distributions lumineuses

Un article prend la distribution lumineuse que son fabricant publie, sous forme de
fichier EULUMDAT (`.ldt`) ou IES (`.ies`), dans l'onglet *Graphiques* de
l'[éditeur d'articles](parts.md), qui l'affiche en diagramme polaire avec son flux
lumineux. Elle est enregistrée avec l'article, dans le projet et sur le serveur
d'articles. Les luminaires génériques du catalogue en ont une.

| L'article a | Le calcul utilise |
| --- | --- |
| Une distribution lumineuse | Les intensités du fichier, tournées avec le luminaire |
| Seulement un flux lumineux (`Luminous flux: 3600 lm` dans ses données techniques) | Une surface mate qui éclaire vers le bas avec ce flux ; les résultats la nomment comme estimée |
| Ni l'un ni l'autre | Rien : le luminaire reste sombre, et le contrôle le nomme |

## Les entrées d'une salle

| Entrée | Signification | Valeur par défaut |
| --- | --- | --- |
| *Usage* | À quoi sert la salle : bureau, salle de réunion, couloir, atelier, salon et d'autres, chacun avec l'éclairement et l'uniformité qu'il demande (`list_lighting_uses`) | Aucun |
| *Éclairement requis*, *Uniformité requise* | Les valeurs saisies passent avant celles de l'usage | Celles de l'usage |
| *Plan utile* | Hauteur au-dessus du sol | 750 mm |
| *Zone de bord* | Bande le long des murs qui ne fait pas partie du plan utile | 500 mm |
| Facteurs de réflexion | Du plafond, des murs et du sol | 0,7, 0,5, 0,2 |
| *Facteur de maintenance* | La part de la lumière qui reste avec des lampes vieillies et des surfaces sales | 0,8 |

Les valeurs des usages sont celles couramment publiées d'après EN 12464-1 pour les
lieux de travail (un bureau 500 lx avec une uniformité de 0,6, un couloir 100 lx avec
0,4) et des valeurs indicatives usuelles pour les logements.

## L'espace de travail Éclairage

*Outils › Éclairage* ouvre l'espace de travail *Éclairage* avec son onglet
([interface utilisateur](../user-interface.md)).

- La *Vue d'éclairage* affiche les salles d'un niveau avec leurs luminaires et
  l'éclairement en bandes de couleur, isolignes et valeurs ; *3D* affiche les salles
  avec l'éclairement de leurs plafonds, murs et sols. Un luminaire au plafond se fait
  glisser vers son nouvel emplacement et la carte suit.
- *Données d'éclairage* contient les entrées de la salle choisie, ou l'emplacement, la
  suspension et la rotation du luminaire choisi.
- *Résultats d'éclairage* liste les salles avec ce qui est requis et atteint.

Les salles sont calculées en arrière-plan dès qu'elles changent.

## Un champ de luminaires

Avec une salle choisie, *Données d'éclairage* propose les luminaires de plafond sous
*Champ de luminaires*. *Disposer* place au plafond le plus petit champ régulier du
luminaire choisi qui atteint l'éclairement requis, en une seule étape d'annulation. Le
nombre est trouvé en calculant des champs de rangées et de colonnes, pas dans un
tableau. Les luminaires qui s'y trouvent laissent la place au champ, ou restent et
comptent avec *Conserver les luminaires au plafond*.

## Rapport et export

| Sortie | Où | Contenu |
| --- | --- | --- |
| Rapport *Éclairage des salles (éclairement)* (`lighting`) | Volet *Rapports*, une page de rapport, `report` | Une ligne par salle : usage, valeurs requises, éclairement moyen et minimal, uniformité, luminaires, flux lumineux, puissance, puissance par surface et si la salle atteint ce qu'elle demande |
| Export *Rapport d'éclairage* en PDF (`lighting_report_pdf`) | *Fichier › Export*, `export` | Une page par salle : le plan avec la carte, ses valeurs et sa légende, les résultats, les bases du calcul, les luminaires avec leurs articles, et la remarque qu'il s'agit d'une aide à la planification |
| Export *Rapport d'éclairage* en SVG (`lighting_report`) | *Fichier › Export*, `export` | Les mêmes feuilles l'une sous l'autre dans un seul dessin |
| Export *Salles et luminaires pour DIALux et Relux* en STF (`lighting_stf`) | *Fichier › Export*, `export` | Les salles avec leur contour, leur hauteur, leur plan utile, leurs portes et fenêtres et les luminaires à leur place, tournés comme ici ; une section par sorte de luminaire avec fabricant, référence de commande, dimensions, puissance et flux lumineux |
| Export *Salles et luminaires pour DIALux et Relux* en IFC (`lighting_ifc`) | *Fichier › Export*, `export` | IFC 2x3 : les bâtiments avec un étage par niveau, un espace par salle avec l'éclairement qu'elle demande, et les luminaires dans leurs salles avec leur type (fabricant, référence de commande, puissance, flux lumineux) |

Les deux exports du rapport prennent les salles qui ont des luminaires ou demandent
de la lumière ; l'option `room` donne la feuille d'une seule salle.

Les deux fichiers pour DIALux et Relux portent toutes les salles et leurs luminaires
dans un autre logiciel d'éclairage, pour que ni les unes ni les autres n'y soient
dessinés une seconde fois ; `lighting_stf` prend aussi l'option `room`. Ils ne nomment
aucune distribution lumineuse : l'autre logiciel trouve le luminaire par son
fabricant et sa référence de commande, ou son fichier LDT ou IES y est attribué. STF
n'a pas de description publique ; le fichier contient ce qu'écrivent des exporteurs
ouverts de ce format. Le fichier IFC a été relu avec le lecteur IFC de FreeCAD. Aucun
des deux fichiers n'a encore été ouvert dans DIALux evo ni dans ReluxDesktop.

## Contrôle

Le contrôle *Éclairage : salles et luminaires* du contrôle du projet nomme, dès qu'une
salle est préparée pour le calcul : un usage qui n'est pas dans le tableau, un plan
utile qui n'est pas sous le plafond, des luminaires hors du plan de leur salle, des
luminaires calculés seulement d'après leur flux lumineux et des luminaires qui restent
sombres.

## Ligne de commande

Tout ce que fait l'espace de travail est une commande de la
[ligne de commande](../command-line.md) et du serveur MCP :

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

`list_lighting` liste les salles avec leurs entrées et leurs luminaires,
`set_luminaire` déplace, suspend ou tourne un luminaire, et `calculate_lighting` avec
`--points` donne aussi la valeur à chaque point de la grille.

## L'exemple

Le projet d'exemple *19 · Éclairage de bureaux* (`office_lighting`) a un bureau
paysager, un couloir et une salle de réunion sur un niveau : des panneaux LED avec leur
propre distribution lumineuse dans les bureaux, des downlights dans le couloir, chaque
salle avec le champ que *Disposer* lui donne, le plan d'installation du niveau et le
rapport des salles comme pages.
