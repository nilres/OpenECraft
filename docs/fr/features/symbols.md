# Symboles et bibliothèques

Les bibliothèques de symboles intégrées (IEC, NFPA / JIC, GB, GOST, JIS, CH, fluidique, P&ID, unifilaire) et l'éditeur de symboles pour les symboles personnels.

## Bibliothèque de symboles IEC 60617

**Bibliothèque de symboles IEC 60617** (~330 symboles) : bobines de relais (AC, à
accrochage, polarisées, temporisations, interrupteurs horaires, compteurs, relais à
maximum / minimum de tension), contacts NO/NF/inverseurs (avancés / retardés, de passage,
temporisés à la fermeture / à l'ouverture), boutons-poussoirs, boutons à tirer,
interrupteurs à clé, à pédale et sélecteurs à rappel par ressort ou à accrochage et
diagrammes de positions, arrêts d'urgence à réarmement par rotation / traction / clé,
interrupteurs à came / à galet / de pression / de débit / de niveau / à bilame, capteurs
inductifs, capacitifs, magnétiques et photoélectriques, fusibles (BT HPC),
interrupteurs-fusibles et sectionneurs-fusibles, sectionneurs et
interrupteurs-sectionneurs, disjoncteurs, DDR, disjoncteurs-moteurs, relais de surcharge,
moteurs et ventilateurs AC / DC / EC, voyants de signalisation, luminaires (L, N, PE),
balises, sirènes, appareils de mesure indicateurs, enregistreurs et intégrateurs,
transformateurs de courant, transformateurs monophasés et triphasés (couplages) et
autotransformateurs, redresseurs et convertisseurs, bornes, épissures et raccords de fil, entrées/sorties API,
potentiels, points d'interruption, et électronique : résistances, condensateurs (aussi
polarisés), diodes, diodes Zener et photodiodes, LED, transistors NPN / PNP, MOSFET à
canal N, thyristor, triac, thermistance CTN, photorésistance, optocoupleur et pont
redresseur.

## Symboles de plan d'installation

**Symboles de plan d'installation** (IEC 60617-11) : interrupteurs unipolaires,
va-et-vient, permutateurs, double allumage et de volet, variateur, bouton-poussoir, sortie
d'éclairage, applique, encastré lumineux, projecteur, luminaires fluorescent et de
secours, prises avec PE (simple, double, triple, avec interrupteur, étanche aux
projections, CEE triphasée), boîte de dérivation, boîte de raccordement d'appareil, prises
de données et d'antenne, élément chauffant, thermostat d'ambiance, moteur, ventilateur,
interphone de porte, sonnerie, détecteur de fumée, détecteur de mouvement, contact de
fenêtre ou de porte et tableau de distribution, chacun avec un point de connexion pour le
câble en haut. Les pages de plan d'installation dessinent un appareil avec le symbole de
plan de son article (*Symbole de plan* dans les données de montage de l'article, commande
`set_plan_symbol`, liste `plan_symbols`) ou celui de son type.

## Familles d'appareils

Une **famille d'appareils** réunit un appareil d'une installation avec tout ce sous quoi
il existe : une *Prise de type F*, un *Interrupteur d'installation*, un *Disjoncteur
divisionnaire*. Elle a

- des **variantes**, les formes de l'appareil (prise simple, double, triple ;
  disjoncteur de 1 à 4 pôles), dont exactement une est choisie, chacune un article
  propre ;
- des **options**, ce dont il peut être équipé (couvercle à clapet IP44, chargeur USB,
  contact auxiliaire), autant que voulu : une marque à côté du symbole de plan, un
  article d'accessoire, des valeurs de propriétés, disponibles pour toutes les variantes
  ou pour certaines (*Disponible pour*) ; les options d'un même groupe s'excluent ;
- des **dessins** : un symbole de schéma et un symbole de plan d'installation avec le
  graphisme commun et un calque par variante et par option, et le modèle 3D de l'article
  de chaque variante ;
- des **séries de produits** (fabricant, modèle de référence de commande tel que
  `{variant}` ou `{usb?=U|N}`) choisies par projet, et des valeurs de propriétés que
  prennent ses appareils.

