# Lanceur — stack technique (document de référence)

Version 0.5.0 (socle 0.2.2 : barre refaite au point près d'après la maquette A, verre qui floute ce qui est derrière (capture de l'écran), opacité jusqu'à 0 %, raccourci direct de l'accueil, épingles, chiffres de Bilan, textes raccourcis, 12/12). Audit ponytail et revue à froid faits le 10/12, audit ponytail du nouveau code le 11/12.

**0.10.0 : porte d'entrée de la suite.** Mots clairs FR/EN (`mot_cle` dans `moteur.rs`, mêmes résultats que les lettres, résultats normaux dessous), aide `?` et trois astuces sur la barre vide (`aide`), jeux d'Ultimate par `--play <id>` si `UltimateCli` contient `play` (sinon ouverture directe), `--pick` (« à quoi je joue »), scènes, micro, volume et sortie audio par Control (`ControlCli`, ancien `CentreCli`), conversion par Viewer (`--formats` puis `--convert`, jamais vers le format d'origine, résultat proposé dans Files). Tests : actions simulées (rien n'est exécuté), faux exe `.bat` pour l'exécuteur. Lookout n'a pas de commande pause/réveil : non fait.

**0.11.0** : socle 0.6.1 (bandeau de mise à jour `socle::ui::maj` + `Installation`, fermeture même barre cachée ; `set_fenetre` non appelé : le fond « Windows » de la barre reste la capture de l'écran, comme avant) ; snippets de Clip (`Clip --snippets --json` à l'ouverture, `--snippet <nom> --champ K=V` ; marqueur `MemoireCli`/`ClipCli` avec `snippets snippet`).

