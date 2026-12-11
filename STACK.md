# Lanceur — stack technique (document de référence)

Version 0.4.0 (habillage du socle 0.2.0, 11/12). Audit ponytail et revue à froid faits le 10/12, audit ponytail du nouveau code le 11/12.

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
| Socle | v0.2.0 (traduction : `socle::i18n`, table `lang/en.txt`), features `ui settings crash instance update testmode habillage` (recherche floue `socle::fuzzy`, fond d'image et verre `socle::theme::Habillage`) |
| Win32 | `windows-sys` 0.61 (raccourci, icône, registre, TCP, presse-papiers, ShellExecute) ; `windows` 0.62 (COM : Core Audio, IPolicyConfig, UI Automation) |
| Réseau | `curl.exe` de Windows, une fois par jour, pour les taux BCE |

## 3. Architecture
| Fichier | Rôle |
|---|---|
| `src/main.rs` | boucle winit, fenêtre sans bord toujours au-dessus, cachée/montrée (jamais recréée), `--action`, instance unique, mode test (`LANCEUR_REQUETE`, `LANCEUR_CAPTURE`, `LANCEUR_ATTENTE`, `LANCEUR_MESURE`) |
| `src/fond.rs` | thread à boucle de messages : `RegisterHotKey(Alt+Espace)`, icône `Shell_NotifyIcon` + menu, lecture de la sélection (35 ms max avant d'ouvrir), clé Run |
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

## 4. Direction artistique (0.4.0)
Identité `socle::theme::identite::LANCEUR` : accent rose (`#FF6B9A` sombre, `#B0285A` clair), fond de départ = fond d'écran Windows très flou (« acrylique »). Retour de l'utilisateur appliqué : pas de halos, pas de dégradés décoratifs, verre sur une seule surface par vue, peu de capsules, aucun texte de remplissage, un accent et des neutres.
- **Barre** (680 px, coins et liseré d'accent de DWM) : toute la fenêtre est **une vitre** : le fond est préparé pour l'écran entier (à demi-taille, il est très flou) et la barre copie la partie qui est derrière elle (position de la fenêtre dans l'écran). Calque « verre » du socle : contraste du texte `muted` ≥ 4,5 garanti, donc en thème clair la vitre est presque opaque. Fond uni : surface du thème comme avant.
- **Champ** 64 px : loupe en accent, préfixe en puce pleine (lettre en gras), nom du préfixe à droite en `muted`.
- **Barre vide** : préfixes rappelés en texte cliquable (lettre en accent, nom), résumé de Bilan, puis les sections habituelles.
- **Liste** : sections en MAJUSCULES grasses 10,5 px ; titres en gras ; ligne active `sel_bg` + barre d'accent ; touches dessinées (↵, Maj ↵) seulement sur la ligne active.
- **Pied** 40 px : touches en gras suivies de leur effet (sans capsules), bouton « Accueil » à droite.
- **Accueil** : une feuille de verre centrée (1400 × 820 au plus) sur le fond flouté, accent tiré de l'image (sauf accent « Choisi »). Tête : recherche, date et heure (Segoe UI Black, chargée seulement à la 1re ouverture de l'accueil), résumé de Bilan (clic : ouvrir Bilan). Corps en trois colonnes à filets fins : **Reprendre** (le dernier lancé en grand avec sa jaquette 240 × 360 ou son icône 64 px, les suivants en liste avec « il y a 3 h »), **Fréquents** (liste avec le nombre de lancements), **Projets** (récents par `d`, puis ceux de C:\Dev) et actions (Veille, Mode jeu, Verrouiller ; 2e clic pour confirmer). Pied : message ou gestes, bouton « Apparence » (réglages du socle à la place du corps). Une recherche remplace le corps par la liste de résultats.
- **Apparition** : inchangée (110 ms de fondu et 10 px de glissement). Animations : survol des lignes seulement (150 ms, socle).
- Retirés de la maquette : « Bonsoir. », halo d'accent, ombres colorées, cartes identiques en dégradé, tuiles 4 × 2, pastilles de projets colorées, capsules des touches du pied et des préfixes.
- Icône : barre crème avec chevron bleu sur fond bleu nuit (`assets/make_icon.py`).

## 5. Conventions
- Réglages `%APPDATA%\Lanceur\settings.json` : `demarrage`, `appris` (usage par clé, dernier choix par requête), `snippets` (`;nom` → texte copié), `derniere` (pour `!`), `langue` (vide = Windows), `apparence` (socle : fond, vues, accent, animations ; accent « De l'appli » par défaut). Glisser une image (ou un dossier) sur la barre ou l'accueil : nouveau fond. `snippets` et `langue` sont relus à chaque ouverture : on peut les éditer à la main.
- Texte visible : toujours `tr!` (le test `anglais_complet` refuse un texte sans anglais). La clé d'apprentissage des commandes reste le nom français. Cache `%LOCALAPPDATA%\Lanceur\taux-bce.xml`.
- Clavier : ↑↓, Entrée, Maj+Entrée (dossier), Tab (compléter), Échap (vider puis fermer). Une action risquée (veille, tuer, mode jeu, couper un serveur) demande Entrée deux fois.
- Processus externes sans console (`CREATE_NO_WINDOW`) et avec délai ; tuer un processus : chemin de l'exe revérifié sur la poignée.
- Mode test (§0) : ni raccourci global, ni icône, ni clé Run, ni instance unique (jamais de message à la vraie instance) ; fenêtre créée inactive, opacité 0 avant d'apparaître. Réglages écrits dans `%APPDATA%\LanceurTest` (lus de là s'ils existent, sinon les vrais en lecture), fonds et grandes jaquettes dans `%LOCALAPPDATA%\LanceurTest`. Variables : `LANCEUR_FOND=<image>` (fond de capture, jamais enregistré), `LANCEUR_ACCUEIL=1|apparence`. Sans `LANCEUR_CAPTURE`, plus aucune image redemandée (CPU au repos mesurable).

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

## 8. Limites connues
- Non vérifiés à la main (§0 : aucune entrée simulée) : Alt+Espace réel, prise de focus, lecture de la sélection dans de vraies apps, volume/muet/sortie audio (IPolicyConfig jamais exécuté), verrouiller/veille/corbeille, menu de l'icône.
- La sélection est lue avant d'ouvrir la barre (35 ms max) ; une app lente répond trop tard et la sélection arrive après coup (ou pas).
- Noms de fichiers en minuscules quand ils viennent de l'index de l'Explorateur (il les stocke repliés).
- RAM : l'index de fichiers en coûte l'essentiel.
- `cargo test` : 41 tests (moteur, calcul, sources, marqueurs, Win32 en lecture seule).

## 9. Pistes (à valider)
- Apps du Store (shell:AppsFolder), Ctrl+chiffre pour choisir la n-ième ligne, aperçu de fichier par le Lecteur, historique de calculs.