Une famille peut reposer sur une famille de base et en reprend les variantes, les
options et les textes proposés. Les familles intégrées couvrent les articles
d'installation génériques (prises, CEE, interrupteurs, luminaires, boîtes de
raccordement, disjoncteurs divisionnaires, fusibles, interrupteurs différentiels) ; les
familles propres sont conservées dans la bibliothèque de l'utilisateur et, lorsqu'elles
sont utilisées, dans le projet (base de propriétés, fichiers de bibliothèque de
propriétés). Un appareil placé à partir d'une famille est un appareil de sa première
variante ; sa variante et ses options se changent dans ses propriétés ou son menu
contextuel (*Famille d'appareils*), dans le schéma comme dans le bâtiment : l'article,
ses accessoires, les symboles et les points de connexion suivent.
Commandes : `list_device_families`, `device_family`, `define_device_family`,
`remove_device_family`, `set_device_variant`, `set_product_series` ; `place_installation`
prend `family`, `variant`, `options` et `text` ; `device_family` donne aussi les
champs propres de la famille (`own`), pour la refaire champ par champ.
Une famille se crée aussi pas à pas, comme dans l'éditeur de symboles et sans champ caché
(plugin `device_families`) : `new_device_family`, `set_device_family`,
`add_family_parameter`, `set_family_value` (aussi sa clé, son choix, sa place, la place de son
paramètre et les variantes pour lesquelles elle est disponible), `set_family_variant` (nom, clé,
place et les variantes sur lesquelles elle est dessinée), `remove_family_parameter`,
`family_drawing`, `draw_family`, `add_family_body`, `set_family_body` (avec `value` : ce
que la valeur modifie d'un corps repris), `set_family_connection` (les raccordements
de la famille : noms et conditions ; leurs points sont placés automatiquement et seulement déplacés) et
`set_family_element` (un élément d'un dessin sous une condition, masqué ou déplacé avec une
valeur, ou un point de connexion déplacé).

La prise de type F a son couvercle à clapet (IP44), son chargeur USB et sa protection
contre les surtensions (un module à part, une position de plus) comme options de
chaque variante, dans le plan d'installation, dans les dessins de l'éditeur de symboles et en 3D ; dans le plan d'installation, les marques *USB* et *SPD* sont au-dessus du symbole, entre le mur et la prise. Une famille de base comme
*Prise de courant* ne contient que ce que partagent les familles qui reposent sur elle : elle n'a
pas de variante propre, n'est pas proposée dans le Centre d'insertion et figure sous
*Familles de base* dans l'éditeur de symboles. On y crée une nouvelle famille vide,
comme *Copie de cette famille d'appareils* ou comme *Famille d'appareils basée sur
celle-ci* ; *Supprimer* retire une famille propre après confirmation, une famille
intégrée est remise à son état intégré. Si la famille intégrée est plus récente que la
version de l'utilisateur, l'éditeur de symboles le signale et propose *Reprendre la
version intégrée* ou *Garder la mienne*.

Les prises sont encastrées ou en saillie (groupe d'options *Mode de pose*), avec ou
sans couvercle à charnière, IP44 ou IP55 (groupe d'options *Indice de protection* ; les
boîtiers IP55 sont gris). Un **préréglage** est une combinaison nommée d'une variante et
d'options d'une famille : la *Prise extérieure* des types F et E est en saillie avec
couvercle à charnière, IP55. Le centre d'insertion liste chaque préréglage sous sa
famille, et les propriétés d'un appareil proposent les préréglages de sa famille ; ils se
créent sur la *Page principale* d'une famille dans l'éditeur de symboles, à côté de son
nom, de sa famille de base, des textes proposés, des valeurs, des séries de produits et
des produits. Les appareils de l'ancienne famille *Prise de type F, extérieur / local
humide* sont lus comme type F avec ces options. Un appareil peut prendre une autre série
de produits que celle choisie par le projet pour sa famille (*Série de produits* dans ses
propriétés) : son article et la nomenclature la suivent. *Nouveau › Famille de base* crée
une famille sans variantes sur laquelle d'autres s'appuient (à choisir comme *Famille de
base* sur leur page principale) ; une famille intégrée fait partie du programme : elle ne
peut pas être supprimée, seulement réinitialisée après une modification.
La *Prise type E (FR/BE)* se trouve à côté du type F, avec une
broche de terre au lieu des contacts de terre latéraux ; les symboles de plan
d'installation de la CEI 60617 les dessinent de la même façon. L'éditeur de symboles
montre d'où vient une famille (intégrée, votre bibliothèque, le projet ouvert) et, dans
sa vue 3D, sur quoi la pièce est montée avec l'origine de son modèle : le rail de
montage TS35 là où l'implantation d'armoire la pose, ou le mur.

**Paramètres.** Une famille a des paramètres typés : un nombre (les prises d'une prise
multiple, 1 à 4 : à partir de deux, son symbole de plan d'installation porte un trait et le
nombre), des choix dont une seule valeur est prise (*Mode de pose* : encastré ou en
saillie, toujours un ; *Indice de protection* : aucun, IP44 avec couvercle à clapet, IP55
avec couvercle à clapet), des options oui ou non (chargeur USB, protection contre les
surtensions) et, en dernier, la série de produits. Le centre d'insertion et les propriétés
les montrent dans une liste défilante (champ numérique, case à cocher, choix), le menu
contextuel *Famille d'appareils* a un sous-menu par paramètre. Dans l'éditeur de symboles,
les options d'un paramètre forment un dossier de calques, ordonné en glissant à
l'intérieur ; un dossier dont les options se combinent a *S'excluent mutuellement*
désactivé. Un calque peut être répété pour chaque prise et grandir avec le nombre, et les
textes d'un symbole reprennent les valeurs de l'appareil : `{count}`, `{Degree of protection}`.
Le modèle 3D d'une famille est aussi une donnée : des corps
(pavés, cylindres, contours) placés depuis la référence de montage, chacun avec une
condition sur les paramètres, répété ou grandissant avec le nombre ; les prises en sont
faites, et la vue 3D de l'éditeur de symboles liste les corps d'une famille avec les
réglages de celui choisi. L'onglet *3D* du ruban ajoute un pavé, un cylindre ou une
extrusion, supprime, duplique et ordonne le corps choisi et règle comment il est combiné
aux corps d'avant (*Unir*, *Soustraire*, *Garder la partie commune* : exact pour toute
forme, un cylindre coupé comme le prisme à 24 côtés sous lequel il est dessiné) et combien
de fois il est là (*Une fois*, *Une fois par nombre*, *Grandit avec le nombre*). Les noms des
corps intégrés s'affichent dans la langue du programme, ceux de l'utilisateur tels quels. L'éditeur s'ouvre sur sa page d'accueil
*Bibliothèque* avec toutes les familles en arbre ; le chemin au-dessus du dessin
(*Bibliothèque › Prise › Prise de type F*) y ramène, *Vue de la famille* passe de
*Vue d'ensemble* à *2D* et *3D*, et les onglets du ruban s'appellent de même : *2D* seulement dans un dessin et *3D* seulement en 3D.

Le **centre d'insertion** liste les familles en arbre (chaque famille, puis celles qui
reposent sur elle, sous son nom ses paramètres : *Nombre de prises 1–4 · Indice de
protection · …*) et les place dans le schéma ; quand la vue du bâtiment est active
dans une salle, c'est aussi le centre d'insertion de la salle : les familles et les
articles qui vont sur ses murs (prises, interrupteurs, luminaires, chauffage, boîtes),
l'appareil de protection pour lequel les articles vont dans le schéma, la variante et
les options de l'article en cours de placement et le texte à son symbole ; un clic sur
le mur le place à sa hauteur de pose (*Insertion › Prises, interrupteurs, chauffage*
l'ouvre). Dans le schéma aussi, une famille en cours de placement montre le modèle 3D
de son article, sa variante et ses options avant le clic ; *Édition* ouvre la famille
dans l'éditeur de symboles.

L'**éditeur de symboles** (*Données de base › Éditeur de symboles*, ou *Modifier dans
l'éditeur de symboles* dans la base de propriétés) édite les familles et les symboles de
la bibliothèque de l'utilisateur et occupe toute la fenêtre tant qu'il est ouvert ; le
projet attend. Il a un ruban comme la fenêtre principale (*Famille d'appareils*,
*Bibliothèque*, *Édition*, *Dessin*, *Affichage*), le dessin au milieu, à gauche le volet
*Structure* et à droite le volet *Paramètres*. Les volets sont des
onglets comme ceux de la fenêtre principale : déplacés, partagés, flottants comme une
fenêtre dans l'éditeur (menu du volet *…*) et réancrés ; *Structure* se
ferme par la croix de son onglet et se rouvre depuis le ruban. *Structure* liste ce
que la vue montre : dans la vue 3D les corps du modèle, groupés par leur condition
(*Toujours* d'abord), chacun avec son icône, son nom et son type, dans un dessin ses éléments et points de connexion ; en dessous, un onglet ancré à part, le volet *Propriétés* montre les propriétés de ce qui est choisi. Un clic
dans la liste choisit l'élément dans la vue, un clic sur un corps dans la vue 3D le
choisit dans la liste (marqué en magenta, comme ce qui est choisi dans les dessins).

*Paramètres* montre chaque paramètre de la famille comme un dossier. Un **nombre** (les
prises d'un bloc de prises) a un minimum, un maximum, une valeur par défaut et le
décalage de chaque pièce suivante dans les dessins et dans le modèle 3D ; les variantes
des nombres en sont créées, elles ne sont pas enregistrées une à une. Un **choix** est
*exactement une* (toujours une de ses valeurs, celle par défaut si aucune n'est
choisie, comme encastré ou en saillie) ou *au plus une* (aucune ou une valeur, comme
l'indice de protection) ; ses valeurs sont les calques du dossier, déplacés seulement à
l'intérieur, ajoutés, renommés et supprimés là, et une seule peut être cochée. Le type
et la valeur par défaut sont affichés en gris à côté du nom du dossier (*Type de
montage · exactement une · par défaut : encastré*). Un **oui/non** est un calque (un
chargeur USB). *Nouveau paramètre* ajoute un nombre, un choix d'exactement une, un choix
d'au plus une ou un oui/non. Le calque de base *Graphique commun* est ce que montre
chaque appareil de la famille. Chaque carte montre son symbole de plan d'installation,
son symbole de schéma et son modèle 3D avec les valeurs affichées ; un clic sur l'image
3D l'affiche aussitôt. *Enregistrer la bibliothèque* conserve les modifications ;
fermer avec des modifications non enregistrées demande d'enregistrer, d'abandonner ou de
rester, et enregistrer des familles utilisées par le projet ouvert demande s'il faut les
y remplacer.

La vue d'ensemble d'une famille règle sur quoi ses appareils sont **montés** (mur,
plafond, sol, terrain extérieur, rail de montage, plaque de montage d'une armoire ;
construite sur une famille de base, elle reprend son montage) et le **point zéro** de son
modèle 3D : le point qui se trouve sur la référence de montage (pour un appareil
encastré, la surface du mur au milieu de la boîte ; x vers la droite, y vers le haut, z
hors du mur). La vue 3D montre le montage ; l'outil *Choisir le point zéro* montre et place le point
zéro, par un clic sur le modèle ou saisi dans son petit menu ; la vue a un cube de vue en
haut à droite, ses axes nommés x (rouge), y (vert) et z (bleu). La vue
d'ensemble liste aussi les familles construites sur la famille, chacune comme lien.

Comme **paramètres**, une famille est son nombre (`count`), chaque choix et chaque option
oui/non : `device_family` les liste avec leurs valeurs et leurs valeurs par défaut,
`set_device_variant` les prend comme `values` (`{"count": 2, "usb": true}`) ; un nouvel
appareil prend les valeurs par défaut. La bibliothèque de l'utilisateur garde un fichier
JSON lisible par famille et par symbole (`library/families/<key>.json`,
`library/symbols/<key>.json`, leur ordre dans `library/index.json`) ; une bibliothèque
d'une version antérieure est reprise au premier démarrage, et ses variantes de nombres
enregistrées deviennent le nombre. Chaque élément dessiné d'un symbole a un nom (`e1`,
`e2`, …) : ce qu'une option masque ou modifie y renvoie par ce nom et reste juste quand
des éléments sont réordonnés ou supprimés.

**Modifier une famille.** Le volet *Structure* à gauche liste en 3D les corps du
modèle et dans un dessin tous ses éléments, groupés selon le moment où ils sont dessinés
(*Toujours (graphique commun)*, chaque valeur, *Nombre > 1* ; un calque dessiné une fois
par pièce est marqué *par pièce*). En dessous, le volet *Propriétés*, un onglet ancré à part (la ligne entre les deux se fait glisser), montre les réglages de ce qui est choisi : d'un corps, d'un élément, sinon de
la valeur modifiée et du symbole. Là, un élément reçoit sa *Condition* : toujours, à
partir d'un nombre de pièces ou avec une valeur ; il va dans ce calque. *Paramètres* à
droite ne contient plus que les paramètres : chaque dossier est d'abord fermé et montre
le modèle 3D, le symbole de plan d'installation et le symbole de schéma de sa valeur par
défaut. La valeur par défaut d'un choix est sa valeur du bas (*au plus une* : ou aucune) :
les valeurs se construisent de bas en haut. *Supprimer le paramètre* supprime le
paramètre de la valeur choisie ; une seule valeur se supprime par un clic droit dessus
(*Supprimer la valeur*). Le dossier du nombre a le décalage de chaque pièce suivante par
dessin avec le menu *Calques par pièce*, qui coche les calques dessinés une fois par
pièce. La zone de dessin modifie, l'aperçu montre le résultat. La zone de dessin montre les éléments du calque ou de la valeur modifiés dans leurs couleurs et, avec *Afficher le contexte* (l'œil parmi les icônes en bas à droite de la zone de dessin), le reste de la configuration de base rayé gris et jaune, non sélectionnable (ce qui est répété par pièce rayé gris et turquoise en travers) ; les corps et éléments que la valeur modifiée change (avancés, agrandis, colorés, éléments modifiés d'autres calques) sont hachurés gris et violet et sélectionnables ; chaque élément d'un calque est montré quel que soit le nombre, les variables remplacées par les valeurs affichées (avec *Remplacer les variables* ; le champ du texte garde `{count}`), sans copies. En 3D elle montre les corps de même, les pièces suivantes d’un corps répété pâles (un clic sur l’une choisit le corps ; un clic touche ce qui est vu, aussi là où un corps d’une autre valeur le découpe), et avec *Afficher le montage* le mur ou le rail de montage, toujours transparent ; les outils *Sélectionner*, *Déplacer* (M, les flèches du corps choisi ; retour avec V ou Échap) et *Choisir le point zéro* sont dans le groupe *Outil* du ruban. *Aperçu* montre l'appareil tel qu'il est inséré, la configuration de base avec la valeur modifiée : son modèle 3D dans les deux tiers du haut, les deux dessins côte à côte dans le tiers du bas, aussi quand le panneau est réduit. Il flotte ou s'ancre à gauche ou à droite par le menu de son onglet, où il se ferme aussi ; ses icônes activent *Marquer l'héritage* (ce qui est repris rayé gris et jaune, ce que la valeur change hachuré gris et violet ; les mêmes motifs dans les images des cartes et sur la zone de dessin), *Marquer les répétitions* (rayé gris et turquoise en travers), *Remplacer les variables*, *Afficher le montage* et *Tourner avec la vue*, *Pièces* fixe le nombre de pièces de l'aperçu seul, le menu *Valeurs* montre toute combinaison de valeurs (*Toutes les valeurs* : chaque oui/non et la valeur du haut de chaque choix ; un choix d'exactement une valeur comme choix, d'au plus une avec *Aucun*, un oui/non coché ; *Comme la zone de dessin* revient à la configuration de base), et la légende n'apparaît que tant qu'une couleur est active. Son petit cube de vue se clique comme le grand. Les images des cartes dans *Paramètres* sont fixes : la configuration de base avec seulement cette valeur ; un clic sur une carte modifie la valeur. *Propriétés* montre l'élément choisi, sinon le calque modifié avec ses dessins, sinon une indication ; les réglages des symboles d'une famille sont dans sa vue d'ensemble. Le trait avec le nombre des prises intégrées est un calque à part (*Nombre > 1 (marque)*), qui n'est pas répété quand *Nombre > 1* est répété par pièce. Un paramètre entier se déplace avec les flèches de son en-tête ou en tirant sa poignée de six points ; les réglages d'une valeur, d'une variante ou du graphique commun sont dans le menu d'un clic droit sur sa carte ; le type et la valeur par défaut d'un paramètre sont écrits sous son nom ; les images de toutes les cartes commencent au même endroit. Le pas `piece` d'un élément répété par pièce, dans un dessin comme dans le modèle 3D, décale chaque pièce suivante de la largeur d'une pièce au lieu d'un pas propre ; il n'y a pas d'interrupteur propre pour cela. L'en-tête d'un dossier est gris comme les valeurs, ses valeurs ne montent et ne descendent qu'à l'intérieur, et un choix ne devient pas des valeurs chacune oui ou non. La couleur qu'une valeur donne à un corps (gris avec IP55) se règle dans les propriétés du corps pendant que la valeur est modifiée (*Couleur avec …*) et figure là sous *Modifié par des valeurs*. Une famille de base qui n'est pas placée ne montre pas de dessins dans ses images ; *Paramètres* indique que les familles construites sur elle reprennent ses paramètres et ses corps. Un corps ou un élément choisi dans la vue 3D ou le dessin est montré dans la liste de *Structure*. Les champs d'une taille, d'une position et d'un pas sont nommés x, y et z ; les noms des points de connexion sont écrits dans la couleur du texte. Le symbole du plan d'installation repose sur le mur à son point zéro, le haut vers le mur, montré sur la zone de dessin par une ligne hachurée *Mur* ; les lignes en pointillés du plan aboutissent à son premier point de connexion. Un dessin plus ancien se trouve à 4 mm du mur jusqu'à ce que *Point zéro sur le mur* dans la vue d'ensemble l'y déplace ; *Déplacer le point zéro de* le déplace encore (`draw_family` avec `zero`). Avec *Afficher le contexte*, la zone de dessin montre aussi les calques du nombre que la configuration de base omet, chacun avec le nombre à partir duquel il est dessiné ; un clic sur un tel élément édite son calque (*Nombre > 1*) et le choisit. Un double clic sur un élément hachuré de la zone de dessin le modifie dans la valeur éditée. La page de la famille fixe seulement combien de raccordements il y a, leurs noms et conditions ; chacun reçoit son point automatiquement, dans le symbole de schéma au-dessus de son coin supérieur gauche et sur le modèle 3D en haut à gauche de sa face avant. Les points sont listés dans *Structure* (*Points de connexion*), choisis là ou par un clic sur leur anneau en 3D et déplacés par leurs flèches ou en les faisant glisser dans le dessin ; ils ne sont pas supprimés, *Revenir à la place automatique* dans *Propriétés* en remet un. Seule la touche *Suppr* supprime, pas la touche retour arrière. Un corps créé pendant qu'une valeur est éditée appartient à cette seule valeur. Chaque réglage d'un corps peut dépendre de valeurs : *Modifié par des valeurs* dans ses propriétés liste les changements (couleur, position, taille) chacun sous sa condition, *Ajouter un changement par une valeur* en ajoute un, prérempli avec la valeur éditée ; un corps repris montre tous ses réglages sous *Tous les réglages du corps*. *Répéter* a aussi *Après les pièces* (décalé du nombre, le module parafoudre). Pendant la saisie d’un champ de texte du dessin ou d’un champ d’expression, les variables (`{count}`, les paramètres) sont proposées dans une liste en dessous, celles qui contiennent le mot tapé ; un clic en insère une. Ce qui est repris est marqué comme repris (jaune) même s'il est répété par pièce ; le turquoise ne marque que les copies dans l'aperçu. Une copie dont tous les corps sont supprimés a un modèle vide ; le mur autour d'un modèle est aussi grand que le modèle. En 3D les positions des
corps comptent à partir du point zéro, dont les axes sont montrés avec le modèle tant que *Choisir le point zéro* est actif, cachés par ses corps ; la vue se déplace avec le bouton du milieu de la souris et se zoome au pointeur ;
un corps choisi a des flèches selon x, y et z qui le déplacent quand on les fait glisser,
en s'accrochant aux points des autres corps, et *Choisir le point zéro* s'accroche aux
coins et aux milieux des arêtes et des faces. Les dimensions ne sont jamais en dessous de
zéro, le pas d'un corps peut être sa propre largeur, hauteur ou profondeur, *Sorti de* le
sort du mur (devant un boîtier en saillie), les conditions et les nombres sont vérifiés
pendant la saisie (le menu *+* liste les valeurs avec leur paramètre), et la boîte
d'encastrement ou en saillie est un corps de l'appareil comme un autre : elle peut être
dessinée ou omise, et le point zéro seul fixe où l'appareil se trouve dans le mur (la vue
de face omet ce qui est derrière la surface du mur). Le type E montre sa broche de
terre et le type F ses contacts de terre latéraux, en 3D et dans la bibliothèque.

**Couleurs (une règle).** Ce qui est propre au calque est dessiné tel quel ; ce qu'il reprend sans changement de la forme de base, de la variante sur laquelle il s'appuie ou de la famille de base est bleu (*reprise*), et la légende lit la même table que le dessin. Dans la forme de base rien n'est repris : ce que les valeurs affichées ajoutent ou modifient est vert. Le vert marque ce qui est modifié par rapport à l'hérité : ce que la valeur ou la variante éditée modifie (par son calque, une condition, son groupe ou une règle de même ; dans la forme de base, ce que les valeurs affichées modifient, comme le cadre qui grandit avec le nombre) et ce qu'une famille construite sur une autre a modifié de sa base ; *Structure* marque un tel élément ou corps (*modifié dans cette famille*). La carte d'une valeur compte tout ce que la valeur ajoute, modifie ou masque. La ligne au-dessus de la zone de dessin dit *Masqués par l'option : n*, *Masqués dans la variante X : n* ou *Masqués dans cette famille : n*. La suppression suit une règle sur chaque chemin (Suppr, menu, *Structure*, à chaque niveau, 2D et 3D) : dans la forme de base, ou ce qui n'existe que dans la valeur ou la variante éditée, est supprimé ; tout le reste y est seulement masqué (en Expert par *Visible : Non*), avec un message qui propose *Annuler*, *Supprimer entièrement* et *Retenir la décision*. Le gris (faces sombres, lignes et arêtes claires) ne sert que deux fois : pour les pièces suivantes de ce qui est répété par pièce (à partir de la deuxième pièce, en tirets, les lignes des interrupteurs aussi) et, avec *Montrer les invisibles en pâle*, pour ce qui n'appartient pas à la variante affichée ou y est masqué. La première pièce d'un raccordement par pièce (L1) appartient à la forme de base comme N et PE. La règle est la même sur la zone de dessin en 2D et en 3D, dans les images des cartes, dans *Autres vues* et dans la légende, à chaque niveau ; *Marquer les modifications*, *Marquer l'hérité* et *Marquer les répétitions* activent le vert, le bleu et le gris des pièces suivantes.

**Résultat, affichage et pièces suivantes.** *Résultat* (une icône en bas à droite de la zone de dessin) montre seulement ce que l'appareil a avec les valeurs affichées, tel quel : le contexte affiché, aucune couleur, rien en pâle ; à l'arrêt, les commutateurs sont comme avant. *L'affichage suit l'édition* est activé par défaut : la valeur ou la variante éditée est toujours affichée. Désactivé, la zone de dessin garde les valeurs choisies sous *Valeurs affichées* pendant qu'autre chose est édité, et une note au-dessus l'indique, avec *Suivre à nouveau l'édition*. Faire glisser une pièce suivante (2D ou 3D) change le pas de ce qu'elle répète : la pièce n est à n − 1 pas, donc le pas change du déplacement divisé par n − 1. Une variante qui repose sur une autre le dit sur sa carte et dans ses paramètres (*repose sur …*) ; cela se règle sous *Hérite de*. Supprimer un corps de la famille de base dans une famille qui repose sur elle le masque dans cette famille seulement ; la zone de dessin 3D l'indique, et *Ce que cette famille fait autrement que sa base* liste chaque corps masqué avec une flèche qui le montre à nouveau. Les dessins reprennent de même, élément par élément : une nouvelle variante commence sur la forme de base seule (aussi quand le dessin est créé), et *Hérite de* est le seul moyen de la faire reposer sur une autre. Supprimer un élément repris pendant qu'une variante ou une valeur est éditée le masque là (un message propose *Supprimer entièrement* et *Retenir la décision*) ; dans une famille qui repose sur une autre, dans cette famille seulement, la zone de dessin l'indique, l'aperçu le liste avec sa flèche (`show_family_element`, `remove_family_element` avec `on` `schematic` ou `plan`), et modifier un élément ne rend propre à la famille que celui-ci (vert) ; le compteur *n masqués* les compte aussi. Un dessin enregistré entier par une version antérieure reprend désormais élément par élément. Les commutateurs de l'affichage sont de petites icônes en bas à droite de la zone de dessin, en 2D comme en 3D, pas dans le ruban : *Afficher le contexte*, *Afficher le montage*, *Position sans les règles* (là où une règle déplace ou redimensionne un élément avec les valeurs affichées, sa position sans la règle est dessinée en pointillé), *Résultat*, *L'affichage suit l'édition* et *Autres vues* ; les couleurs se commutent à leur ligne de la légende (l'œil devant ; une couleur désactivée garde sa ligne). Un élément qu'une règle déplace ou redimensionne avec les valeurs affichées est dessiné et choisi là où la règle le place ; sa propre position, que ses champs et ses poignées éditent, est en tirets tant qu'il est choisi. Un texte tourné est encadré le long de ses lettres. Le point zéro d'un dessin est marqué là où ses règles le placent. Là où les fenêtres sont possibles (pas dans le navigateur), l'éditeur de symboles s'ouvre dans sa propre fenêtre ; fermer la fenêtre ferme l'éditeur. Couplée par le cadenas, l'image 3D des *Autres vues* suit la direction de la vue 3D, pas son zoom : chaque image est ajustée pour elle-même. La ligne sous la zone de dessin nomme l'outil, ce qui est modifié et l'étape suivante ; la souris et les touches sont dans l'aide (*Raccourcis*), comme les explications permanentes des volets. Passer d'Expert à un niveau inférieur montre en image combien de règles redeviennent des cartes de calques et combien restent des règles, en lecture seule avec un cadenas, chaque règle dans les couleurs de l'aperçu.

**Niveaux, conditions et nombre de pièces.** L’éditeur de symboles a trois niveaux, choisis en haut à droite de son ruban : *Simple* (la forme de base seule, sans paramètres), *Avancé* (par défaut : une valeur d’un paramètre est un calque qui montre, cache, ajoute et modifie des objets) et *Expert* (une condition propre sur chaque corps, élément et raccordement, `a|b`, `!a`, `count>1` et des constantes ; ce qu’Avancé ne peut exprimer y est affiché en lecture seule). Une famille s’ouvre au niveau dont elle a besoin. Pendant qu’une valeur est éditée, une barre violette au-dessus de la zone de dessin indique *Calque : IP55 · Les nouveautés et modifications ne s’appliquent qu’avec IP55* et un cadre violet entoure la zone de dessin ; ce que dessinent les autres calques est gris et pâle, ce que la valeur modifie vert, les pièces suivantes grises en tirets. Le nombre de pièces de–à est une propriété de la famille en haut de *Paramètres* (`set_family_pieces`) ; un corps ou un élément se répète *Une fois*, *Par pièce*, *Croît avec* ou *Après les pièces*, choisi dans ses propriétés, rangées dans l’ordre de leurs dépendances (la couleur seulement pour un corps ajouté). Le pas d’un corps et d’un raccordement est un nombre ou, choisi dans la liste sous le champ de chaque partie pendant sa saisie, un nom : `piece` (une pièce de l’appareil) et, pour un corps, `width`, `height` ou `depth` ; *Combien de fois* propose `count` et `count-1`, un repère ou un texte `{n}`, le numéro de la copie ; un raccordement ne croît pas. Une formule seulement affichée sous son niveau (*calculé*) a le lien *Modifier en Avancé* ou *Modifier en Expert*, qui y passe avec l’élément toujours choisi. Un raccordement a un potentiel, un sens, une tension et une section, repris de la famille de base tant qu’ils ne sont pas définis (*valeur propre*, retour avec la flèche) (`set_family_connection`) ; sur un rail les entrées sont en haut et les sorties en bas. Un point zéro peut ne valoir que pour une valeur (`set_family_zero`), corps et éléments peuvent former des groupes avec une condition (`set_family_group`), et `set_family_element` prend `when`, `repeat`, `offset` et `group`. Les outils *Sélectionner* (V), *Déplacer* (M), *Point zéro* (O) et *Raccordement* (C) sont au même endroit dans les onglets *2D* et *3D* ; les raccordements sont un anneau rouge avec leur nom en 2D et en 3D, et *Perspective* ou *Orthographique* changent la vue 3D, qui garde sa place quand les valeurs changent.

**Dialogues, messages et vérifications.** *Nouveau* demande dans le dialogue *Nouveau dans la bibliothèque* le nom de la famille et ce sur quoi elle se construit, rien ou une famille de la bibliothèque, dont elle hérite les paramètres, éléments et dessins. *Nouveau paramètre* demande en une fois le type, le nom, les valeurs (*+ Valeur*) et la valeur par défaut (`add_family_parameter` avec `values`, `keys` et `default`). Après qu’un élément est placé sur un autre calque ou qu’une valeur, une variante, un paramètre ou une famille est supprimé ou déplacé, un court message en bas à droite propose *Annuler*. La première fois que les calques, le nombre de pièces ou les conditions apparaissent, une carte avec la première phrase de leur aide dit ce qu’ils font ; *Compris* la masque pour de bon, *Plus dans l'aide* ouvre le sujet. La vérification *Familles d'appareils* (`device_families`) signale une condition qui ne nomme aucune valeur de la famille, deux valeurs d’un même choix exigées ensemble et donc jamais vraies, une valeur sans élément ni modification, un choix d’exactement une valeur sans valeur par défaut et un raccordement placé en dehors du modèle 3D ; l’éditeur de symboles les liste sous la structure comme *Problèmes* ou *Indications*. Une famille pour le mur ou le plafond ne montre le mur que pour la variante qui nomme le mur. `set_family_connection` prend `at_with` (les valeurs avec lesquelles vaut le point donné par `at` : le point ne bouge qu’avec elles) et `terminals` (combien de conducteurs sa borne reçoit).

**Groupes, vue d’ensemble et héritage.** Un élément répété par pièce sans condition reste dans la forme de base : pas de calque propre, pas de changement de mode. *Nouveau groupe* au-dessus de la liste des corps (ou *Nouveau groupe* comme calque d’un élément) crée un groupe visible avec la valeur éditée ; un clic droit sur son titre le renomme, définit quand il est visible ou le supprime, et un corps est mis dans un groupe dans ses propriétés. La recherche et les filtres *Tous*, *Avec la valeur* (avec ce que la valeur masque à la fin), *Avec une condition*, *Repris* et *Propres* réduisent la liste. La page de la famille a une *Vue d’ensemble des conditions* (chaque corps avec la forme de base et chaque valeur : ✔, –, vert si modifié) et, pour une famille construite sur une autre, *Ce que cette famille fait autrement que sa base*, chaque point avec une flèche qui l’annule. Pendant qu’une valeur est éditée, l’outil *Point zéro* définit le point zéro de cette valeur seulement (en saillie un autre qu’encastré), *Réinitialiser* lui redonne celui de la forme de base. L’aide de l’éditeur (*Aide* dans le ruban, ou le *?* à côté du niveau, de *Paramètres* et de *Structure*) a un sujet avec une image pour chacun de ces points.

**Familles intégrées, point zéro par valeur et groupes partagés.** Les dessins des familles d'appareils intégrées sont des dessins de l'éditeur de symboles (redessinés élément par élément avec ses opérations) ; un appareil d'une famille intégrée est dessiné avec eux, et la modification d'une famille part d'eux. L'interrupteur d'installation garde ses sept variantes. Avec l'outil *Point zéro* sur le calque d'une valeur, la valeur reçoit aussi dans le dessin son propre point zéro (en saillie un autre qu'encastré), marqué par un anneau et repris avec *Réinitialiser* ; `draw_family` le pose avec `layer_zero`. En *Expert*, le champ *Visible si* montre les valeurs par leur nom (un clic en retire une, *+* en ajoute une, *Clés* écrit la condition avec les clés). Le pas d'un élément répété par pièce prend le nom `piece` dans la liste sous son champ. Le pas d’un raccordement est gardé à part pour le modèle 3D et pour les dessins ; sa ligne dit pour lequel il vaut et montre l’autre. Les axes d’un champ de position, de taille ou de pas continuent à la ligne suivante dans un panneau étroit. En 3D la grille se trouve derrière le modèle, ses lignes passant par le point zéro ; les pièces supplémentaires dessinées pâles gardent leur contour. L’aide a une recherche et liste chaque touche des tables des commandes, des outils et des autres touches ; sa fenêtre, comme chaque fenêtre de l’éditeur, garde sa place et sa taille et fait défiler son contenu. Dans la structure, la recherche et les filtres sont au-dessus d’une ligne, les boutons *Déplier tous les groupes*, *Replier tous les groupes* et *Nouveau groupe* en dessous ; une ligne déposée dans la moitié inférieure d’une autre vient sous elle. Un groupe créé, renommé ou doté d'une autre condition en 3D ou dans un dessin l'est aussi dans les autres (*Nouveau groupe*, retrouvé par son nom). Les familles intégrées sont créées avec les seules commandes du plugin, comme une personne les dessine : peu de corps nommés dans des groupes, la prise de type E construite sur celle de type F, un modèle 3D pour chaque famille. `add_family_variant` ajoute une variante avec sa clé et son article, `set_family_variant` règle aussi l'article, `set_family_preset` prend la clé du préréglage et `draw_family` dessine un arc par trois points (`{"Arc": {"a", "m", "b"}}`) comme l'outil arc ; un paramètre créé avec un nom tire sa clé du nom. Le pas d'un raccordement dans un dessin accepte aussi `piece`. L'aide liste chaque variable dans ses pages *Conditions* et *Nombre de pièces et répétition*.