**0.12.0 : espaces de travail** (`espace.rs` : modèle, reconnaissance des fenêtres, ouvrir/pause/fermer/jeu/retour, assistant ; `fenetres.rs` : Win32 ; tout passe par le trait `Systeme`, simulé dans les tests, `Muet` en mode test). Fenêtre reconnue par programme + clé du titre (nom du projet) ou titre exact ; sans clé ni titre elle n'est jamais fermée. Pause par `Lookout --pause-projet/--reveil-projet` (marqueur `pause-projet reveil-projet`). Positions enregistrées en fractions de l'écran (écran par son nom, repli écran principal).
**0.12.5 : socle 0.7.4** (recherche de mise à jour sans l'API GitHub ; `SHA256SUMS` joint à chaque release : `C:\Dev\outils\sommes.ps1 exe copie zip`).
**0.12.4 : socle 0.7.3** (essais sans trace chez l'utilisateur ; accent d'un thème reçu dès la première image).
**0.12.3 : socle 0.7.2** (thème partagé ou importé adopté : accent, police, coins, image ; l'accueil prend `hab.palette()` ; heure et date sur du verre quand le texte ne se lit pas sur l'image).
**0.12.2 : socle 0.7.1** (la fin d'une installation réveille la boucle même barre cachée). **0.12.1 : socle 0.7.0** (mises à jour au même endroit : pastille dans la barre et l'accueil, bloc en tête des réglages, bandeau, entrée « Mettre à jour (vX) » en résultat et dans le menu de l'icône ; recherche aussi barre cachée, une fois par heure ; Copper `ecouter` + `Occupe` pendant une action ; verre : le curseur décide, plus de renfort sombre).

## 1. But et direction
- **Rôle** : une barre centrale ouverte par **Alt+Espace** (remplace le menu système de fenêtre). On tape 2 lettres, Entrée.
- **Cibles** : ouverture < 50 ms, recherche < 5 ms, CPU ≈ 0 au repos.
- **Vie** : tourne en fond, icône dans la zone de notification (clic : ouvrir ; clic droit : démarrer avec Windows, quitter), démarre avec Windows (entrée `HKCU\…\Run\Lanceur` = `"<exe>" --fond`, écrite par l'exe lui-même au lancement). Un lancement simple reste en fond ; un 2e lancement ouvre la barre.
- **Accueil plein écran** (0.4.0) : **Alt+Espace une 2e fois** quand la barre est ouverte (ou le bouton « Accueil » du pied, ou la commande « Accueil du Lanceur ») ; Échap revient à la barre, Alt+Espace une 3e fois ferme. Tab reste « compléter ».
- **Hors périmètre v1** : apps du Store (UWP) non listées (seulement les `.lnk` du menu Démarrer) ; palette Ctrl+K et F1 (la barre en tient lieu : les commandes d'apparence du socle y apparaissent quand on tape « fond », « apparence », « animations »).

## 2. Stack
| Domaine | Choix |
|---|---|
| Langage | Rust 2024, rustc 1.99.1 MSVC |
| UI | egui 0.37 + winit 0.30 + rendu CPU (`hdrshot-egui-backend` + `softbuffer`), boucle reprise de Bilan |
| Socle | v0.2.2 (traduction : `socle::i18n`, table `lang/en.txt`), features `ui settings crash instance update testmode habillage` (recherche floue `socle::fuzzy`, fond d'image et verre `socle::theme::Habillage`) |
| Win32 | `windows-sys` 0.61 (raccourci, icône, registre, TCP, presse-papiers, ShellExecute) ; `windows` 0.62 (COM : Core Audio, IPolicyConfig, UI Automation) |
| Réseau | `curl.exe` de Windows, une fois par jour, pour les taux BCE |

## 3. Architecture
| Fichier | Rôle |
|---|---|
| `src/main.rs` | boucle winit, fenêtre sans bord toujours au-dessus, cachée/montrée (jamais recréée), `--action`, instance unique, mode test (`LANCEUR_REQUETE`, `LANCEUR_CAPTURE`, `LANCEUR_ATTENTE`, `LANCEUR_MESURE`, `LANCEUR_ECHELLE`, `LANCEUR_ECRAN`) |
| `src/capture.rs` | capture du bureau derrière la fenêtre (BitBlt du DC de l'écran, fenêtre cachée), en mémoire seulement ; réduction au quart |
| `src/fond.rs` | thread à boucle de messages : `RegisterHotKey(Alt+Espace)` et raccourci de l'accueil (`Alt+Maj+Espace` par défaut, changé à chaud), icône `Shell_NotifyIcon` + menu, lecture de la sélection (35 ms max avant d'ouvrir), clé Run |
| `src/app.rs` | réglages, données chargées en fond, travaux lents (`Req`) sur threads, dessin de la barre (champ, liste, pied), clavier, exécution, fond « vitre » de la barre |
| `src/accueil.rs` | accueil plein écran : récents, fréquents, projets, actions, réglages d'apparence (sous-module de `app`) |
| `src/moteur.rs` | requête → résultats (pur, testé) : préfixes, commandes, sélection, apprentissage (`Appris`), clavier inversé |
| `src/sources.rs` | menu Démarrer, apps maison, jeux (`library.json` d'Ultimate, sinon Steam/Epic), projets, index de fichiers (Explorateur `EXPLIDX2` filtré, ou parcours à soi) |
| `src/integr.rs` | détection des apps maison et de leurs CLI (marqueurs de la ressource de version), Vigie / Mémoire / Bilan / sessions Claude / sorties audio, exécution des actions, taux BCE |
| `src/calc.rs` | expressions, %, unités, devises, couleurs (std seulement) |
| `src/sysw.rs` | ports en écoute, tuer (chemin vérifié juste avant), verrouiller, veille, corbeille, ShellExecute, sortie de CLI avec délai, presse-papiers |
| `src/audio.rs` | volume, muet, sorties, sortie par défaut (IPolicyConfig, interface non documentée) |
| `src/icones.rs` | icônes Windows (IShellItemImageFactory, repli SHGetFileInfo ; cible des .lnk sans flèche), icônes par type sans disque, jaquettes (cache Steam local, sinon téléchargement par curl.exe) réduites et cachées dans `%LOCALAPPDATA%\Lanceur\jaquettes` |
| `src/uia.rs` | texte sélectionné par UI Automation (TextPattern), délais de 100 ms |

## 4. Direction artistique (0.5.0)
Identité `socle::theme::identite::LANCEUR` : accent rose (`#FF6B9A` sombre, `#B0285A` clair), thème sombre par défaut, gris neutres. Maquettes : `C:\Dev\maquettes\lanceur\lanceur-a-barre.png` et `lanceur-b-accueil.png` (rendues au zoom 1,25 : les nombres du code `examples/maquettes.rs` du socle sont en points) ; comparaison dans `comparaison.png`.
- **Barre = maquette A au point près** (constantes reprises de `lanceur_barre`) : 700 × hauteur variable, coins de 20, posée à 150/800 de la hauteur de l'écran. La fenêtre déborde de 32 points (80 en bas) : elle montre le **bureau capturé net** autour de la barre, assombri par l'ombre de la barre (flou 40, décalage 18, noir 55 % ; 30 % en clair) calculée en logiciel, et la rangée des **préfixes** en pastilles sombres (noir 35 %, liseré blanc 16 %) 16 points sous la barre. Plus de coins ni de liseré DWM (ni rose).
- **Verre** : la capture de la zone de la fenêtre (taille maximale) est réduite au quart puis préparée par `fond::preparer` (sans flou de base ; verre teinté presque noir `#0B0C0F` à 82 % en sombre, teinte du thème en clair), ~8 ms ; elle est imposée au socle (`imposer_calques`) pour la palette translucide. L'opacité choisie (jusqu'à 0 %) est tenue telle quelle. Fond « Image » / « Dossier » / « Spotlight » : l'image se voit à travers la barre (comme avant) ; « Uni » : surface du thème.
- **Champ** 64 : loupe 20 en accent, préfixe en pastille ronde 30 × 28 (petite ombre d'accent), saisie 21, fin du résultat choisi en grisé (ce que Tab complète), nom du préfixe à droite.
- **Liste** : sections 10,5 grasses (« ACTIONS · nom » : seul le nom de section en capitales) ; lignes de 54 (carré coloré de 34 ou vraie icône, titre gras 14,5, détail 12) et lignes d'action de 44 (carré gris de 30, titre 14) espacées de 2 ; ligne active `sel_bg` + barre d'accent + touches dessinées (boîtes de 18, coins de 5). `d <projet>` : ses actions dessous (terminal, éditeur, dossier, GitHub).
- **Pied** 40 : touches de la maquette (↵ ouvrir, Maj ↵ dossier, Tab compléter, ↑↓ choisir, Échap fermer) ; « Alt+Espace » en accent ouvre l'accueil.
- **Accueil** (maquette B) : fond = capture de l'écran entier floutée (réglages du fond : flou, voile, opacité), préparée à demi-taille sur un thread ; fond net (flou < 2 px, ex. « verre invisible ») : depuis la capture pleine taille, à pleine taille (0.5.4 ; ~240 ms sur un thread au lieu de ~125 en 5120 × 1440, +59 Mo fenêtre ouverte, rien de plus fenêtre cachée ; le verre pleine taille est cédé au socle sans copie). Chiffres de Bilan en trois cases (écran, jeu : jauge sur 8 h ; commits de la semaine), projets en pastilles avec un point de couleur, réglages derrière un bouton rond (icône + infobulle), raccourci de l'accueil choisi dans les réglages.
- **Apparition** : fondu de 110 ms sans glissement (le bureau capturé autour ne doit pas bouger). Rien n'est attendu (0.5.1) : la zone de la barre est capturée par le thread du fond pendant l'attente de la sélection ; la 1re image a un voile de la couleur moyenne du verre à venir, le verre arrive ~10 ms après, pendant le fondu. Accueil ouvert par son raccourci : l'écran est capturé au raccourci (thread), la fenêtre s'ouvre tout de suite avec le dernier verre de l'accueil gardé en mémoire (même écran, mêmes réglages) ou un voile, puis le verre frais.
- **Flou du verre** (0.5.2, socle 0.2.3) : celui réglé par l'utilisateur. Sous 0,2 (moins de 8 px), le verre de la barre est préparé depuis la capture pleine taille sans flou de base (~25 ms au lieu de ~10) : à 0, le bureau net tel quel ; verre net et sans teinte : pas de voile en attendant, le bureau copié suffit. Verre invisible : texte détouré (`hab.contour_texte` avant `tessellate`).
- Textes : libellés courts, aide des préfixes réduite à un mot, plus de lignes d'aide.
- **Personnalisation** (0.6.0, socle 0.3.0) : taille du texte, police, densité, coins, profil Nuit et thèmes de l'onglet Apparence (accueil → réglages, deux colonnes). Hauteurs des lignes et des sections × densité (`hab.densite()`), écart titre / détail × taille du texte ; coins : ceux de la maquette (barre 20, lignes 12, cartes de l'accueil) tant que l'utilisateur n'en choisit pas, puis à l'échelle de son choix. Verre de la barre calculé sur `hab.fond_affiche()` (profil Nuit compris). Carte de Bilan de l'accueil agrandie au-delà de 100 %.
- **Raccourcis** (0.6.0) : éditeur commun du socle (`socle::ui::raccourcis::editeur`) pour la barre (Alt+Espace, nouveau réglage `raccourci_barre`) et l'accueil (Alt+Maj+Espace). Toujours enregistrés par `RegisterHotKey` dans le thread du fond ; suspendus pendant la saisie d'un raccourci (sinon Windows les intercepte). Un ancien raccourci qu'egui ne sait pas saisir (Win+…, Impr) s'affiche tel quel et reste enregistré (`Entree::depuis_texte` / `e.texte()`, socle 0.3.1).
- **Icône de notification** (0.6.1) : infobulle « Lanceur (barre) » + « Accueil (accueil) » et menu « Ouvrir (barre) » / « Accueil (accueil) » d'après les raccourcis choisis (`fond::infobulle`), mis à jour à chaque changement dans l'éditeur (`NIM_MODIFY`).

## 5. Conventions
- Réglages `%APPDATA%\Lanceur\settings.json` : `epingles` (résultats épinglés, dans l'ordre), `raccourci_accueil` (`Alt+Maj+Espace`, vide = aucun), `demarrage`, `appris` (usage par clé, dernier choix par requête), `snippets` (`;nom` → texte copié), `derniere` (pour `!`), `langue` (vide = Windows), `apparence` (socle : thème, fond, vues, accent, animations ; accent « De l'appli » et thème sombre par défaut). Glisser une image (ou un dossier) sur la barre ou l'accueil : nouveau fond. `snippets` et `langue` sont relus à chaque ouverture : on peut les éditer à la main.
- Texte visible : toujours `tr!` (le test `anglais_complet` refuse un texte sans anglais). La clé d'apprentissage des commandes reste le nom français. Cache `%LOCALAPPDATA%\Lanceur\taux-bce.xml`.
- Clavier : ↑↓, Entrée, Maj+Entrée (dossier), Tab (compléter), Échap (vider puis fermer). Une action risquée (veille, tuer, mode jeu, couper un serveur) demande Entrée deux fois.
- Processus externes sans console (`CREATE_NO_WINDOW`) et avec délai ; tuer un processus : chemin de l'exe revérifié sur la poignée.
- Mode test (§0) : ni raccourci global, ni icône, ni clé Run, ni instance unique (jamais de message à la vraie instance) ; fenêtre créée inactive, opacité 0 avant d'apparaître. Réglages écrits dans `%APPDATA%\LanceurTest` (lus de là s'ils existent, sinon les vrais en lecture), fonds et grandes jaquettes dans `%LOCALAPPDATA%\LanceurTest`. Variables : `LANCEUR_FOND=<image>` (tient lieu d'écran derrière la fenêtre : jamais le vrai bureau dans une capture de test), `LANCEUR_ECRAN=1600x1000` et `LANCEUR_ECHELLE=1.25` (cadrage des maquettes), `LANCEUR_DONNEES=<json>` (apps, jeux, projets de test ; aucun fichier de la machine), `LANCEUR_ACCUEIL=1|apparence`, `LANCEUR_BILAN=ecran=192;jeu=52;commits=23` (ou une ligne de résumé ; en mode test Bilan n'est jamais interrogé). Captures avec un historique de test : `%APPDATA%\LanceurTest\settings.json` (apprentissage inventé sur les données de test). Sans `LANCEUR_CAPTURE`, plus aucune image redemandée (CPU au repos mesurable).

## 6. Fonctionnalités
Base (apps, jeux, fichiers, Maj+Entrée), classement appris, calcul/conversions/devises/couleurs, commandes Windows, préfixes `g yt gh`, branchements `y v k ram mode jeu p bilan`, dev `d <projet> [t|gh]`, `;snippets`, `:port`, `c` (sessions Claude Code reprises par `claude --resume` dans Windows Terminal), actions sur la sélection, clavier AZERTY↔QWERTY, `!`, `--action`. Mise à jour par `socle::update` (une ligne « Mettre à jour » apparaît dans la barre vide).

Intégrations (règle 4, masquées si absentes) :
| Préfixe | App | Condition |
|---|---|---|
| `y` | `Tube.exe "<texte>"` | exe présent |
| `v` | `Memoire.exe --chercher "<t>" --json`, `--copier <id>` | marqueur `MemoireCli` contient `chercher` (Mémoire ≥ 0.2.1 ; les secrets n'y apparaissent jamais) |
| `k`, `ram` | `Vigie.exe --etat-dev`, `--couper-dev --seulement <cle>` | `VigieCli` contient `etat-dev couper-dev` ; sinon `k :port` en direct |
| `mode jeu` | `Vigie.exe --avant-jeu` / `--apres-jeu` | exe présent |
| `bilan` | `Bilan.exe --resume` | marqueur `BilanCli` contient `resume` (Bilan ≥ 0.1.2) |
| accueil, barre vide | `Bilan.exe --chiffres` : `ecran<TAB>min`, `jeu<TAB>min`, `commits<TAB>n` (ligne absente = inconnu) | `BilanCli` contient `chiffres` ; sinon `--resume` |
| `t` | `Taches.exe --ajouter`, `--comprendre --json` (aperçu en direct), `--lister ma-journee|tout --json [--chercher]`, `--cocher <id>` | `TachesCli` contient `ajouter comprendre lister cocher` (Tâches ≥ 0.2.1) ; Entrée coche, Maj+Entrée ouvre Tâches |
| `n` | `Penombre.exe --niveau <nom, 20, +5>`, `--urgence`, `--pause`, `--report`, `--noir`, `--etat --json` (état en tête) | `PenombreCli` contient `niveau urgence etat` (Pénombre ≥ 0.1.1) ; Maj+Entrée ouvre Pénombre |
| `c` | `claude.exe` (PATH ou `%APPDATA%\Claude\claude-code\…`) | exe trouvé |

## 7. Mesures
24/11 (v0.1–0.3), i9-9900K, mode test invisible :
| Mesure | Valeur |
|---|---|
| Ouverture (montrer → 1re image présentée) | 20 à 23 ms (14 ms en v0.1) |
| Recherche apps/jeux/commandes | 0,1 ms |
| Recherche fichiers (517 121 entrées, index de l'Explorateur filtré) | 4 à 6,5 ms (en fond, ajoutée après) |
| `--action` sans instance ouverte | 150 ms |
| RAM privée (dist, en fond, index de fichiers chargé) | 55,8 Mo (65,6 Mo en mode test, barre ouverte) |
| CPU au repos | 0 s de CPU en 20 s (boucle `ControlFlow::Wait`, aucun sondage) |

11/12, v0.3.1 → v0.4.0, même méthode (mode test invisible, écran 5120 × 1440, 3 essais, médiane ; CPU entre 4 s et 24 s après le lancement, fenêtre ouverte, sans interaction) :
| Mesure | v0.3.1 | v0.4.0 barre | v0.4.0 accueil |
|---|---|---|---|
| 1re image depuis le lancement | 530 ms (378 à 653) | 434 ms (329 à 507) | 473 ms |
| Ouverture pendant le démarrage | 44 ms (37 à 51) | 82 ms (31 à 97) | 107 ms |
| CPU au repos (20 s) | 0 ms | 0 ms | 0 ms (une image par minute pour l'heure) |
| RAM privée | 77,0 Mo | 80,9 Mo | 155,5 Mo |
| Exe | 6,18 Mo | 8,57 Mo | |
- La 1re image dépend surtout du chargement des apps et jeux (bruit de ± 150 ms) : pas d'écart mesurable. L'ouverture mesurée ici a lieu pendant le chargement de l'index de fichiers, d'où les écarts.
- Barre : +4 Mo (fond préparé au démarrage à demi-taille d'écran, police grasse). Accueil : tampon de rendu plein écran (5120 × 1440 × 4 = 29 Mo), fond à pleine taille, Segoe UI Black, grandes jaquettes.
- Le curseur clignotant d'egui est coupé : il redessinait la fenêtre toutes les 500 ms.
- Exe +2,4 Mo : feature `habillage` du socle (traitement d'image, sélecteur de couleur).

11/12, v0.4.0 → v0.4.1, même méthode (fond de test `img19.jpg`, historique de test, thème sombre) :
| Mesure | v0.4.0 barre | v0.4.1 barre | v0.4.0 accueil | v0.4.1 accueil |
|---|---|---|---|---|
| 1re image depuis le lancement | 314 ms | 254 ms | 256 ms | 292 ms |
| Ouverture pendant le démarrage | 37 ms | 29 ms | 30 ms | 35 ms |
| CPU au repos (20 s) | 0 ms | 0 ms | 0 ms | 0 ms |
| RAM privée | 92,4 Mo | 90,6 Mo | 175,6 Mo | 188,1 Mo |
| Exe | 8,57 Mo | 8,57 Mo | | |
- Écarts de démarrage et d'ouverture dans le bruit (± 60 ms d'un essai à l'autre). Accueil +12,5 Mo : textes et icônes rendus 1,8 fois plus grands (atlas de police plus gros), cartes de jaquettes.

12/12, v0.5.4 → v0.6.0 (socle 0.3.0, rien de personnalisé), mode test invisible, barre, fond img19, 5 essais alternés, médiane. Machine très chargée ce jour-là (compilations d'autres sessions, CPU à 100 %) : démarrages de 1 à 12 s, dominés par la capture de l'écran (~850 ms au lieu de ~10) ; aucun écart attribuable à la version.
| Mesure | v0.5.4 | v0.6.0 |
|---|---|---|
| 1re image depuis le lancement | 2644 ms | 1459 ms |
| egui, 1re image | 20,9 ms | 16,6 ms |
| CPU au repos (20 s) | 0 ms | 0 ms |
| RAM privée | 117,7 Mo | 117,6 Mo |
| Exe | 8,87 Mo | 9,04 Mo |

## 8. Limites connues
- Non vérifiés à la main (§0 : aucune entrée simulée) : Alt+Espace réel, prise de focus, lecture de la sélection dans de vraies apps, volume/muet/sortie audio (IPolicyConfig jamais exécuté), verrouiller/veille/corbeille, menu de l'icône.
- La sélection est lue avant d'ouvrir la barre (35 ms max) ; une app lente répond trop tard et la sélection arrive après coup (ou pas).
- Noms de fichiers en minuscules quand ils viennent de l'index de l'Explorateur (il les stocke repliés).
- RAM : l'index de fichiers en coûte l'essentiel.
- `cargo test` : 41 tests (moteur, calcul, sources, marqueurs, Win32 en lecture seule).

## 9. Pistes (à valider)
- Apps du Store (shell:AppsFolder), Ctrl+chiffre pour choisir la n-ième ligne, aperçu de fichier par le Lecteur, historique de calculs.
