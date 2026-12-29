# Assistants de câblage et de montage

L'implantation d'armoire sous forme de liste de contrôle pour l'atelier, sur un poste de bureau ou une tablette.

![L'assistant de câblage avec la liste de contrôle, le fil courant avec ses données et le fil mis en évidence en 3D](../../images/wiring-assistant.png)

## Assistant de câblage

**Assistant de câblage** (dans l'esprit d'EPLAN Smart Wiring) : l'espace de travail
*Câblage* transforme les fils routés de l'implantation d'armoire en une liste de
contrôle adaptée au tactile pour l'atelier – triée par appareil, position, section ou
numéro de fil – avec le fil courant mis en évidence en 3D, sa couleur, sa section, sa
longueur, sa longueur de dénudage et l'embout ou la cosse de chaque extrémité (deux
fils partageant un embout double l'un après l'autre, *sertir avec le fil vers …*), et
l'avancement en fils et en mètres. Les fils sont marqués comme câblés ou comme
problème (avec une note) ; les marques sont enregistrées dans le projet, de sorte que
les fils modifiés dans le schéma après leur câblage sont signalés par le contrôle. La
version web ouvre l'assistant directement avec `…/#wiring` (bureau : `--wiring`), ce
qui fait d'une tablette dans l'atelier un poste de câblage bon marché ; liste de
contrôle avec état en CSV.

Un fil peut aussi être raccordé **une extrémité après l'autre** : les boutons portant les
deux points de connexion marquent une extrémité, la seconde rend le fil câblé ; d'ici là il
compte pour moitié dans l'avancement. *Verrouiller* retient un fil pour l'instant, avec la raison
dans la note ; un fil verrouillé est sauté et seul *Réinitialiser* le rouvre. Le filtre *Modifié*
montre les fils modifiés depuis leur câblage et ceux qui ne sont plus dans le projet. La
commande est `mark_wire` avec l'état `from`, `to` ou `locked`.

**Contrôle :** l'onglet *Contrôle* parcourt les fils câblés : *Correct* ou *Incorrect* (avec ce
qui est à corriger dans la note), filtrés par *À vérifier*, *Vérifiés* et *Correction
nécessaire*. Qui a vérifié un fil et quand reste noté avec lui. Un fil incorrect est à refaire
dans *Câblage* et devient un message de la vérification du projet ; câblé de nouveau, ou modifié
dans le schéma, il est de nouveau à vérifier. Les programmes et agents IA peuvent aussi
vérifier, toujours sous leur propre nom (`check_wire`), sauf si *Réglages de vérification ›
Programmes et agents IA* le réserve à une personne.

## Assistant de montage

**Assistant de montage** (dans l'esprit d'EPLAN Smart Mounting) : le commutateur
*Montage* de l'espace de travail *Câblage* liste les éléments de l'implantation
d'armoire dans l'ordre de montage – découpes, rails, goulottes et jeux de barres,
appareils, accessoires, puis porte et parois – avec l'élément courant mis en évidence
en 3D, son emplacement, sa taille et son article, et l'avancement. Les éléments sont
marqués comme montés ou comme problème (avec une note) ; les éléments déplacés ou
dotés d'un autre article après leur montage sont signalés par le contrôle. Commandes
`mounting_list`, `mark_mounted` et `remove_old_mounting_marks` ; liste de contrôle avec état en CSV.

Un fil ou un élément cliqué dans la vue 2D ou 3D est rendu visible dans sa liste de
contrôle ; Paramètres › Apparence › *Faire défiler jusqu'au fil ou composant sélectionné*
désactive ce comportement.

## La vue 3D des assistants

La vue se tourne vers chaque fil ou élément qui devient l'actuel ; *Garder la vue* conserve plutôt son
angle, son zoom et sa place, et *Ajuster* cadre de nouveau l'actuel. L'équipement est opaque,
transparent ou masqué : l'élément actuel, ou les appareils aux deux extrémités du fil actuel, restent
toujours opaques. Le fil actuel est dessiné dans la couleur de la sélection sur tout son chemin, quelle
que soit sa propre couleur.

## Trouver par un code scanné

Les deux assistants ont un champ pour un **code scanné ou saisi**. Un lecteur de codes-barres ou de codes
QR qui fonctionne comme un clavier saisit le code et envoie Entrée, et le champ est prêt pour le suivant.
Dans l'assistant de câblage, un code est l'identifiant d'un fil dans les listes pour machines à fils, un
numéro de fil, un point de raccordement (`-K1:A1`) ou un appareil (`-K1`) ; dans l'assistant de montage, un repère
d'appareil ou un numéro d'article. Un repère est trouvé aussi sans sa structure. Parmi plusieurs
résultats vient d'abord le premier qui demande encore du travail, et Entrée ou le même code encore une
fois passe au suivant. La commande est `find_by_code`.