**Avancé et Expert, valeurs et leurs marques.** En *Avancé*, les valeurs sont des calques à droite : ce qui est dessiné, déplacé ou modifié pendant qu'une valeur est éditée vaut avec cette valeur, et *Suppr* masque un élément ou un corps de la forme de base avec la valeur (le message *Élément masqué avec IP55* propose *Annuler*). En *Expert*, il n'y a pas de calques à droite, seulement *Paramètres* et la *Vue d'ensemble des conditions* : une condition se règle dans *Visible si* et avec *avec …* à côté de la couleur, de la position et de la taille (une modification de ce champ sous la valeur). La forme de base est partout la carte du bas ; le champ *S'applique dans* et l'œil disparaissent. Un clic sur un élément gris d'un autre calque pendant qu'une valeur ou une variante est éditée le choisit seulement (aussi un clic sur lui dans *Structure* : la ligne reste) ; la première modification – un champ de ses propriétés, le glisser ou un double clic – en fait une modification de cette valeur ou variante : il est alors déplacé et édité comme un élément propre, et ses propriétés proposent *Supprimer la modification* et *Masquer avec IP55*. *Structure* marque un élément de la forme de base qu'une valeur modifie avec le nom de la valeur et un élément qu'elle masque avec *masqué : IP55*. Un clic droit sur un corps dans la vue 3D ouvre le même menu que dans *Structure* ; les menus de la zone de dessin et de *Structure* nomment l'élément et commencent par les mêmes boutons (dupliquer, supprimer, tourner, symétrie, *Mettre au premier plan* (Ctrl+Début) et *Mettre à l'arrière-plan* (Ctrl+Fin) tout en haut ou tout en bas de la pile, *Monter* et *Descendre* d'une place). Un corps qui soustrait est dessiné très transparent en rouge avec des arêtes en pointillés sur la zone de dessin. La vue d'ensemble des conditions indique ce qu'une valeur modifie d'un corps (couleur, position, taille). Une condition avec deux valeurs d'un même paramètre n'est jamais vraie : *Expert* le signale et propose *L'un ou l'autre* (a ou b) ; la carte d'une valeur qui ne dessine, ne modifie et ne masque rien indique qu'elle est encore sans effet. La taille d'une pièce est prise de la forme de base seule.

