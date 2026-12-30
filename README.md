# Decompii

Un lanceur pour tes jeux Nintendo 3DS, GameCube, Nintendo 64, NES, Super Nintendo, Game Boy, Master System et Mega Drive **recompilés en natif** avec
[ctrnative](https://github.com/zeranemesis/ctrnative), [dolnative](https://github.com/zeranemesis/dolnative),
[ultranative](https://github.com/zeranemesis/ultranative), [gb-recomp](https://github.com/zeranemesis/gb-recomp),
[nes-recomp](https://github.com/zeranemesis/nes-recomp), [snes-recomp](https://github.com/zeranemesis/snesnative),
[segamark3native](https://github.com/zeranemesis/segamark3native) et [mk-1601native](https://github.com/zeranemesis/mk-1601native), et pour tes jeux Steam.
Écrit en Rust. Aucun émulateur, et aucun moyen d'en ajouter un.

Decompii ne contient ni jeu ni BIOS : il te faut tes propres copies.

## Démarrer

Télécharge `Decompii-installation-x64.exe` dans les [Releases](https://github.com/zeranemesis/Decompii/releases) et lance-le
(Windows 10 ou 11, 64 bits). L'exécutable n'est pas signé : Windows peut demander une confirmation. Il propose de s'installer
pour toi seul, sans droits d'administrateur, dans `%LOCALAPPDATA%\Programs\Decompii` : menu Démarrer, raccourci sur le bureau
si tu veux, et désinstallation depuis **Paramètres → Applications** de Windows. Une case le lance aussi **au démarrage de
Windows**, caché près de l'horloge ; elle se change ensuite dans **Réglages → Lancer au démarrage de Windows**. Tu peux aussi
continuer sans installer : `Decompii-windows-x64.zip` contient le même programme, à poser où tu veux.

La désinstallation demande si elle efface aussi tes réglages, ton Mii et tes amis. Dans tous les cas, tes jeux, tes captures et les copies de
tes sauvegardes restent.

Ensuite il se met à jour tout seul : la nouvelle version, vérifiée par son empreinte et signée par son auteur (les moteurs aussi : `moteurs.txt`), s'ouvre au démarrage suivant ou tout de
suite avec le bouton en haut de l'écran, et ses nouveautés s'affichent une fois. Sans installation, garde-le dans un dossier à toi,
pas dans `Program Files`, où il n'a pas le droit d'écrire.

Ses moteurs aussi se mettent à jour seuls, jamais pendant une partie. **Réglages → Mises à jour automatiques** coupe tout :
les nouvelles versions sont alors seulement annoncées, et s'installent depuis **Réglages → Moteurs**.

Pour le compiler toi-même : `cargo run --release`.

Au premier démarrage, Decompii te guide pour créer ton Mii, puis :

1. **Réglages → Moteurs** : installe ctrnative (3DS), dolnative (GameCube), ultranative (Nintendo 64), gb-recomp (Game Boy,
   Color et Advance), segamark3native (Master System), mk-1601native (Mega Drive),
   nes-recomp (NES), snes-recomp (Super Nintendo), ou tous.
2. Choisis le dossier où sont déjà tes copies : Decompii le demande en installant un moteur (ensuite, **Choisir mon dossier** à l'accueil, ou **Réglages → Mes dossiers de jeux**) : rien
   n'est copié ni déplacé. Tu peux en ajouter plusieurs. Sinon, dépose-les dans le dossier de Decompii (**Réglages → Dossier
   par défaut**).
3. Choisis un jeu, puis **Jouer**. Le premier lancement d'un jeu 3DS ou GameCube le traduit et le compile, ce qui prend
   plusieurs minutes ; une cartouche Nintendo 64 démarre en quelques secondes.

Pour la 3DS, il faut Python 3 et LLVM (clang) ; la page Moteurs dit ce qui manque. Les autres moteurs n'ont besoin de rien :
dolnative apporte ses outils. Les disques `.rvz` et `.wia` demandent Dolphin, pour son convertisseur.

Sur PC, Decompii compile les jeux d'avance dès qu'il les trouve : un à la fois, en basse priorité, favoris et derniers joués
d'abord. Lancer un jeu arrête tout ; la suite reprend quand il se ferme. Rien ne se compile sur batterie, ni s'il reste moins de
10 Go (sauf pour les cartouches, qui ne prennent presque rien). **Réglages → Compiler les jeux d'avance** montre où il en est et le coupe.

Tant qu'une compilation tourne, une carte en bas à droite montre le jeu, l'avancement et le temps restant. Il vient de ce qui est
déjà compilé ; avant cela, de la durée habituelle de ce moteur sur ton PC.

Un jeu copié dans un de tes dossiers, ou retiré, change la liste en quelques secondes, sans rien relancer ; ses musiques suivent.

## Ce qu'il fait

| Onglet | Contenu |
|---|---|
| Accueil | Reprendre, joués récemment, favoris |
| Mes jeux | Tuiles à la forme de la jaquette, tri et recherche |
| Mods | Ceux de GameBanana pour tes jeux : images, description complète, taille avant de télécharger, installation, activation, suppression ; place prise et libre, nettoyage, autre disque |
| Juke-box | Les musiques enregistrées dans tes jeux, à la suite ou au hasard, avec leur volume |
| Pass | Pass de combat gratuit : XP en jouant et avec les succès, défis du jour et de la semaine, 36 récompenses (couleurs, cadres, titres, fonds animés, chapeaux de Mii) sans date limite ; des points pour une boutique de thèmes et 40 pin's à collectionner |
| Album de captures (PC) | Tes captures, rangées par jeu, avec celles que prennent les moteurs et Steam ; dessine dessus et envoie-les à un ami, mets-en une en fond d'écran ou sur ton accueil |
| Amis | Ajout par code, messages, dessins et coucou, réponse depuis la notification, Mii sur la jaquette du jeu en cours ; profil de chacun : carte décorée avec le pass (cadre, titre, couleurs, fond animé), derniers jeux et derniers succès ; visite de son accueil quand sa porte est ouverte |
| Réglages | En sept rubriques : affichage et son, jeux et manette, moteurs (installation et mises à jour depuis GitHub), stockage (place restante, place prise par jeu, libération de ce qui se refabrique), sauvegardes, en ligne, système |

Sur un petit PC (quatre cœurs logiques ou 8 Go de mémoire au plus), un **mode léger** s'active tout seul : fond immobile et moins de
mémoire. Il se change dans **Réglages → Affichage et son**.

**Gagner de la place** : sur PC, les jeux compilés d'avance sont compressés par Windows (environ trois fois moins de place), et
un bouton dans **Réglages → Stockage** fait de même pour tes copies, qui restent identiques. Sur Android, il retire le vide à la
fin des cartouches 3DS.

**Archiver un jeu** : sur PC et sur Android, un bouton par jeu dans **Réglages → Stockage** remplace ta copie, quelle que soit la
console, par une archive `.gcnc`, faite avec [gcnc](https://github.com/zeranemesis/gcnc), compris dans Decompii. Mesuré sur un jeu
de chaque : 1 460 → 827 Mo (GameCube), 537 → 341 Mo (3DS), 12,6 → 6,2 Mo (Nintendo 64), 1 → 0,4 Mo (Game Boy Color). Un jeu dans un `.zip`
en est sorti puis archivé, et le `.zip` supprimé ; il revient décompressé, avec ses sauvegardes. Les petites notices qu'il contenait (`.txt`, `.nfo`…) partent avec lui. Un `.zip` qui contient autre chose qu'un
seul jeu reste tel quel. Les copies `.rvz`, `.wia`, `.gcz`, `.7z` et les jeux Steam n'ont pas ce bouton. La copie n'est supprimée qu'après relecture complète de l'archive ; le jeu
reste dans la bibliothèque, et le lancer restaure d'abord sa copie, identique à l'octet près. Decompii demande une seule fois, à la première ouverture ou après la mise à jour, s'il peut archiver tout
seul les jeux pas lancés depuis un mois ; sans un oui, il ne le fait jamais. Le disque converti d'un jeu GameCube délaissé part aussi : dolnative le
refait depuis la copie au lancement suivant, et Decompii le garde si l'outil nécessaire (Dolphin, 7-Zip) n'est plus là. Le choix se change dans **Réglages → Jeux et manette**.

Au lancement, le boîtier du jeu s'ouvre et son disque d'origine descend dans la fente (une carte 3DS s'enclenche).
Jaquettes et disques viennent de [GameTDB](https://www.gametdb.com), à partir du seul code du jeu, et les boîtes Nintendo 64,
Game Boy, Master System et Mega Drive des [images de libretro](https://github.com/libretro-thumbnails) ; **Réglages → Images en
ligne** coupe ces demandes.

En option, la page d'un jeu (**Modifier**) propose aussi les icônes et les jaquettes d'[iiDB](https://iidb.iisu.network), la banque
d'images d'iiSU. Chacun y met **sa propre clé**, à copier depuis son profil sur leur site, dans **Réglages → Affichage et son** :
Decompii n'en fournit aucune, la garde chiffrée sous Windows, et ne l'envoie qu'à iiDB. Une recherche ne part que pour le jeu dont tu ouvres
la page. Les images restent à leurs auteurs ; Decompii n'est ni affilié à iiSU ni approuvé par eux.

Sans jaquette en ligne, un jeu prend une image rangée à côté de lui (`Jeu.png`, ou `images/Jeu-image.png` comme Recalbox et Batocera),
l'écran-titre de la cartouche, ou son icône.

Les jeux **Steam** installés apparaissent tout seuls, avec les jaquettes que Steam a déjà téléchargées ; seules celles qui
manquent sont demandées à ses serveurs. C'est Steam qui les lance, les met à jour et règle leur plein écran : Decompii suit le
temps de jeu et prévient tes amis. Un jeu installé pendant que Decompii est ouvert apparaît quand sa fenêtre est rouverte.

Les jeux recompilés s'ouvrent en plein écran. Pour revenir à une fenêtre : F1 puis « Plein écran » dans un jeu
GameCube, F11 dans les autres. La fiche d'un jeu en cours permet de l'arrêter : sa fenêtre est d'abord priée de se fermer, et l'arrêt forcé n'est
proposé que s'il ne répond pas. **Voir le journal** ouvre ce que le moteur a écrit à la dernière partie, utile après un plantage.

## Langues

Decompii suit la langue du PC ou du téléphone : français, anglais, allemand, espagnol, italien, néerlandais, portugais, russe,
japonais, coréen, chinois simplifié et traditionnel ; l'anglais sinon. Les titres des jeux 3DS suivent aussi, quand la cartouche
les a. Une traduction à corriger : `langues/<code>.txt`, une ligne par texte, dans l'ordre de `langues/fr.txt`.

## Personnaliser

**Réglages → Personnaliser** se parcourt page par page. **Thèmes** : dix-huit fournis, en vignettes, et ceux achetés à la boutique du Pass. Un
thème change tout l'accueil (couleurs, fond, disposition, forme des cases, curseur, sons), ou seulement son allure si tu
préfères ; tes jeux et leur rangement ne bougent pas. **Enregistrer** garde les tiens (douze, qui
gardent aussi ton image et tes musiques de menu ; choisis-en un pour le renommer, le supprimer ou l'offrir à un ami en
ligne, sans image ni musiques). **Couleurs** : clair, sombre ou comme Windows, huit couples de couleurs
(et ceux gagnés dans le pass), ou n'importe quelle couleur par le nuancier ou son code `#RRGGBB`, et une teinte pour les
fonds et les panneaux ; une couleur illisible est ajustée. **Jeux cultes**, en haut de cette page : seize thèmes qui
refont aussi les panneaux, les boutons, la barre du bas, les icônes et le curseur. Leur décor est dessiné ; pour voir tes propres
images, crée un dossier `univers` à côté des données de Decompii (ou de `decompii.exe`), avec `00 Nom.jpg` pour le décor du premier
thème et `00 Nom.png` pour son logo, puis `01`, jusqu'à `15`. Decompii n'en fournit aucune. **Ouvrir un pack…** prend un pack de thème (`.zip` ou `.ibxpack`, le
format de [Kame](https://github.com/atzski/Kame)) : son fond, ses sons et sa musique en `.wav` ou `.mp3`, sa police et son
curseur ; ses icônes de console ne sont pas reprises. Les couleurs des menus sont tirées de ce fond, et une petite image de console
garde ses pixels nets. Decompii ne fournit aucun pack. Quitter ce thème rend ta police, ta
musique et ton curseur. **Fond** : jaquette du jeu choisi ou d'un jeu au hasard,
couleurs, seize décors dessinés (ciel, océan, nuit étoilée, galaxie, néon, pois, damier, cœurs…) ou ta propre image, plus
ou moins nette et voilée, animé ou immobile. **Accueil** : disposition, forme et cadre des icônes, noms, contenu.
**Interface** : taille de 85 à 116 %, curseur, curseur de la souris (dessiné, ou ton image), police (celle de Decompii, du système, ou la tienne en `.ttf` ou `.otf`),
animation du boîtier. **Sons** : clochette, bulle, bois, rétro ou les tiens, leur force, à part de celle des jingles, et ta propre musique de menu.
**Mes accueils** : garde plusieurs accueils et passe de l'un à l'autre ; **Enregistrer celui-ci** en fait un fichier à
partager, **Ouvrir un accueil** en ajoute un sans toucher aux tiens. Ce fichier ne contient ni tes jeux ni tes
programmes. Chaque choix s'applique aussitôt. Ton image est copiée dans le dossier de
Decompii (`fond.jpg`, `fonds/`) et ne part nulle part.

### Ton accueil, à ta façon

L'accueil est une grille d'icônes qui défile de côté, comme sur une console portable : **−** et **+** (ou Début et Fin)
passent de une à six rangées. Chaque jeu 3DS a sa vraie icône, lue dans sa ROM ; à une ou deux rangées, c'est la boîte
entière. Le bandeau du haut montre le jeu choisi et, pour un jeu 3DS, sa bannière animée avec son jingle (sur la Thor, l'écran du
haut s'en charge) ; les widgets choisis sont à sa droite. Les disques GameCube (`.iso`, `.gcm`, `.rvz`, `.gcz`) montrent
leur bannière dans la grille, et en grand dans le bandeau avec l'éditeur et la description du disque ; un disque dans
un zip est lu une fois, en arrière-plan. Un jeu Steam y montre son image large et son logo.
**Réglages → Personnaliser → Grille** : icônes ou jaquettes, bandeau, raccourcis (consoles, Big Picture, ajouter un
dossier) parmi les jeux. Au-dessus, six accueils au choix : la **grille**, les
**chaînes** (des cases larges par pages, l'heure en grand en bas), les **pages d'icônes**, la **croix** (consoles, favoris et
dossiers sur une ligne, leurs jeux dans une colonne ; **Modifier** y ouvre la grille), les **rubriques** et le **défilement**.
**Big Picture** suit l'accueil, ou garde le défilement.

Le bouton **Affichage**, en haut de l'accueil, change la disposition et la taille en un appui, en Big Picture aussi ; dans **Jeux**,
**−** et **+** changent la taille des jaquettes. Un **appui long** sur une icône (souris, doigt, bouton A ou Entrée tenu) la prend
pour la déplacer, sans ouvrir le mode édition ; relâchée sans avoir bougé, elle l'ouvre.

En mode édition (**Modifier**, ou R / Y à la manette), choisis une icône puis sa nouvelle case, ou fais-la glisser à la
souris ou au doigt : n'importe quelle case, même vide ou plus loin. Posé sur un dossier, un jeu y entre.

- **Ajouter**, ou une case libre : une image ou un GIF, un titre, le dernier jeu, un dossier qui se remplit seul (joués
  récemment, favoris), une étagère où défilent tes boîtes, un jeu au hasard, un raccourci vers un menu, un widget, un
  dossier à toi, ou un programme du PC ;
- **⋯** sur une case (ou T, Start à la manette) : sa taille, de 1 × 1 à 6 × 4, son image, sa couleur ; pour un jeu, icône,
  boîte, jaquette ou ta propre image, et une autre jaquette parmi celles trouvées en ligne. Chaque case a aussi sa forme,
  son mouvement (respire, flotte, reflet) et son opacité ; un jeu ou une console se renomme. **Même allure pour toutes** les
  donne aux cases de la même sorte ;
- **Tuiles de personnages** : 38 visages en gros plan, dans un liseré à la couleur de leur console. Sur la page d'un jeu de l'accueil (Modifier), une tuile
  devient son icône ; celles qui lui vont viennent d'abord. Dans **Ajouter**, elle tombe en décor sur l'accueil, en 2 × 2 au départ. Decompii ne contient que les cadrages : l'image est prise
  sur la jaquette, dans la banque publique, sur l'ordinateur du joueur.
- **Dessiner…** ouvre l'atelier : une image de 16, 32 ou 64 pixels de côté, à la souris, au doigt ou à la manette, à partir
  de rien, d'une image ou de la jaquette ; elle se retouche plus tard ;
- **Défaire** (ou Ctrl + Z) revient en arrière, jusqu'à trente fois, tant que tu n'as pas terminé.

**Jeux et tuiles** choisit ce qui apparaît dans la grille. La croix (ou F / X) retire une icône ; un dossier défait rend
ses jeux.

**Réglages → Personnaliser → Disposition** revient à l'accueil en rubriques. **R** (Y à la manette), ou **Réglages →
Personnaliser → Ranger**, y ouvre le mode édition. Les tuiles frémissent :

- **déplacer** : prends une tuile avec Entrée ou en la faisant glisser, pose-la ailleurs ; Échap annule, puis termine ;
- **retirer** : la croix sur la tuile, ou F (X à la manette) ;
- **taille** : les barres sur un jeu ou un widget, ou T (Start à la manette) : petit, moyen, grand ;
- **ajouter** : la tuile + au bout de chaque rubrique ouvre sa page, où l'on coche les jeux ou les widgets à montrer ;
- **Nouvelle rubrique** : une rubrique à toi, nommée, avec les jeux que tu veux.

Chaque rubrique a son bouton **Modifier** : nom, fond (une couleur ou ta propre image, copiée dans `fonds/`), titre affiché
ou masqué. Les rubriques montent et descendent avec leur bouton. « Joués récemment » suit tes parties. Dans Mes jeux, ton
ordre devient le tri « mon rangement », que Big Picture reprend.

### Mettre les gros dossiers ailleurs

Facultatif : **Réglages → Dossiers du disque** déplace jeux compilés, disques convertis et mods, par exemple sur un autre
disque. Un lien reste à leur ancienne place, donc les moteurs et leurs menus continuent de les trouver. Les sauvegardes ne
bougent pas. Pour tes copies de jeux, seul le dossier change : les fichiers déjà là restent où ils sont, et restent lus.

## Mods (PC)

Choisis un mod pour voir ses images, sa description et sa taille avant de l'installer. En haut : la place que prennent les
mods du jeu et celle qui reste sur leur disque. **Nettoyer** supprime les mods désactivés venus de GameBanana, après
confirmation ; ceux que tu as ajoutés toi-même restent. Sur cartouche, un correctif (`.ips`, `.bps`, `.ups`) se pose sur
une copie : la tienne n'est jamais modifiée. **Changer de disque** ouvre le réglage ci-dessus.

## Pass de combat

Gratuit, sans date limite, et rien de ce que Decompii offrait déjà n'est derrière un palier. Une minute de jeu vaut 10 XP
(4 heures au plus par partie), un succès RetroAchievements 100, un défi du jour 100, un défi de la semaine 400. Les trois
défis du jour sont tirés au sort dans ta bibliothèque, sans reprendre ceux de la veille. Les 36 récompenses sont des
chapeaux de Mii, des couleurs, des cadres de portrait, des titres et des fonds animés ; tes amis voient ton chapeau, ton cadre
et ton titre. Le chapeau reste dans Decompii : tes jeux reçoivent ton Mii tel quel.

Jouer donne aussi des **points** : un pour 10 XP, y compris l'XP déjà gagnée. Ils ne s'achètent jamais. Deux usages :

- **Boutique** : 16 thèmes dessinés pour Decompii, 4 mondes inventés (phare, train de nuit, serre, atelier) et 12 de consoles, à
  100 points chacun, et 16 de jeux cultes, offerts. Une vitrine montre en grand le thème visé et ce qu'il contient ; deux de chaque
  sorte, changés chaque lundi. Un appui l'**essaie** : tout Decompii le porte, menus et musique compris, et rien n'est dépensé ni
  enregistré tant que tu n'achètes pas ; Retour remet ton thème. Un monde a son air ; un thème de jeu culte apporte aussi sa musique de menu : les morceaux de tes propres
  jeux de la série, lus par le juke-box, ou sinon un air écrit pour Decompii. Personnaliser → Sons → Musique → **Celle du thème** la coupe.
- **Les thèmes de tes jeux**, gratuits : chaque jeu de la bibliothèque donne le sien, avec son image, ses couleurs et ses
  musiques, composé sur ton PC. Aussi dans Personnaliser → Thèmes.
- **Badges** : pour 30 points, une machine à capsules donne un des 40 pin's de personnages connus, jamais deux fois le
  même : commun (50 %), rare (30 %), épique (15 %) ou légendaire (5 %). La collection est la même pour tout le monde. Le
  pin's porté se voit sur ton portrait, aussi chez tes amis ; après une semaine il prend la poussière, à frotter. Avec
  Mario Party 5 (GameCube) dans tes jeux, la machine prend ses vrais bruitages, lus dans ta copie ; sans lui, Decompii joue les siens.
- **Badges sur l'accueil** : comme les badges de la 3DS, un pin's gagné se pose sur l'accueil (Grille, Chaînes ou Pages) depuis sa
  fiche ou **Modifier → Ajouter**. Il se déplace et s'agrandit jusqu'à six cases ; petit,
  il est dans un écrin de la couleur de sa rareté, grand, à même le fond (**⋯ → Cadre** pour choisir). L'ouvrir montre sa fiche, où il se frotte.
- **Inventaire** : tout ce que tu as, thèmes, pin's, chapeaux, cadres, titres, couleurs et fonds, à mettre d'un appui.

Decompii ne contient pas l'image des personnages, seulement la forme de chaque pin's : la jaquette d'un pin's gagné vient de
la banque publique [libretro-thumbnails](https://github.com/libretro-thumbnails), et **Images en ligne** coupe aussi ces
demandes. Personnages et jeux appartiennent à leurs ayants droit.

## Ton Mii

Clique sur ton visage, en haut à droite, pour le retoucher. Il est au format de la 3DS et rangé là où ctrnative le lit
(`%LOCALAPPDATA%\ctrnative\user\mii.bin`) : tes jeux 3DS l'utilisent au lancement suivant. Tu peux aussi importer celui de ta
console (un fichier de Mii, ou `CFL_DB.dat`).

Les portraits sont dessinés par Mii Studio, de Nintendo. Seule l'apparence lui est envoyée, jamais le nom ; **Images en
ligne** coupe aussi ces demandes. Tes amis reçoivent ton nom et cette apparence, pas les numéros de ta console.

## En arrière-plan

Fermer la fenêtre laisse Decompii près de l'horloge : amis, musique et temps de jeu continuent. Un clic sur son icône, ou
relancer Decompii, rouvre la fenêtre. Pour quitter : le bouton rond en haut à droite, ou un clic droit sur l'icône. Un jeu en
cours reste ouvert. Si Decompii n'est pas au premier plan, un message, une invitation ou une demande d'ami passe par une
notification Windows : réponds directement dedans, ou clique dessus pour ouvrir la conversation. Sinon, Decompii l'annonce
lui-même, avec les mêmes réponses rapides. Rien ne s'affiche pendant une partie. Une annonce ratée se relit dans **Réglages → Derniers messages**.

Deco fait la visite complète au premier lancement ; après une grande mise à jour, il revient montrer les nouveautés, chacune
devant son écran. « Passer » l'arrête. Il cache aussi quelques surprises.

**Big Picture** : le bouton en haut à droite, F11, ou Select à la manette.

| | Clavier | Manette |
|---|---|---|
| Se déplacer | Flèches | Croix ou stick |
| Ouvrir / retour | Entrée / Échap | A / B |
| Favori | F | X |
| Ranger | R | Y |
| Répondre à une annonce | T | Start |
| Changer d'onglet | Page préc. / suiv. | LB / RB |
| Menu rapide, même en jeu | | Select + Start, tenus |
| Capture d'une partie | F12 (Windows) | Select + R1, ou le bouton de capture d'une manette Switch Pro |

**Écrire à la manette** : valider un champ ouvre un clavier à l'écran, dans l'ordre des lettres de ta langue, avec les accents et
les signes ; sous chaque commande est écrit son bouton (majuscule, autre page, effacer, espace, valider). Il n'écrit ni le
chinois, ni le japonais, ni le coréen. Dès que tu tapes au vrai clavier, le champ ordinaire reprend. **Choisir un dossier ou un
fichier** se fait aussi dans Decompii quand la manette mène ; à la souris, c'est toujours la fenêtre de Windows. Sur Android, le
clavier est le même, et les fichiers se choisissent dans la fenêtre d'Android.

**Éteindre le PC** : le bouton d'arrêt en haut à droite propose aussi la veille, le redémarrage et l'arrêt. Decompii finit d'abord
ce qu'il fait sur tes fichiers, et demande confirmation si un jeu est ouvert. Android ne laisse pas une appli éteindre la console.

**Manette GameCube** : l'adaptateur de Nintendo (ou un autre en mode « Wii U ») est lu directement, avec le pilote WinUSB que
Dolphin demande aussi ([Zadig](https://zadig.akeo.ie), WUP-028). A valide, B revient, L et R changent d'onglet, Z sert de
Select. Un seul programme peut le tenir : Decompii le lâche dès qu'il n'est plus au premier plan ou qu'un jeu GameCube ou Steam
démarre, donc Start + Z n'ouvre pas le menu rapide pendant une partie. Les jeux 3DS et Nintendo 64 ne lisent pas cet adaptateur.

**Mode console** (Réglages) : à l'allumage du PC, Decompii s'ouvre en plein écran au lieu d'attendre près de l'horloge.
Select + Start tenus, sur n'importe quelle manette, le font revenir de n'importe où avec un menu rapide : reprendre ou
quitter le jeu, batterie des manettes, volume, veille, arrêt ou redémarrage du PC.

Les **ondes en haut de l'écran** (en bas à gauche sur une console à deux écrans) ouvrent les **connexions**, à la manette aussi :
son, luminosité, Wi-Fi et Bluetooth. Sur PC, Decompii choisit le réseau, tape son mot de passe et associe une manette ou un
casque. Windows 11 ne montre les réseaux autour qu'avec la localisation permise ; sinon Decompii ouvre la liste de Windows.
Android garde le Wi-Fi et le Bluetooth pour lui : Decompii dit où ils en sont et ouvre le bon panneau.

## Amis, sans serveur central

Ton code ami est une clé publique, créée sur ton PC. Les échanges vont directement d'un PC à l'autre, chiffrés
([iroh](https://www.iroh.computer)). Tu es **en ligne dès l'installation** ;
**Amis → Passer hors ligne** coupe tout.

- En ligne, ton adresse est publiée sous ta clé dans l'annuaire distribué de BitTorrent (Mainline DHT) pour que tes amis
  te trouvent. Un réseau d'entreprise peut signaler ce trafic.
- Les relais de secours aident quand la box bloque le direct. Ils ne voient que du chiffré, et se coupent dans Réglages.
- Un dessin est une feuille de 160 × 90 en 32 couleurs, écrite en texte dans le message et vérifiée à l'arrivée. La capture
  qu'il peut porter part en JPEG de 640 × 360 au plus. Seul un ami peut t'en envoyer ; son poids et sa taille sont vérifiés avant
  de la lire. Elle est gardée dans `photos` tant que son message existe.
- Un message écrit à un ami absent attend sur ton PC et part quand vous êtes tous les deux en ligne. Les 200 derniers de chaque
  ami sont gardés, en clair, dans `messages.json`.
- Une demande refusée ne revient pas. Pour changer d'avis, ajoute toi-même le code de cette personne.
- **Visiter un ami** : « Visiter » ouvre son accueil avec son thème, ses cases, ses pin's et ses jeux ; on s'y promène et on ouvre
  ses dossiers, sans rien changer. « Reprendre cet accueil » l'ajoute aux tiens (Réglages → Personnaliser → Accueil), sans décor de
  la boutique, pin's ni jeux. Ta porte est fermée au départ ; **Ouvrir ma porte** laisse tes amis voir ton accueil, ses images et
  les titres de tes jeux, sauf ceux que tu as cachés. Aucun fichier de jeu ni chemin de ton PC ne part. Une image pour laquelle il
  ne reste pas de place (24 Mo en tout) n'est pas envoyée, ni celles d'un pack.
- Seuls les amis que tu as acceptés voient ton activité ; **Réglages → Partager mon activité** la coupe.

## Sous Linux

Le même Decompii, compilé des mêmes sources : mêmes écrans, réglages, amis, musiques et sauvegardes. **segamark3native,
mk-1601native, nes-recomp et snes-recomp** s'y jouent (il leur faut SDL2 : `libsdl2-2.0-0` sous Ubuntu) ;
les autres moteurs n'ont encore qu'une version Windows, leurs jeux s'affichent sans se lancer.

Télécharge `Decompii-linux-x64.zip` dans les [Releases](https://github.com/zeranemesis/Decompii/releases), décompresse-le et lance `decompii`
(PC 64 bits, Ubuntu 22.04 ou plus récent, ou l'équivalent) ; si rien ne s'ouvre, autorise-le d'abord : `chmod +x decompii`. Il se met ensuite à jour tout seul,
comme sous Windows. Pour le compiler : `cargo build --release`, avec `libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev pkg-config` sous Ubuntu.

- **Installation** : dans `~/.local/lib/decompii` et le menu des applications ; clic droit sur l'icône pour le désinstaller.
- **Près de l'horloge** : KDE, Cinnamon, XFCE… GNOME demande une extension (AppIndicator) ; sans elle, fermer la fenêtre quitte.
- **Notifications** : partout, avec leurs boutons ; écrire la réponse dedans dépend du bureau (KDE, oui).
- **Adaptateur GameCube** : ton compte doit pouvoir le lire, par une règle udev pour `057e:0337`.
- **Gagner de la place** : pas de compression comme celle de Windows ; seul le vide au bout des cartouches 3DS est retiré.
- Les données sont dans `~/.local/share/decompii`.

## Sur Android (AYN Thor)

Installe `Decompii-android-arm64.apk`, sur la page des versions : il contient aussi ctrnative, et aucun jeu. Il remplace l'application
ctrnative et garde ses jeux. Depuis la 0.5.1, il se met ensuite à jour tout seul depuis GitHub, dès qu'aucun jeu n'est ouvert :
Android demande ton accord la première fois (et d'autoriser Decompii à installer des applications), puis, à partir
d'Android 12, plus rien. Pour le fabriquer toi-même depuis un APK du moteur :

```
python android/apk.py moteur.apk AndroidManifest.xml decompii.apk
```

- Deux écrans : les jeux sur l'un ; sur l'autre la bannière animée du jeu avec son air, les fiches, les menus et les messages.
  **Réglages → Choisir ses jeux** les intervertit. Les jeux à deux écrans gardent toujours leur disposition d'origine.
- **Musique** : la maison à côté d'un morceau le fait tourner dans les menus. Il laisse la place à l'air du jeu choisi.
- **Menu de la console** : Decompii propose une fois de remplacer le menu d'Android ; ensuite, c'est dans Réglages → Système. Son bouton d'arrêt
  ouvre alors le menu d'avant, avec les autres applications.
- Seulement la 3DS (les autres moteurs n'ont pas de version Android), et pas de mods.
- Une mise à jour de ctrnative seul, proposée par son menu, retire Decompii : réinstalle ensuite l'APK de Decompii. Tes jeux restent.

## Limites connues

- **Mods GameCube** : un correctif de disque entier (`.xdelta`) fabrique un autre jeu, qui ne se lance que du menu de dolnative.
- **Nintendo 64** : Windows seulement ; une ROM `.z64`, `.n64` ou `.v64`, pas dans un zip. Le juke-box lit la musique d'un jeu sur six
  environ, celle au format de Nintendo ; les autres ont le leur. Les codes de triche se choisissent dans le lanceur d'ultranative. Deux copies de la
  même cartouche et de la même version n'en font qu'une. Sauvegardes et réglages sont ceux du menu d'ultranative.
- **NES, Game Boy, Master System et Mega Drive** : Windows seulement ; un `.nes`, `.gb`, `.gbc`, `.gba`, `.sms`, `.md`, `.gen`, `.smd`, `.68k` ou `.bin`, ou un `.zip` qui n'en contient qu'un. La jaquette vient du nom du fichier.
  Réglages et succès sont dans le menu du jeu (Échap). Un seul mod à la fois. Pas de juke-box :
  chaque jeu y a son propre programme de son.
- **Succès montrés aux amis** : le détail vient de RetroAchievements. Dans Amis → Personnaliser, connecte-toi avec ton
  identifiant et ton mot de passe : il sert une fois et n'est pas enregistré. Le jeton reçu en échange reste dans `config.json`,
  chiffré sous Windows, et n'est envoyé qu'à RetroAchievements. Le site ne donne pas les dates : un succès porte celle où Decompii le découvre.
- **RetroAchievements** : les succès se débloquent dans les moteurs (GameCube, Super Nintendo, NES, Game Boy, Master System et Mega Drive), une fois connecté
  dans le menu du jeu. Decompii, relié au même compte, les annonce, les compte pour le pass et montre la liste entière de chaque jeu (Jeux → Succès). Le site
  reconnaît une copie à son empreinte : beaucoup de versions européennes, surtout sur GameCube, n'y ont aucun succès, et ne comptent donc pas.
- **Juke-box** : les morceaux d'au moins 25 secondes. Ceux que la console joue note à note sont rejoués sans écho ni filtres,
  et n'ont pas toujours de nom dans le jeu (« Morceau 12 »). Une copie compressée n'est lisible qu'après un premier lancement.
- **Amis dans deux langues** : un même jeu peut avoir deux titres ; son Mii n'apparaît alors pas sur ta jaquette.
- **Mii dans les jeux 3DS** : les visages sont dessinés avec les données de la console, que ctrnative remplace par des formes
  simples tant que tu n'as pas fourni les tiennes.
- Testé sous Windows 11, sur AYN Thor (Android 13), et sous Ubuntu 26.04 sur un écran virtuel, pas encore sur un vrai bureau.

## Fichiers

Tout est dans `%LOCALAPPDATA%\Decompii`, ou dans le dossier donné par la variable `DECOMPII_DATA`. `identite.key` est ta clé
d'ami : ne la partage pas, et garde-en une copie si tu changes de PC. `decomps` garde les noms de fonctions qu'il
faut à certaines éditions de jeux GameCube que dolnative ne connaît pas ; Decompii les prend avec git, s'il est installé.

`sauvegardes` garde les 20 dernières copies des sauvegardes de jeu, faites avant chaque mise à jour d'un moteur.
**Réglages → Sauvegardes de jeu** les exporte en un .zip, à importer sur un autre PC ou sur Android. Si une nouvelle version
de Decompii plante au démarrage, la précédente reprend sa place toute seule.

## Soutenir

Decompii est gratuit et le restera. Si tu veux dire merci : [offrir un café](https://buymeacoffee.com/zeranemesir). Un don ne
débloque rien.

## Licence et marques

Le code est sous [licence MIT](LICENSE). Elle ne couvre ni la police Rounded M+ (licence OFL, dans `assets/fonts`), ni les logos des
consoles et de Steam, ni `assets/sms.txt`, `md.txt`, `gb.txt`, `gbc.txt`, `gba.txt`, `nes.txt` et `snes.txt`, les listes des jaquettes de
[libretro-thumbnails](https://github.com/libretro-thumbnails/Sega_-_Master_System_-_Mark_III), ni `assets/n64.txt`, la liste des cartouches Nintendo 64, tirée de
[libretro-database](https://github.com/libretro/libretro-database) (CC BY-SA 4.0).

Decompii n'est ni fait ni approuvé par Nintendo, Sega ou Valve. Nintendo 3DS, GameCube, Nintendo 64, NES, Super Nintendo et leurs logos sont des marques de
Nintendo ; ces logos viennent de Wikimedia Commons et de Wikipédia. Steam et son logo sont des marques de Valve.

## Vérifier

```
cargo test
```

Pour photographier chaque onglet dans les 12 langues et relever les textes coupés :
`powershell -ExecutionPolicy Bypass -File outils\captures.ps1 -Modele <dossier de données>` (résultat dans `target\captures`).

Pour décoder toutes les musiques de vrais disques : `DECOMPII_JEUX=<dossier> cargo test --release -- --ignored --nocapture`.