**Règles, autres vues, problèmes et cadre des fenêtres.** En *Expert*, chaque réglage d’un corps, d’un objet ou d’une connexion a *quand* à sa droite ; un clic ouvre la fenêtre de ses règles. En *Avancé*, le même *quand* ouvre la même fenêtre pour les règles d’une seule condition (une valeur d’un paramètre) ; une règle qui en dit plus y est seulement lisible. La marque des règles d’un réglage est une case jaune avec leur nombre, dans les propriétés et dans *Structure*. Une règle dit : tant que sa condition est remplie, le réglage a sa valeur. Une condition se compose par clics ou s’écrit en texte (`&&`, `||`, `!`, parenthèses, `==`, `!=`, `<`, `<=`, `>`, `>=`, les noms des paramètres et des variables telles que `count`, `width`, `height`, `depth` et `piece`). La valeur de base est en bas (*sinon*) ; parmi les règles remplies, la plus précise s’applique (celle qui restreint le plus de paramètres), entre deux aussi précises celle du haut, et la poignée change l’ordre. Une règle jamais remplie, ou sans effet parce qu’une plus précise s’applique toujours avec elle, est marquée, et la *Vue d'ensemble des règles* (*Aide › Règles*) liste toutes les règles de la famille en tableau (une colonne par valeur d’un paramètre, une valeur fixée par une règle dans sa couleur ; un clic sur une ligne mène à son réglage) avec ces indications. *Convertir les calques en règles* transforme les calques d’Avancé en règles ; en Avancé, ce que seul Expert peut exprimer est en lecture seule. Un point de connexion du symbole du plan (*Amorce de ligne*) peut avoir des règles comme toute connexion, le point zéro d’un dessin comme le point zéro du modèle. *Paramètres* a la liste *Valeurs affichées* avec un champ de recherche : elle choisit les valeurs que la zone de dessin et l’aperçu montrent et ne change rien à la famille ; *Autres vues* ne liste que les vues pas encore affichées. L’onglet *Problèmes ({})* et les indications sur la zone de dessin disent ce qui empêche de définir une famille (règles illisibles, conditions sans valeur, une connexion hors du modèle 3D) et ce qui n’est qu’une indication (une valeur sans effet). Toutes les fenêtres de l’éditeur ont le même cadre : fermer avec des saisies non appliquées demande *Appliquer*, *Abandonner* ou *Continuer la modification* (Entrée applique, Échap continue). Dans le dessin, en 2D et en 3D, un *Pas (mm)* et la grille fixent de combien un clic ou les touches fléchées déplacent la sélection (Maj : dix pas ; les points de connexion restent sur la grille de 4 mm), et *Accrocher à la grille* dans le menu de la grille d’un dessin active ou désactive l’accrochage ; l’outil *Point zéro* (O) fonctionne de même dans les deux. Commandes : `set_family_rule` (une règle sur `body`, `connection`, `group`, `zero`, `line_stub` ou un objet d’un dessin, `which` `zero` son point zéro), `family_rules`, `check_family_expression`, `set_family_level` et `family_problems`, qui liste ce que l’éditeur et la vérification du projet montrent ; `make_family_rules` (*Convertir les calques en règles*), `leave_out_family_drawing` (un dessin ou le modèle 3D omis) et `take_builtin_family` (retour à la famille intégrée, ou avec `keep` garder la version propre). La marque des règles est un petit signe d'embranchement à côté de chaque champ (en Avancé et Expert, en 2D et 3D) : rempli du nombre de ses règles quand le champ en a ; un clic crée une règle pour exactement ce réglage ou montre ses règles ; les réglages sans champ propre sont listés sous *Dépend des paramètres*. Les propriétés d'un élément ou d'un corps disent sous *Masqué dans* dans quelles valeurs ou variantes il est masqué, chacune avec un lien vers elle et *Y montrer à nouveau* ; un tel masquage n'apparaît pas une seconde fois comme condition. Les étapes d'une condition dans la fenêtre des règles s'annulent avec Ctrl+Z et se refont avec Ctrl+Y, puis les règles appliquées, comme toute autre modification. Un élément d'un autre calque choisi en 2D est marqué dans *Structure*, qui défile jusqu'à lui. La légende se trouve dans la zone de dessin en bas à gauche, en 2D comme en 3D ; un interrupteur de l'affichage qui ne peut rien y faire n'est pas montré, et *Remplacer les variables* est aussi un interrupteur de la zone de dessin là où un texte a des variables, le même réglage que dans *Autres vues*. Les poignées d'un texte tourné tournent avec lui ; activer l'outil *Point zéro* met fin à tout autre choix. Ce qui est dessiné ici et masqué dans une autre variante ou valeur est orange sur la zone de dessin, en 2D comme en 3D, avec une ligne de la légende qui l'active comme les autres couleurs ; *Résultat* le désactive aussi. Les choix de l'éditeur sont les champs de l'unique jeu : un choix dans une liste, plusieurs valeurs d'une liste (ce sur quoi un appareil est monté), une condition écrite sur plusieurs lignes.

### L'éditeur de familles en images

![L'éditeur de symboles avec la famille Prise de courant en 3D : Structure à gauche, le modèle au milieu, Paramètres à droite](../../images/symbol-editor-family.png)

1. Le **ruban** a les groupes de la famille (enregistrer, importer, exporter), la vue de la
   famille (aperçu, 2D, 3D), l'édition et l'aide ; les onglets *2D* et *3D* ajoutent les
   outils de la vue.
2. **Structure** liste les corps ou les éléments de la vue, groupés par leur condition ;
   **Propriétés** en dessous montre les réglages de ce qui est choisi.
3. La **zone de dessin** au milieu, avec le chemin de la famille au-dessus.
4. **Paramètres** montre une carte par valeur avec ses images ; un clic sur une carte
   édite cette valeur.

![Une valeur de la prise de courant éditée : le calque au-dessus du modèle, un élément masqué avec la valeur et le bouton pour le montrer à nouveau, la légende en bas](../../images/symbol-editor-value.png)

Pendant qu'une valeur est éditée, les nouveaux éléments et les modifications n'appartiennent
qu'à elle. La légende en bas de la zone de dessin nomme les couleurs : repris, modifié par la
valeur, répété par pièce et masqué par la valeur ; un clic sur une couleur l'éteint. La ligne
au-dessus du dessin dit ce que la valeur masque et propose *Les montrer à nouveau*, en 2D comme
en 3D. Un message après une suppression se place au-dessus de la légende. *Ctrl+Z* dans un
champ annule toute la saisie du champ.

![Le socle à fusibles NEOZED D02 de la famille Fusible en 3D : socle, collerette, capuchon à vis et indicateur par pôle](../../images/symbol-editor-fuse.png)

Chaque famille intégrée a un modèle 3D de son propre appareil : le fusible est un socle à
fusibles NEOZED D02 avec un capuchon à vis par pôle, ou un socle NH NH00 à NH3 (socle, deux
contacts, cartouche et poignée), le disjoncteur a sa manette, le disjoncteur différentiel son
bouton de test. Un appareil de plusieurs pôles construit un pôle et le répète selon le nombre de
pôles que sa variante apporte (*Nombre de pôles*), comme une prise répète ses prises. *Aide* dans le ruban, ou le *?* d'un
volet, ouvre l'aide de l'éditeur avec une recherche dans ses sujets.

## Éditeur de symboles et bibliothèques

Outre les symboles IEC, il existe des symboles NFPA / JIC
(40 : bobines, bobines de temporisation, contacts, contacts à fermeture et à ouverture
temporisées, contacts de surcharge, contacts principaux, boutons-poussoirs, arrêt
d'urgence, sélecteur, interrupteurs à pédale, de fin de course, à flotteur, de pression, de
température, de débit et de proximité en NO et NF, disjoncteurs, sectionneurs, fusibles,
voyants, avertisseurs, électrovannes, transformateurs de commande, moteurs, résistances en
zigzag et condensateurs à plaque courbe), des symboles fluidiques (ISO 1219 : pompes,
compresseur, moteur hydraulique, vérins à simple et double effet, distributeurs 3/2, 4/2
et 5/2, clapets anti-retour, limiteurs de pression, vannes à boisseau sphérique et
régulateurs de débit, régulateur de pression, unité de conditionnement, filtre,
accumulateur, refroidisseur, manomètre, réservoir, silencieux), des symboles unifilaires
/ de vue d'ensemble (renvois vers l'appareil, hors de la liste des réseaux) et des boîtes
noires / boîtes API. Des jeux nationaux pour la Chine (GB), la Russie et la CEI (GOST) et
le Japon (JIS) portent les lettres d'appareil de GB/T 7159 (`KM`, `KA`,
`QF`, `SB`, `HL` …), GOST 2.710 (`KM`, `KK`, `QF`, `SB`, `HL` …) et JIS C 0401
(`MC`, `MCCB`, `PBS`, `PL`, `THR` …), de sorte que les appareils placés sont numérotés
`-KM1`, `-MCCB1` ; ils sont dessinés comme les symboles IEC, que GB/T 4728 et JIS C 0617
adoptent (les proportions ESKD des dessins GOST ne sont pas reproduites). Le jeu suisse
(CH) dessine la borne, les bornes PE et N et la borne à quatre points de raccordement
avec un contour carré au lieu du cercle ; elles gardent la lettre `X` et se comportent
comme les bornes IEC dans les borniers, la numérotation et les rapports. Les symboles
personnels se dessinent dans l'éditeur de symboles (lignes, polylignes, polygones, arcs, demi-cercles, rectangles, cercles, textes,
champs de repère / d'étiquette, points de connexion sur la grille de 4 mm, fonction telle
que fonction principale, contact, borne, point API), ou se copient à partir d'un symbole
intégré ; ils sont enregistrés dans le projet et échangés sous forme de fichiers de
bibliothèque.

Un symbole peut avoir des **entrées** : des paramètres comme le nombre de prises ou l'USB,
chacun avec un type (oui / non, nombre, texte), une valeur par défaut et les valeurs
possibles. Dans l'éditeur de symboles, les points de connexion et les graphiques reçoivent
une condition sur celles-ci (`usb`, `outlets >= 2`) : ils sont présents tant qu'elle est
vraie, et un aperçu montre chaque combinaison. Les propriétés d'un symbole placé montrent ses
entrées sous forme de champs (commande `set_symbol_inputs`). Une modification conserve le
repère et les fils ; celle qui supprimerait un point de connexion avec un fil est refusée et
nomme le fil. Le symbole d'installation *Prise, 1 à 4 postes* dessine ainsi de une à quatre
prises, avec et sans USB et IP44. Le contrôle *Entrées des symboles* liste les entrées sans
valeur.

La liste des normes du projet décide de la façon dont les symboles livrés sont dessinés
(commande `set_standards`, aussi pour les seuls symboles avec `--kind symbol`) : avec `ch`
en tête, chaque borne est dessinée carrée ; avec `nfpa`, les bobines, contacts,
boutons-poussoirs, interrupteurs, disjoncteurs, fusibles, voyants, vannes, résistances et
condensateurs prennent leurs dessins NFPA. Les symboles placés restent tels quels et leurs points de connexion ne
bougent pas. Un symbole que la liste ne dessine pas est dessiné comme le dessine IEC, et
la vérification *Éléments de normes plus bas dans la liste* le nomme ;
`pin_library_item --kind symbol` garde un symbole dans une autre norme. GB, GOST et JIS
dessinent comme IEC ; leurs lettres d'appareil sont les schémas de codes lettres
GB/T 7159, GOST 2.710 et JIS C 0401. Le centre d'insertion ne propose plus les anciennes
clés des jeux nationaux et des symboles NFPA ayant un jumeau IEC (`gb_coil_km`,
`ch_term`, `nfpa_no`) : les pages qui les placent sont dessinées comme avant, et
`adopt_standard_keys` les réécrit en clés IEC et met leur norme en tête, tant que le
projet n'utilise qu'un seul jeu et que rien ne serait dessiné autrement.

Les **conventions américaines** sont désactivées dans un nouveau projet, qui est
métrique. *Fichier › Nouveau › Nouveau projet à partir d'un modèle* propose l'option *US :
pouces, symboles NFPA et barreaux d'échelle* (commande `adopt_us_conventions`) : les
longueurs, coordonnées et nouvelles cotes sont en pouces (propriété de projet *Unités
de mesure*), l'implantation affiche des pouces, les symboles NFPA passent avant les autres normes et les pages sans cadre
propre prennent le cadre *Tabloid échelle (NFPA)* (11 x 17 in). Ses lignes sont des
barreaux numérotés d'après la page, en descendant l'échelle de gauche puis celle de
droite : la page 20 a les barreaux 2001 à 2030 et 2031 à 2060, et les renvois et les
numéros d'appareils par position indiquent le barreau. Dans l'éditeur de cadres,
*Barreaux d'échelle* fait de tout cadre un tel cadre, avec le premier barreau (0 ou 1)
et le choix de faire commencer les numéros par la page. La bande de colonnes et la bande de
lignes ont chacune leur taille (*Bandes de colonnes / lignes* ; `strip` et `row_strip` de
`set_frame`) : les numéros de barreaux ont de la place sans que la bande de colonnes soit
haute.

**Une échelle à n'importe quel endroit d'une page** se place avec *Insertion › Texte ›
Barreaux d'échelle* et n'a pas besoin d'un cadre à échelle. C'est un texte qui figure à
chacun de ses barreaux, à partir du point cliqué vers le bas, et qui se sélectionne, se
déplace, se copie et se supprime d'un bloc. Ses propriétés donnent le premier barreau (un
numéro quelconque, une deuxième échelle peut donc continuer la première), le nombre de
barreaux, la distance entre eux et si les numéros commencent par la page ; `{rung}` dans le
texte est le numéro. Les renvois et les numéros d'appareils par position désignent un symbole
par le barreau à sa gauche : parmi les échelles à sa gauche compte la plus proche qui a un
barreau à sa hauteur, chaque barreau s'étendant jusqu'à la moitié de la distance au suivant.
À côté, au-dessus et au-dessous de toutes les échelles, le cadre donne l'emplacement comme
avant. Avec des échelles de 10 barreaux espacés de 20 mm au bord gauche (à partir de 1) et au
milieu (à partir de 11) de la page 20, une bobine à droite de l'échelle du milieu, à son
troisième barreau, est `/2013`. Une échelle n'est pas un appareil : elle n'a pas de repère et
ne figure dans aucune liste d'appareils. Ligne de commande / MCP : `add_text` et
`update_text` avec `rungs` (leur nombre ; 0 en fait un texte ordinaire), `rung_distance`,
`first_rung` et `rungs_after_page`.

**Modifier le symbole** dans le menu contextuel d'un symbole placé ou, pour le symbole
sélectionné, sous *Données de base › Symboles* ouvre l'éditeur de
symboles sur sa définition ; une modification de celui-ci vaut pour chaque placement du
symbole dans le projet.
Un symbole intégré se modifie sur une copie : **Copier le symbole dans le projet et le modifier** dans le menu contextuel le copie dans les
symboles du projet, dessine les symboles sélectionnés avec la copie et l'ouvre dans l'éditeur de symboles
(`copy_symbol_to_project`) ; ils gardent la définition de fonction du symbole intégré, de sorte que les vérifications, les rapports et
la simulation les traitent comme avant. Pour tous les placements à la fois, l'éditeur de symboles liste les symboles intégrés
que les pages utilisent : **Copier dans le projet et modifier les N placements** les dessine tous avec une seule copie, en une
seule étape d'annulation (`copy_symbol_for_all`) ; les placements sur des pages libérées, sur des pages qu'un autre
utilisateur détient et sur des pages qu'une section de travail retient restent inchangés ; l'éditeur dit avant combien une section en retient.
**Importer… › Dessin ou image (DXF, DWG, SVG, PNG, JPEG)…** importe un dessin (DXF, DWG, SVG) ou une image (PNG, JPEG) : un dialogue
demande sa taille (échelle, largeur ou hauteur ; les proportions restent) et s'il devient un nouveau symbole, nommé
d'après le fichier, ou s'ajoute au symbole ouvert. Une image devient une image, de 40 mm de large sauf autre choix,
un dessin ses lignes, formes et textes ; le coin supérieur gauche est le point
d'insertion, et les points de connexion se placent ensuite dessus. La commande
`create_symbol_from_image` fait de même (sauf pour DWG) avec une taille propre et des points de connexion
nommés (`pins` sous la forme `VIN:0,8;GND:40,8`, en mm depuis le coin supérieur gauche, y
vers le bas, sur la grille de 4 mm, chacun avec un nom et un point qui lui sont propres) ;
sa réponse indique ce qui manque encore au symbole. Les formes d'un dessin gardent
leurs couleurs, leurs épaisseurs et leurs types de ligne. Un fichier d'image peut peser jusqu'à 4 Mio.
**DXF :** *Exporter… › Le symbole sélectionné en dessin DXF* écrit le symbole entier
pour d'autres programmes de CAO : lignes, contours, cercles, remplissages et textes avec leurs
couleurs et épaisseurs de trait, un texte dynamique et chaque ligne d'un bloc d'attributs en texte
tel que `<LABEL>`, les points de connexion en blocs `OEC_PIN` avec des champs et les pontages en
lignes du calque `OEC_BRIDGE` ; ce qu'aucun objet d'un dessin ne contient, comme les conditions,
est gardé dans des champs masqués. Pour un symbole avec des images PNG ou JPEG, une boîte de
dialogue demande si elles sont écrites en fichiers à côté du dessin ou si le dessin est un seul
fichier avec des emplacements réservés. La boîte de dialogue propose aussi les **points de la
grille** autour du symbole, pour aligner des points de connexion dans le programme de CAO : ils sont
sur le calque verrouillé `OEC_GRID` et ne sont jamais relus. *Importer…*
relit un tel dessin, même modifié dans un programme de CAO, et le dessin de tout autre
programme comme graphique d'un nouveau symbole ; si le symbole ouvert contient des objets,
l'éditeur demande s'il faut y ajouter le dessin. Un dessin peut avoir jusqu'à 20 Mo et
50 000 objets.
**SVG :** *Exporter… › Le symbole sélectionné en dessin SVG* écrit le symbole pour les programmes de dessin
et les pages web, ses images dans le fichier. *Importer… › Dessin ou image (DXF, DWG, SVG, PNG, JPEG)…* relit un tel dessin comme symbole
entier, avec ses points de connexion et ses réglages, même modifié par un autre programme. Les textes à côté d'un
point de connexion sont sa désignation et ses champs ; les modifier modifie le point de connexion :
`DESIGNATION_SIDE` (`auto`, `left`, `right`, `above`, `below`), `CONTACT_DIRECTION` (`all` ou certains de
`up right down left`), `INTERNAL` (`yes`, `no`), `FLUID_PORT` (`none`, `supply`, `pressure`, `working`, `exhaust`,
`return`, `pilot`, `suction`, `leakage`, `measuring`, `passage`) et `WHEN` (sa condition). Un groupe copié est un
nouveau point de connexion. Inkscape montre les calques *Graphics*, *Bridges* et *Connection points* ; une ligne sur
*Bridges* d'un point de connexion à un autre est un pont. Avec *Points de la grille*, l'export ajoute la grille
sur un calque verrouillé, qui n'est pas importé.
Des autres dessins, les dégradés
viennent en contours ; la transparence, les filtres et les masques ne sont pas lus.
Un élément sélectionné montre des **poignées** comme les formes d'une page : les coins et
milieux des bords des rectangles, les coins des images (le rapport d'aspect est
conservé), les extrémités et sommets des lignes et polylignes, les extrémités et le milieu d'un arc, quatre points d'un cercle
pour son rayon. Sa **poignée de rotation** ronde le fait pivoter par pas de 15° (1° avec
Alt enfoncé) : les graphiques et images autour de leur milieu, les textes, champs et
blocs d'attributs autour de leur position. La largeur et la hauteur des rectangles et
des images et la longueur des lignes se saisissent dans ses propriétés.
Un rectangle, un polygone ou un cercle a un **contour** et un **fond**, chacun avec sa couleur ; le
contour a une épaisseur de trait, peut être en tirets et, sur une forme remplie, être omis. Tant qu'un
outil de dessin est choisi, les propriétés sont celles de ce qu'il dessine ensuite ; avec plusieurs
éléments sélectionnés, elles montrent ce que tous possèdent, et une modification s'applique à tous.
Le menu contextuel de la sélection change sa place dans l'ordre de dessin (**Ordre**) et l'aligne
(**Aligner**, **Répartir**) ; tant que rien n'est sélectionné, le volet montre les propriétés du symbole lui-même.
Une **image de l'article** (outil *Image de l'article*, deux coins de sa zone) réserve la
place de la photo produit d'un article du matériel, comme un champ celle d'un texte :
l'image de son article principal, de l'article à une position de sa liste d'articles ou
de l'article de la fonction. L'image remplit autant de la zone que son rapport
d'aspect le permet, centrée et droite, de sorte qu'un seul symbole montre n'importe quel
article sur une page de vue d'ensemble, de réseau ou de bus ; un article sans image
montre l'image de remplacement choisie, ou rien. Elle est dessinée sur la page et dans
les exports PDF et SVG (un export DXF en contient le cadre) et suit aussitôt une
nouvelle image de l'article.
Un symbole placé de la bibliothèque (un symbole personnel ou un symbole EPLAN importé)
peut être dessiné plus grand ou plus petit : **Échelle** dans ses propriétés (ou
`update_symbol` avec `scale`, 0,1 à 10) met à l'échelle ses graphiques et ses points de
connexion, tandis que ses textes gardent leur taille, afin que les symboles importés
s'accordent au dessin ; les fils à ses points de connexion suivent.
Un symbole placé peut être **remplacé** par un autre symbole de la bibliothèque :
**Remplacer le symbole…** dans le menu contextuel des symboles sélectionnés, ou le bouton
à côté du nom dans leurs propriétés, ouvre un sélecteur avec un aperçu de chaque symbole
qui convient, ceux de la même catégorie en premier et, sauf désactivation, ceux ayant
autant de points de connexion et de la même catégorie de fonction (des contacts pour un
contact) ; les symboles ayant plus de points de connexion et les symboles retirés ne sont
pas proposés ; une recherche avec `*` et `?` le restreint, un double-clic
ou Entrée remplace, tous les symboles sélectionnés en une seule étape d'annulation
(`update_symbol` avec `symbol`, `list_symbol_replacements` liste les symboles qui
conviennent). Son repère d'appareil, sa désignation (adresse API, numéro de borne), son texte de
fonction, les désignations de ses points de connexion, les propriétés placées et les
articles restent, et les fils à ses points de connexion suivent ceux du nouveau symbole
dans leur ordre. Un symbole de la bibliothèque prend l'échelle de l'ancien, sauf si sa
clé en donne une autre (`user:x@0.5`). Les points de connexion que le nouveau symbole
n'a pas laissent leurs fils ouverts ; une définition de fonction qui ne convient pas au
nouveau symbole est supprimée. Les potentiels, points d'interruption, jonctions et
graphiques ne sont échangés qu'avec des symboles de leur propre type, car leur
désignation nomme le réseau ; les boîtes d'appareil et les symboles dont le propre
symbole de bibliothèque manque ne sont pas échangés.
Un symbole qui ne doit plus être utilisé est **retiré** : **Retiré : n'est plus proposé pour de nouveaux placements** dans
ses propriétés dans l'éditeur de symboles (commande `retire_symbol_definition`, avec `retired` à false pour le proposer à
nouveau). Le centre d'insertion, ses favoris et Remplacer le symbole l'omettent, même si son nom exact est recherché ;
l'éditeur de symboles l'affiche toujours. Les pages qui le contiennent restent telles quelles et sont copiées et collées ;
une commande qui nomme sa clé le place, de même que les articles et macros qui l'utilisent. `list_symbols` ne le nomme que
pour sa clé ou son nom exact, avec `retired`. Un symbole retiré dans la bibliothèque maître l'est dans le projet à la
prochaine synchronisation ; une copie de ce symbole (*Dupliquer*) ne l'est pas.
**Supprimer** dans l'éditeur de symboles retire du projet un symbole qui n'est pas placé (commande
`delete_symbol_definition`). Si des articles du projet le nomment, par une fonction, comme symbole propre ou sur les plans
d'installation, l'éditeur les liste d'abord et demande confirmation ; la commande les liste dans sa réponse (`parts`). Les
articles gardent la clé, et le symbole intégré du type le remplace. Un nouveau nom (`rename_symbol_definition`) ne change
rien aux articles, qui nomment le symbole par sa clé.
**Remplacer tous les N symboles de ce type** dans ce sélecteur remplace tous les
placements de ce type de symbole dans le projet (un facteur d'échelle est ignoré),
chacun gardant son échelle, en une seule étape d'annulation (`replace_symbol_for_all`) ; les placements sur les
pages libérées, sur les pages verrouillées par d'autres utilisateurs et sur les pages qu'une section de travail retient restent
inchangés ; le sélecteur dit avant combien une section en retient.
Sans rien sélectionner sur les pages, le panneau **Remplacer des symboles en masse**
(ruban **Données de base**, groupe **Symboles**, ou **Affichage › Panneaux**) liste chaque
symbole placé dans le projet avec le nombre de ses placements (`list_symbol_types`). En
choisir un liste ses placements par page avec leurs repères et leurs textes de fonction,
tous cochés : **Aucun**, **Tous**, **Page actuelle seulement** et la case d'une page le
changent, **Afficher** mène à un placement. Les symboles qui conviennent à tous sont
proposés comme dans le sélecteur, et **Remplacer N symboles** dessine les placements cochés
avec celui choisi en une seule étape d'annulation ; les placements sur les pages libérées et
générées et sur les pages verrouillées par d'autres utilisateurs sont comptés et restent
inchangés.
**Placer dans une autre représentation** (menu contextuel d'un symbole sélectionné d'un
appareil, ou le ruban à côté de **Remplacer le symbole…**) dessine sa fonction une fois de
plus : le clic suivant sur une page place le symbole unifilaire d'un symbole multifilaire
(ou l'inverse), sur une page de vue d'ensemble le propre symbole de la fonction. Le nouveau
symbole affiche les données de la fonction (`place_function`) ; un refus (un type déjà
dessiné, une page qui ne l'admet pas) est affiché.
La valeur d'une ligne d'un bloc d'attributs peut être calculée : une **propriété de bloc**
du projet a un format. **Format…** (dans la ligne du bloc d'attributs, dans la **Base de
propriétés** ou dans le ruban) le modifie comme texte ou, dans l'onglet **Éléments**,
comme liste de ses parties et variables : chaque ligne a son champ, un choix de propriété
pour une propriété et des boutons pour la déplacer ou la supprimer ; **Ajouter une propriété**
ajoute une propriété comme nouvelle partie, et **Ajouter** propose textes, fonctions,
conditions, un **Texte de séparation** (dans un join) et variables. Les erreurs et les étapes
estimées s'affichent à chaque modification ; un enregistrement est une seule étape d'annulation.

Un format peut aussi définir une **liste**, par exemple les points d'E/S d'une carte ou les points de connexion d'un
appareil : il commence par `each point in connection_points`, et chaque ligne suivante est une partie d'une entrée
(`name: point.name`). Chaque entrée a alors ses propres textes (`user.points[2].name`). La grille des propriétés montre la
liste en une ligne qui s'ouvre sur ses entrées, et **Tout placer** sous **Placement des propriétés** place tous les textes en lignes à côté
du symbole. L'onglet **Galerie** de la **Base de propriétés** contient des formats prêts à l'emploi, comme un tableau des
E/S d'automate, une liste des E/S d'automate ou le câblage d'un appareil, avec un aperçu ; un format ne fait partie du
projet qu'après **Ajouter au projet**.

L'onglet **Définitions de propriétés** compte où chaque propriété utilisateur est utilisée et filtre la liste sur les
propriétés utilisées, inutilisées ou obsolètes. **Rechercher les utilisations** liste les objets qui ont une valeur et
les formats, éléments de bibliothèque, paramètres et révisions qui nomment la propriété ; **Afficher** va à un objet sur
sa page. **Supprimer les inutilisés** supprime exactement les propriétés que rien n'utilise, en une seule étape
d'annulation ; une propriété utilisée ne peut pas être supprimée. Une propriété marquée **Obsolète** garde ses valeurs
et les affiche, mais n'est plus proposée pour un nouvel usage.

Le texte de fonction ne contient que ce qui a été saisi. **Texte de fonction automatique** montre ce texte et, là où rien
n'a été saisi, ce que donne un format ; sans format, c'est le texte de fonction de chemin de la colonne. **Format du texte
de fonction automatique** se fixe pour le projet, dans une définition de fonction ou pour une seule fonction. Avec
`connection_points.signal_target`, il suit le signal à travers les bornes, les connecteurs et les points d'interruption,
aussi vers d'autres pages, jusqu'au premier appareil qui l'interrompt : une entrée d'automate montre alors le texte de son
capteur. `enter_automatic_function_texts` saisit les textes là où il n'y en a pas, pour qu'ils restent quand le circuit
change.

L'éditeur de symboles montre aussi les entrées d'une liste : choisissez-en une pour une ligne d'un bloc d'attributs, et
**Répéter** copie les textes, cadres et lignes sélectionnés pour les entrées suivantes, comme ci-dessous pour les points
d'E/S. **Position comme renvoi** est l'emplacement d'une fonction aussi court qu'un renvoi sur la page qui le montre
(`/4.2`).

Le symbole d'une carte d'API ou sa vue d'ensemble peut montrer les points d'E/S de l'appareil : **Adresse du point
d'E/S [n]**, **Description du point d'E/S [n]** et **Emplacement du point d'E/S [n]** sont l'adresse, le texte de
fonction et le renvoi du n-ième point, triés par adresse. Ils suivent les points, où les valeurs se modifient ; un
numéro pour lequel la carte n'a pas de point ne montre rien. Un symbole qui porte toutes les voies d'une carte montre
à la place l'adresse et le commentaire de sa n-ième voie, sans emplacement. L'emplacement est un lien vers le point :
Ctrl + clic dans l'éditeur, un clic dans le PDF. **Ajouter les textes d'un point d'E/S** (menu contextuel de l'éditeur
de symboles) place les trois textes du point suivant. Quand ils sont sélectionnés, **Répéter** sous **Points d'E/S**
copie la sélection, cadres et lignes compris, pour le nombre de points et à la distance indiqués.

## Contribuer un symbole

Les symboles livrés sont des fichiers de bibliothèque du code source, un fichier JSON par symbole dans le dossier de
sa norme : `crates/openecraft-model/library/<standard>/symbol/` (`iec`, `nfpa`, `ch` ou `general`). À l'exécution, ils sont
en lecture seule ; un projet en modifie une copie. Un nouveau symbole livré est un tel fichier, son numéro d'article
et les traductions de son nom ; il ne demande aucune modification du code Rust :

1. Dessiner le symbole dans l'éditeur de symboles d'un projet et l'y vérifier (points de connexion sur la grille,
   fonction, lettre d'identification).
2. **Exporter comme symbole livré…** sous ses propriétés : choisir la norme, la clé (par défaut : la clé sans
   `user:`), la catégorie du centre d'insertion et, pour un appareil, le modèle de fonction (par défaut : celui du
   symbole intégré qu'il copie), puis **Exporter…**. Le fichier est celui qu'un dossier de projet écrit pour le
   symbole sous cette clé, sans sa bibliothèque ni sa clé de tri.
3. Placer le fichier dans le dossier de sa norme. Le fichier d'ordre `symbol.order.json` à côté peut rester tel quel :
   un symbole qu'il ne nomme pas vient après ceux qu'il nomme.
4. `cargo run -p openecraft-model --example number_items` donne au symbole son numéro d'article figé, une ligne ajoutée
   à `crates/openecraft-model/src/item_schemes/symbols.tsv`.
5. Ajouter le nom du symbole avec ses traductions allemande, française et espagnole à un fichier de catalogue
   (`crates/openecraft-i18n/src/catalog/common/required.tsv`) et lancer `cargo run -p openecraft-i18n --example tidy`.
6. Ouvrir une pull request avec ces changements ; `cargo test` vérifie le fichier (canonique, nommé d'après sa clé,
   dans le dossier de sa norme), son numéro et son nom.

La ligne de commande fait de même :

```
openecraft-cli -p plant export_symbol_file --key user:acme_lamp --folder crates/openecraft-model/library --standard iec --category loads --function_kind Signal
```

Une clé qu'un symbole livré a dans d'autres normes donne un autre dessin de celui-ci dans la norme choisie, comme le
sont les bornes suisses carrées de `ch` : il garde les points de connexion de la clé (les mêmes repères aux mêmes
endroits), son modèle de fonction et sa classe, afin qu'un projet qui change de norme garde ses liaisons, et il garde
le numéro d'article de la clé. Sont refusés une clé que la norme choisie dessine déjà, dans `general` une clé qu'une
autre norme dessine (Général contient les symboles qu'aucune autre norme ne dessine), une ancienne clé d'un jeu
national ou de NFPA, un symbole avec des problèmes que l'éditeur affiche, la catégorie *Symboles utilisateur* et un
symbole d'appareil sans modèle de fonction.

Les fichiers sont la seule source des symboles livrés : un symbole livré se modifie dans son fichier, et c'est de là
que son nom est vérifié par rapport au catalogue et aux polices. Les anciennes clés des jeux nationaux et de NFPA
(`gb_coil_km`, `ch_term`, `nfpa_no`) sont listées dans `symbol.aliases.json`, à côté du dossier de la norme dont
elles nomment le dessin.
