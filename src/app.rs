//! État et dessin de la barre. Le dessin renvoie des actions, exécutées ensuite sur un thread.
use crate::capture::Capture;
use crate::integr;
use crate::moteur::{self, Action, Appris, Apps, Ico, Req, Res, Sys};
use crate::sources::{self, Fichiers, Item};
use egui::{Color32, FontId, Key, Modifiers, Rect, Sense, Ui, pos2, vec2};
use socle::theme::fond::{Cadrage, Calques, Fond, Source, Teintes};
use socle::theme::{Apparence, Habillage, ModeAccent};
use serde::{Deserialize, Serialize};
use socle::tr;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

pub const ANCIEN: &str = "Lanceur";
pub const NOUVEAU: &str = "Launcher";
static NOM: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

fn renommage_force() -> bool {
    std::env::var_os("SOCLE_RENOMMAGE").is_some_and(|v| v == "1")
}

/// Tout au début de `main` : déplace les données de l'ancien nom Lanceur (hors mode test, sauf
/// `SOCLE_RENOMMAGE=1`). Le nom renvoyé sert à tout pendant la session.
pub fn init_nom() -> &'static str {
    *NOM.get_or_init(|| if !socle::testmode::enabled() || renommage_force() { socle::instance::renommage(ANCIEN, NOUVEAU) } else { NOUVEAU })
}

/// Nom des dossiers et de l'instance : Launcher (Lanceur si l'ancien tourne encore ou si la copie a échoué).
pub fn app() -> &'static str {
    NOM.get().copied().unwrap_or(NOUVEAU)
}
/// Textes anglais (la clé est le texte français).
const EN: &str = include_str!("../lang/en.txt");

/// À appeler avant tout texte affiché. `""` = langue de Windows.
pub fn langue(choix: &str) {
    socle::i18n::init(&[("en", EN)], choix);
}
/// Mesures de la maquette A (points) : barre de 700, coins de 20, champ de 64, lignes de 54
/// (actions : 44) espacées de 2, sections, pied de 40, préfixes 16 sous la barre.
pub const LARGEUR: f32 = 700.0;
/// Bureau visible autour de la barre (son ombre) ; en bas, la rangée des préfixes.
pub const MARGE: f32 = 32.0;
pub const MARGE_BAS: f32 = 80.0;
const RAYON: f32 = 20.0;
const CHAMP: f32 = 64.0;
const LIGNE: f32 = 56.0;
const LIGNE_ACTION: f32 = 46.0;
const LIGNE_CALC: f32 = 68.0;
const SECTION_1: f32 = 30.0;
const SECTION: f32 = 20.0;
const BAS_LISTE: f32 = 18.0;
const BILAN: f32 = 30.0;
const PIED: f32 = 40.0;
/// Place du bandeau de mise à jour (avancement, ou échec avec ses boutons).
const BANDEAU_MAJ: f32 = 132.0;
/// Hauteur maximale de la liste (au-delà : défilement qui suit la sélection).
const LISTE_MAX: f32 = 470.0;

/// Fenêtre de la barre la plus haute (points) : la capture du bureau la couvre.
pub fn fenetre_max() -> (f32, f32) {
    (LARGEUR + 2.0 * MARGE, MARGE + CHAMP + BILAN + LISTE_MAX + BAS_LISTE + PIED + MARGE_BAS)
}

/// Raccourci de l'accueil par défaut (libre sur Windows 11 : vérifié par `RegisterHotKey`).
pub const RACCOURCI_ACCUEIL: &str = "Alt+Maj+Espace";

fn raccourci_defaut() -> String {
    RACCOURCI_ACCUEIL.into()
}

/// Raccourci de la barre par défaut.
pub const RACCOURCI_BARRE: &str = "Alt+Espace";

fn barre_defaut() -> String {
    RACCOURCI_BARRE.into()
}

/// Éditeur des raccourcis (état de capture d'egui).
pub fn id_raccourcis() -> egui::Id {
    egui::Id::unique("lanceur-raccourcis")
}

#[path = "accueil.rs"]
mod accueil;

/// Où écrire réglages et caches : jamais dans ceux de l'utilisateur en mode test (règle n° 0).
pub fn ecriture() -> &'static str {
    if socle::testmode::enabled() && !renommage_force() { "LauncherTest" } else { app() }
}

/// Le lanceur est rose (identité `LANCEUR`) : l'accent n'est pas tiré du fond d'écran par défaut.
fn apparence_defaut() -> Apparence {
    Apparence { accent: ModeAccent::Appli, ..Apparence::default() }
}

/// Flou du verre assez faible pour que le socle le tire de la base (moins de 8 px) : la barre
/// prépare alors son verre depuis la capture pleine taille, sinon il serait flou quand même.
fn verre_net(flou_verre: f32) -> bool {
    flou_verre < 0.2
}

/// Fond assez peu flou pour que le socle garde la base à pleine taille (moins de 2 px) :
/// l'accueil prépare alors son verre depuis la capture pleine taille (sinon le bureau, et le
/// verre qui en vient quand son flou est faible, seraient doux). Sinon : capture au quart.
fn fond_net(flou: f32) -> bool {
    flou * 64.0 < 2.0
}

/// Fenêtre dans son écran, en pixels physiques : la barre montre la partie du fond qui est
/// derrière elle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vitre {
    pub ox: i32,
    pub oy: i32,
    pub mw: u32,
    pub mh: u32,
}

/// Préfixes affichés en puce : (tête tapée, libellé, icône).
const PREFIXES: &[(&str, &str, socle::icons::Icon)] = &[
    ("p", "Jeux", socle::icons::Icon::Gamepad),
    ("d", "Projets", socle::icons::Icon::Code),
    ("y", "Tube", socle::icons::Icon::Play),
    ("v", "Clip", socle::icons::Icon::History),
    ("t", "Tasks", socle::icons::Icon::Check),
    ("n", "Control", socle::icons::Icon::Moon),
    ("k", "Lookout", socle::icons::Icon::Bolt),
    ("c", "Claude", socle::icons::Icon::Terminal),
    ("g", "Google", socle::icons::Icon::Link),
    ("yt", "YouTube", socle::icons::Icon::Play),
    ("gh", "GitHub", socle::icons::Icon::Git),
];

/// Ligne affichée : en-tête de section ou résultat.
enum Ligne {
    Section(String),
    Res(usize),
}

/// Section d'un résultat : imposée par le moteur, sinon déduite de son icône.
fn section(r: &Res) -> &str {
    if let Some(s) = &r.section {
        return s;
    }
    match r.ico {
        Ico::Calc => tr!("Calcul"),
        Ico::App | Ico::Maison => "Apps",
        Ico::Jeu => tr!("Jeux"),
        Ico::Dossier | Ico::Fichier => tr!("Fichiers"),
        Ico::Code | Ico::Terminal | Ico::Git if r.cle.as_deref().is_some_and(|c| c.starts_with("dev:")) => tr!("Projets"),
        Ico::Claude => tr!("Sessions Claude"),
        Ico::Memoire => "Clip",
        Ico::Tache => tr!("Tâches"),
        Ico::Video => "Tube",
        Ico::Web => "Web",
        _ => tr!("Actions"),
    }
}

/// Clé d'image → pixels (thread des icônes).
fn charger_icone(k: &str, jaq: &std::path::Path, steam: Option<&std::path::Path>) -> Option<crate::icones::Img> {
    if let Some(chemin) = k.strip_prefix("p:") {
        return crate::icones::icone(chemin, 32);
    }
    // Accueil : grandes icônes et grandes jaquettes (cache à part, pour ne pas écraser les petites).
    if let Some(chemin) = k.strip_prefix("P:") {
        return crate::icones::icone(chemin, 64);
    }
    if let Some(rest) = k.strip_prefix("J:") {
        let mut it = rest.splitn(3, '|');
        let (cle, appid, url) = (it.next()?, it.next()?.parse::<u64>().ok(), it.next().filter(|u| !u.is_empty()));
        let grandes = socle::paths::cache_dir(ecriture()).join("jaquettes").join("grandes");
        return crate::icones::jaquette(cle, url, steam, appid, &grandes, 240, 360);
    }
    if let Some(ext) = k.strip_prefix("t:") {
        return crate::icones::icone_type(ext, ext == "/", 32);
    }
    let rest = k.strip_prefix("j:")?;
    let mut it = rest.splitn(3, '|');
    let (cle, appid, url) = (it.next()?, it.next()?.parse::<u64>().ok(), it.next().filter(|u| !u.is_empty()));
    crate::icones::jaquette(cle, url, steam, appid, jaq, 52, 76)
}

pub static UPDATER: socle::update::Updater = socle::update::Updater { repo: "Desarrh/launcher", current: env!("CARGO_PKG_VERSION"), asset_suffix: "windows-x64.zip", exe_name: Some("Launcher.exe") };

fn vrai() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
pub struct Settings {
    /// Démarrer avec Windows (entrée Run écrite au lancement).
    #[serde(default = "vrai")]
    pub demarrage: bool,
    #[serde(default)]
    pub appris: Appris,
    /// `;nom` → texte copié.
    #[serde(default)]
    pub snippets: BTreeMap<String, String>,
    #[serde(default)]
    pub derniere: Option<Res>,
    /// Mises à jour (socle) : vérification quotidienne et date de la dernière.
    #[serde(default)]
    pub maj: socle::ui::maj::Reglages,
    /// `fr`, `en`, ou vide = langue de Windows.
    #[serde(default)]
    pub langue: String,
    /// Fond, accent, animations (socle).
    #[serde(default = "apparence_defaut")]
    pub apparence: Apparence,
    /// Résultats épinglés (barre vide, accueil), dans l'ordre où ils ont été épinglés.
    #[serde(default)]
    pub epingles: Vec<Res>,
    /// Espaces de travail (voir `espace.rs`).
    #[serde(default)]
    pub espaces: Vec<crate::espace::Espace>,
    /// Dernier espace ouvert (pour « espace jeu »).
    #[serde(default)]
    pub espace_actif: Option<String>,
    /// Étapes de la bascule vers le jeu déjà faites, à défaire au retour.
    #[serde(default)]
    pub bascule: Vec<String>,
    /// Raccourci global qui ouvre l'accueil directement (vide = aucun).
    #[serde(default = "raccourci_defaut")]
    pub raccourci_accueil: String,
    /// Raccourci global de la barre (vide = aucun : icône de notification seulement).
    #[serde(default = "barre_defaut")]
    pub raccourci_barre: String,
}

impl Default for Settings {
    fn default() -> Self {
        let mut snippets = BTreeMap::new();
        snippets.insert(tr!("exemple").into(), tr!("Texte copié par ;exemple — modifie la liste dans « Paramètres de Launcher ».").into());
        Settings { demarrage: true, appris: Appris::default(), snippets, derniere: None, maj: Default::default(), langue: String::new(), apparence: apparence_defaut(), epingles: vec![], espaces: vec![], espace_actif: None, bascule: vec![], raccourci_accueil: raccourci_defaut(), raccourci_barre: barre_defaut() }
    }
}

impl Settings {
    /// Mode test : les réglages de test s'ils existent (captures), sinon les vrais, en lecture.
    pub fn load() -> Self {
        let test = socle::settings::path(ecriture());
        socle::settings::load(if test.exists() { ecriture() } else { app() })
    }
}

/// Ce qui se lit lentement (apps, jeux, projets, apps maison, taux).
pub struct Donnees {
    pub items: Vec<Item>,
    pub index: socle::fuzzy::Index,
    pub projets: Vec<std::path::PathBuf>,
    pub apps: Apps,
    pub taux: crate::calc::Rates,
}

pub fn charger(reseau: bool) -> Donnees {
    if let Some(d) = donnees_test() {
        return d;
    }
    let items = sources::items();
    let mut index = socle::fuzzy::Index::new();
    for it in &items {
        index.push(&it.nom, 0);
    }
    let t0 = Instant::now();
    let apps = integr::detecter();
    if std::env::var_os("LANCEUR_MESURE").is_some() {
        eprintln!("détection des applis : {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0);
    }
    Donnees { items, index, projets: sources::projets(), apps, taux: integr::taux(reseau) }
}

/// Mode test : `LANCEUR_DONNEES=<fichier.json>` (`items`, `projets`) remplace les apps, jeux,
/// projets et fichiers de la machine : captures sans aucune donnée réelle.
fn donnees_test() -> Option<Donnees> {
    #[derive(Deserialize)]
    struct T {
        items: Vec<Item>,
        projets: Vec<std::path::PathBuf>,
        /// Fausses applis (scripts qui répondent comme les vraies) : `control`, `viewer`, `ultimate`.
        #[serde(default)]
        exes: HashMap<String, std::path::PathBuf>,
    }
    let f = std::env::var_os("LANCEUR_DONNEES").filter(|_| socle::testmode::enabled())?;
    let t: T = serde_json::from_slice(&std::fs::read(f).ok()?).ok()?;
    let mut index = socle::fuzzy::Index::new();
    for it in &t.items {
        index.push(&it.nom, 0);
    }
    let x = |n: &str| Some(std::path::PathBuf::from(format!("{n}.exe")));
    let mut apps = Apps { code: x("Code"), wt: x("wt"), memoire_cherche: true, taches_cli: true, penombre_cli: true, ..Apps::default() };
    if let Some(c) = t.exes.get("control") {
        (apps.control, apps.penombre, apps.control_scene, apps.control_micro, apps.control_son) = (Some(c.clone()), Some(c.clone()), true, true, true);
    }
    if let Some(l) = t.exes.get("lookout") {
        (apps.vigie, apps.vigie_pause) = (Some(l.clone()), true);
    }
    if let Some(c) = t.exes.get("clip") {
        (apps.memoire, apps.memoire_snippets) = (Some(c.clone()), true);
    }
    if let Some(v) = t.exes.get("viewer") {
        (apps.viewer, apps.viewer_convert) = (Some(v.clone()), true);
    }
    if let Some(u) = t.exes.get("ultimate") {
        (apps.ultimate, apps.ultimate_play, apps.ultimate_pick) = (Some(u.clone()), true, true);
    }
    Some(Donnees { items: t.items, index, projets: t.projets, apps, taux: Default::default() })
}

/// Clé d'un verre préparé à partir de la capture : refait quand l'un de ces réglages change.
#[derive(Clone, Debug, PartialEq)]
struct CleVerre {
    accueil: bool,
    capture: u64,
    fond: Fond,
    teintes: Teintes,
}

enum MsgVerre {
    Calques(CleVerre, Calques),
    /// Écran entier réduit au quart (accueil), pour la capture n ; bureau derrière la barre ;
    /// écran entier pleine taille (accueil net, voir `fond_net`).
    Ecran(u64, Arc<image::RgbaImage>, Option<Arc<Capture>>, Option<Arc<Capture>>),
}

/// Copie des calques (le socle les prend par valeur).
fn copie(c: &Calques) -> Calques {
    Calques { w: c.w, h: c.h, base: c.base.clone(), bw: c.bw, bh: c.bh, verre: c.verre.clone(), vw: c.vw, vh: c.vh, accent: c.accent, texte_lisible_sur_base: c.texte_lisible_sur_base, verre_lisible: c.verre_lisible, voile_min: c.voile_min, chemin: None }
}

/// Mêmes réglages, sans les pixels.
fn coquille(c: &Calques) -> Calques {
    Calques { w: c.w, h: c.h, base: vec![], bw: c.bw, bh: c.bh, verre: vec![], vw: c.vw, vh: c.vh, accent: c.accent, texte_lisible_sur_base: c.texte_lisible_sur_base, verre_lisible: c.verre_lisible, voile_min: c.voile_min, chemin: None }
}

/// Minutes en « 5 h 12 » ou « 52 min ».
pub fn duree(m: u32) -> String {
    if m >= 60 { format!("{} h {:02}", m / 60, m % 60) } else { format!("{m} min") }
}

/// Bilan du jour : chiffres de `--chiffres` (écran et jeu en minutes, commits de la semaine) ou,
/// à défaut, la ligne de `--resume`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Bilan {
    ligne: String,
    chiffres: Option<[Option<u32>; 3]>,
}

impl Bilan {
    fn texte(&self) -> String {
        match self.chiffres {
            Some(c) => {
                let mut v: Vec<String> = [tr!("écran"), tr!("jeu")].iter().zip(c).filter_map(|(l, m)| m.map(|m| format!("{l} {}", duree(m)))).collect();
                v.extend(c[2].map(|n| tr!("{n} commits", n = n)));
                v.join(" · ")
            }
            None => self.ligne.clone(),
        }
    }
}

enum Evt {
    BilanChiffres(Option<[Option<u32>; 3]>),
    Donnees(Arc<Donnees>),
    Fichiers(Arc<Fichiers>, Option<std::time::SystemTime>),
    Async(Req, Vec<Res>),
    Fait(Result<Option<String>, String>),
    SnippetsClip(Vec<moteur::SnippetClip>),
    /// Fin d'une commande d'espace.
    Espace(crate::espace::Resultat),
    /// Fin d'une conversion Viewer : chemin du fichier créé.
    Converti(Result<Option<String>, String>),
    /// Fin d'un `--action` : ce qu'il a appris, et sa « dernière action ».
    Action(Result<Option<String>, String>, Appris, Option<Res>),
    Icone(String, Option<crate::icones::Img>),
}

pub struct App {
    ctx: egui::Context,
    pub pal: socle::theme::Palette,
    pub s: Settings,
    saver: socle::settings::Saver,
    d: Arc<Donnees>,
    charge_le: Instant,
    fichiers: Option<Arc<Fichiers>>,
    fichiers_date: Option<std::time::SystemTime>,
    q: String,
    q_calc: Option<String>,
    res: Vec<Res>,
    i: usize,
    confirm: Option<usize>,
    sel: Option<String>,
    msg: Option<(String, bool)>,
    asyncs: HashMap<Req, Vec<Res>>,
    en_cours: HashSet<Req>,
    tx: Sender<Evt>,
    rx: Receiver<Evt>,
    /// Mises à jour (socle) : recherche, installation, pastille, bandeau.
    maj: socle::ui::maj::MiseAJour,
    /// Le bandeau de mise à jour était dessiné à la dernière image : la barre lui laisse sa place.
    maj_actif: bool,
    /// Snippets de Clip (noms et champs), relus à l'ouverture et non pendant la frappe.
    snippets_clip: Vec<moteur::SnippetClip>,
    snippets_clip_le: Option<Instant>,
    /// Assistant « Enregistrer ce qui est ouvert » en cours.
    assistant: Option<crate::espace::Assistant>,
    /// Vrai quand l'utilisateur vient de confirmer la ligne choisie (commande de serveur vue en clair).
    confirme_vu: bool,
    /// Dernier fichier converti : la barre vide propose de l'ouvrir dans Files.
    converti: Option<std::path::PathBuf>,
    /// La barre doit se cacher (lu par la boucle principale).
    pub cacher: bool,
    pub quitter: bool,
    focus: bool,
    /// Texte remplacé par le code (Tab, puce, complétion) : remettre le curseur à la fin.
    curseur_fin: bool,
    /// Préfixe affiché en puce dans le champ (`p`, `y`…) ; `q` ne contient alors que le reste.
    prefixe: Option<&'static str>,
    /// Icônes Windows et jaquettes : clé `Res::img` → texture (None = en cours ou introuvable).
    icones: HashMap<String, Option<egui::TextureHandle>>,
    tx_ico: Sender<String>,
    /// Bilan du jour (barre vide, accueil), avec son heure.
    bilan: Option<(Bilan, Instant)>,
    /// Fond d'image, verre, accent (socle).
    pub hab: Habillage,
    /// Accueil plein écran affiché (sinon la barre).
    pub accueil: bool,
    /// Panneau « Apparence » ouvert dans l'accueil.
    apparence: bool,
    pub vitre: Vitre,
    /// Police « affiche » : 0 absente, 1 ajoutée (active à l'image suivante), 2 prête.
    affiche: u8,
    /// Contenu de l'accueil, calculé à son ouverture.
    vitrine: Option<accueil::Vitrine>,
    /// Accueil : action à confirmer par un 2e clic (sa clé).
    confirm_clic: Option<String>,
    /// Bureau net derrière la fenêtre de la barre (taille maximale), et l'écran entier réduit au
    /// quart (accueil). Jamais écrits sur disque.
    net: Option<Arc<Capture>>,
    ecran4: Option<Arc<image::RgbaImage>>,
    /// Écran entier pleine taille, gardé seulement fenêtre ouverte et fond net (accueil net).
    ecran_plein: Option<Arc<Capture>>,
    capture_n: u64,
    verre_barre: Option<(CleVerre, Arc<Calques>)>,
    verre_accueil: Option<(CleVerre, Arc<Calques>)>,
    verre_en_cours: Vec<CleVerre>,
    /// Verre actuellement imposé au socle (palette translucide, composition de l'accueil).
    impose: Option<CleVerre>,
    tx_verre: Sender<MsgVerre>,
    rx_verre: Receiver<MsgVerre>,
    /// Barre dans la fenêtre, en pixels physiques : x0, y0, x1, y1, rayon.
    barre_px: [i32; 5],
    /// Ombre de la barre (opacité par pixel), pour cette taille de fenêtre et cette barre.
    ombre: Option<((usize, usize, [i32; 5]), Vec<u8>)>,
    /// Raccourci (barre ou accueil) demandé au thread du fond (lu par la boucle principale).
    pub raccourci_change: Option<(crate::fond::Cible, String)>,
    /// Un raccourci est en cours de saisie dans les réglages : les raccourcis globaux et les
    /// touches de la barre sont suspendus.
    pub en_capture: bool,
    /// Zoom d'egui pour la barre (1 ; échelle imposée en mode test).
    pub zoom_barre: f32,
    /// Une capture est en cours d'usage (fenêtre ouverte) ; zone de la fenêtre de la barre.
    capture_active: bool,
    zone: (i32, i32, u32, u32),
    /// Dernier verre de l'accueil, gardé fenêtre cachée (déjà très flou) : l'accueil s'ouvre
    /// tout de suite avec lui, le verre frais le remplace dès qu'il est prêt.
    dernier_accueil: Option<(CleVerre, Arc<Calques>)>,
    /// Voile de la barre en attendant son verre : couleur moyenne du bureau, teintée comme lui.
    voile: u32,
}

impl App {
    pub fn new(ctx: &egui::Context, s: Settings, d: Donnees) -> App {
        socle::theme::install_fonts_with(ctx, socle::theme::FontOptions { bold: true, ..Default::default() });
        let mut hab = Habillage::new(ctx, socle::theme::identite::LANCEUR, s.apparence.clone(), socle::theme::system_dark(ctx));
        if socle::testmode::enabled() {
            // Captures : `LANCEUR_FOND` (image fournie avec Windows) tient lieu d'écran derrière la fenêtre.
            hab.set_dossier_cache("LauncherTest");
            // thèmes partagés et niveau du Centre : jamais ceux de l'utilisateur (règle n° 0)
            let t = std::env::temp_dir().join("LauncherTest");
            hab.set_dossier_socle(t.join("Socle"));
            hab.set_fichier_centre(std::env::var_os("LANCEUR_CENTRE").map_or_else(|| t.join("niveau-ecran.txt"), Into::into));
        } else if app() != NOUVEAU {
            // ancien nom gardé pour cette session (Lanceur tourne encore ou copie échouée)
            hab.set_dossier_cache(app());
        }
        let pal = *hab.palette();
        let maj0 = s.maj.clone();
        let (tx, rx) = channel();
        let (tx_verre, rx_verre) = channel();
        // Un seul thread pour les icônes (COM, cache disque des jaquettes) : rien ne bloque l'interface.
        let (tx_ico, rx_ico) = channel::<String>();
        {
            let (tx, c) = (tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                let jaq = socle::paths::cache_dir(app()).join("jaquettes");
                let _ = std::fs::create_dir_all(&jaq);
                let steam = sources::steam_path();
                while let Ok(k) = rx_ico.recv() {
                    let img = std::panic::catch_unwind(|| charger_icone(&k, &jaq, steam.as_deref())).ok().flatten();
                    let _ = tx.send(Evt::Icone(k, img));
                    c.request_repaint();
                }
            });
        }
        let mut app = App {
            ctx: ctx.clone(),
            pal,
            s,
            saver: socle::settings::Saver::debounced(Duration::from_millis(400), Duration::from_secs(3)),
            d: Arc::new(d),
            charge_le: Instant::now(),
            fichiers: None,
            fichiers_date: None,
            q: String::new(),
            q_calc: None,
            res: vec![],
            i: 0,
            confirm: None,
            sel: None,
            msg: socle::crash::pending_toast(app(), "Launcher").map(|m| (m, true)),
            asyncs: HashMap::new(),
            en_cours: HashSet::new(),
            tx,
            rx,
            maj: socle::ui::maj::MiseAJour::new(UPDATER.clone(), maj0),
            maj_actif: false,
            snippets_clip: vec![],
            snippets_clip_le: None,
            assistant: None,
            confirme_vu: false,
            converti: None,
            cacher: false,
            quitter: false,
            focus: true,
            curseur_fin: false,
            prefixe: None,
            icones: HashMap::new(),
            tx_ico,
            bilan: None,
            hab,
            accueil: false,
            apparence: false,
            vitre: Vitre::default(),
            affiche: 0,
            vitrine: None,
            confirm_clic: None,
            net: None,
            ecran4: None,
            ecran_plein: None,
            capture_n: 0,
            verre_barre: None,
            verre_accueil: None,
            verre_en_cours: vec![],
            impose: None,
            tx_verre,
            rx_verre,
            barre_px: [0; 5],
            ombre: None,
            raccourci_change: None,
            en_capture: false,
            zoom_barre: 1.0,
            capture_active: false,
            zone: (0, 0, 0, 0),
            dernier_accueil: None,
            voile: 0,
        };
        app.charger_fichiers();
        app.recharger(); // taux de change du jour, en fond
        // Captures : `LANCEUR_MAJ=cours|echec` montre le bandeau de mise à jour sans rien télécharger.
        if socle::testmode::enabled() && let Ok(m) = std::env::var("LANCEUR_MAJ") {
            use socle::update::{Erreur, Etape, Etat, Release};
            let r = Release { version: "9.9.9".into(), tag: "v9.9.9".into(), url: String::new(), page: String::new(), notes: String::new(), sha256: String::new() };
            let etat = if m == "echec" { Etat::Echec(Erreur::Connexion) } else { Etat::EnCours { etape: Etape::Telechargement, part: 0.4 } };
            app.maj.montrer(Some(r), etat, std::env::var_os("LANCEUR_COPPER").is_some());
            app.maj_actif = true;
        }
        app
    }

    /// À chaque image, et aussi fenêtre cachée (au plus une fois par heure, plus à l'arrivée d'une
    /// réponse) : la recherche quotidienne part d'ici. Vrai : la nouvelle version tourne, quitter.
    pub fn maj_debut(&mut self) -> bool {
        if self.maj.debut(&self.ctx) {
            self.s.maj = self.maj.reglages.clone();
            self.saver.touch();
        }
        // un échec arrivé fenêtre cachée : la barre lui laisse sa place à la prochaine ouverture
        if self.maj.etat() != socle::update::Etat::Repos {
            self.maj_actif = true;
        }
        let v = self.maj.disponible().map(|r| r.tag.clone());
        crate::fond::version_dispo(v);
        self.maj_terminee()
    }

    /// `f` est appelée (sur un autre fil) à chaque changement d'une installation : fenêtre cachée,
    /// egui n'annonce pas les demandes d'image suivantes.
    pub fn maj_reveil(&mut self, f: impl Fn() + Send + Sync + 'static) {
        self.maj.reveiller_par(f);
    }

    /// Lance l'installation (pastille, résultat, menu de l'icône) ; le bandeau donne l'avancement.
    pub fn maj_installer(&mut self) {
        self.flush();
        self.maj_actif = true;
        self.maj.installer(&self.ctx);
    }

    fn fond(&self, f: impl FnOnce() -> Evt + Send + 'static) {
        let (tx, c) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            if let Ok(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
                let _ = tx.send(e);
            }
            c.request_repaint();
        });
    }

    /// Comme `fond`, pour une action lancée et pas finie (conversion, espace, commande) : Copper
    /// ne ferme pas Launcher tant qu'elle dure.
    fn fond_occupe(&self, f: impl FnOnce() -> Evt + Send + 'static) {
        let o = socle::copper::Occupe::nouveau();
        self.fond(move || {
            let _o = o;
            f()
        });
    }

    /// Index des fichiers : celui de l'Explorateur s'il existe (relu s'il a changé), sinon parcours à nous.
    fn charger_fichiers(&mut self) {
        if socle::testmode::enabled() && std::env::var_os("LANCEUR_DONNEES").is_some() {
            return; // captures : aucun fichier de la machine
        }
        let f = sources::index_explorateur();
        let date = f.as_ref().and_then(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok());
        if self.fichiers.is_some() && (date.is_none() || date == self.fichiers_date) {
            return;
        }
        self.fichiers_date = date; // évite deux chargements en parallèle
        self.fond(move || {
            let fx = f.as_deref().filter(|_| date.is_some()).and_then(sources::lire_explorateur).unwrap_or_else(sources::parcourir);
            Evt::Fichiers(Arc::new(fx), date)
        });
    }

    fn recharger(&mut self) {
        self.charge_le = Instant::now();
        self.fond(move || Evt::Donnees(Arc::new(charger(true))));
    }

    /// Ouverture par Alt+Espace : barre vide, sélection éventuelle, données rafraîchies si vieilles.
    pub fn ouvrir(&mut self, sel: Option<String>) {
        self.relire_snippets();
        self.relire_snippets_clip();
        self.converti = None;
        self.q.clear();
        self.prefixe = None;
        if socle::testmode::enabled() {
            // Captures : des valeurs de test (`ecran=312;concentre=220;jeu=65` ou une ligne), jamais l'activité réelle.
            self.bilan = std::env::var("LANCEUR_BILAN").ok().map(|b| {
                let c = integr::lire_chiffres(&b);
                let chiffres = c.iter().any(Option::is_some).then_some(c);
                (Bilan { ligne: if chiffres.is_some() { String::new() } else { b }, chiffres }, Instant::now())
            });
        } else if (self.d.apps.bilan_resume || self.d.apps.bilan_chiffres) && self.bilan.as_ref().is_none_or(|b| b.1.elapsed() > Duration::from_secs(600)) {
            self.bilan = Some((Bilan::default(), Instant::now()));
            let apps = self.d.apps.clone();
            if apps.bilan_chiffres {
                self.fond(move || Evt::BilanChiffres(integr::bilan_chiffres(&apps)));
            } else {
                self.fond(move || Evt::Async(Req::Bilan, integr::faire(&Req::Bilan, &apps)));
            }
        }
        self.sel = sel.filter(|s| s.chars().count() <= 20_000);
        self.asyncs.clear();
        self.msg = self.msg.take().filter(|m| m.1);
        self.focus = true;
        self.calculer();
        if self.charge_le.elapsed() > Duration::from_secs(600) {
            self.recharger();
        }
        self.charger_fichiers();
    }

    pub fn set_selection(&mut self, s: String) {
        self.sel = Some(s);
        self.calculer();
    }

    /// Texte complet de la requête (préfixe en puce + saisie).
    fn texte(&self) -> String {
        match self.prefixe {
            Some(p) => format!("{p} {}", self.q),
            None => self.q.clone(),
        }
    }

    fn vide(&self) -> bool {
        self.prefixe.is_none() && self.q.trim().is_empty()
    }

    fn dispo(&self, t: &str) -> bool {
        let a = &self.d.apps;
        match t {
            "y" => a.tube.is_some(),
            "v" => a.memoire_cherche,
            "c" => a.claude.is_some(),
            "t" => a.taches_cli,
            "n" => a.penombre_cli,
            _ => true,
        }
    }

    /// `p hades` tapé en entier : la tête passe en puce si l'app correspondante est là.
    fn normaliser(&mut self) {
        if self.prefixe.is_some() {
            return;
        }
        let Some((tete, reste)) = self.q.split_once(' ') else { return };
        let tete = tete.to_lowercase();
        if let Some(&(t, _, _)) = PREFIXES.iter().find(|x| x.0 == tete && self.dispo(x.0)) {
            self.prefixe = Some(t);
            self.q = reste.to_string();
        }
    }

    fn puces(&self) -> Vec<(&'static str, &'static str, socle::icons::Icon)> {
        let mut v: Vec<_> = PREFIXES.iter().copied().filter(|x| !matches!(x.0, "yt" | "gh") && (x.0 != "k" || self.d.apps.vigie.is_some()) && self.dispo(x.0)).collect();
        v.push((";", "Snippets", socle::icons::Icon::Copy));
        v
    }

    /// Rayon de la barre : celui de la maquette, sinon le choix de l'utilisateur (Apparence).
    fn rayon(&self) -> f32 {
        self.hab.apparence.arrondi.map_or(RAYON, f32::from)
    }

    /// Rayon d'une carte de la maquette, à l'échelle des coins choisis (Apparence).
    fn coin(&self, r: f32) -> f32 {
        self.hab.apparence.arrondi.map_or(r, |a| (r * f32::from(a) / RAYON).round())
    }

    /// Hauteur d'une ligne de la maquette à la densité choisie.
    fn haut(&self, h: f32) -> f32 {
        (h * self.hab.densite()).round()
    }

    /// Lignes et leur pas (hauteur + 2 points d'écart) : sections, résultats (actions plus basses).
    fn lignes(&self) -> Vec<(Ligne, f32)> {
        let mut v = vec![];
        let mut sec = "";
        for (i, r) in self.res.iter().enumerate() {
            let s = section(r);
            if s != sec {
                v.push((Ligne::Section(s.to_string()), self.haut(if v.is_empty() { SECTION_1 } else { SECTION })));
                sec = s;
            }
            let h = self.haut(if r.ico == Ico::Calc && !self.vide() {
                LIGNE_CALC
            } else if style_action(r) {
                LIGNE_ACTION
            } else {
                LIGNE
            });
            v.push((Ligne::Res(i), h));
        }
        v
    }

    /// Épinglé (même clé, ou même titre et même action).
    fn epingle(&self, r: &Res) -> Option<usize> {
        self.s.epingles.iter().position(|e| match (&e.cle, &r.cle) {
            (Some(a), Some(b)) => a == b && (e.action == r.action || !a.starts_with("dev:")),
            _ => e.titre == r.titre && e.action == r.action,
        })
    }

    /// Épingle ou désépingle un résultat (clic droit, Ctrl+P). L'ordre d'épinglage est gardé.
    fn basculer_epingle(&mut self, r: &Res) {
        if matches!(r.action, Action::Rien) || r.cle.as_deref() == Some("maj") {
            return;
        }
        match self.epingle(r) {
            Some(i) => {
                self.s.epingles.remove(i);
                self.msg = Some((tr!("Désépinglé : {t}", t = r.titre), false));
            }
            None => {
                let mut e = r.clone();
                e.section = None;
                // images à la taille de la barre (l'accueil les agrandit lui-même)
                e.img = e.img.map(|k| k.replacen("J:", "j:", 1).replacen("P:", "p:", 1));
                self.s.epingles.push(e);
                self.msg = Some((tr!("Épinglé : {t}", t = r.titre), false));
            }
        }
        self.saver.touch();
        self.vitrine = None;
        self.calculer();
    }

    fn bilan_ligne(&self) -> Option<String> {
        self.bilan.as_ref().map(|b| b.0.texte()).filter(|s| !s.is_empty() && self.vide())
    }

    /// Hauteur de la barre (points) : champ, Bilan si la barre est vide, liste, pied.
    pub fn hauteur(&self) -> f32 {
        let liste: f32 = self.lignes().iter().map(|x| x.1).sum::<f32>().min(LISTE_MAX);
        let bilan = if self.bilan_ligne().is_some() { BILAN } else { 0.0 };
        let maj = if self.maj_actif { BANDEAU_MAJ } else { 0.0 };
        CHAMP + bilan + if liste > 0.0 { liste + BAS_LISTE } else { 0.0 } + maj + PIED
    }

    /// Taille de la fenêtre de la barre (points) : la barre, le bureau autour, les préfixes dessous.
    pub fn taille_fenetre(&self) -> (f32, f32) {
        (LARGEUR + 2.0 * MARGE, MARGE + self.hauteur() + MARGE_BAS)
    }

    fn calculer(&mut self) {
        let t0 = Instant::now();
        let (mut res, reqs) = {
            let d = &self.d;
            let cx = moteur::Ctx {
                items: &d.items,
                index: &d.index,
                appris: &self.s.appris,
                taux: &d.taux,
                snippets: &self.s.snippets,
                snippets_clip: &self.snippets_clip,
                espaces: &self.s.espaces,
                projets: &d.projets,
                apps: &d.apps,
                sel: self.sel.as_deref(),
                derniere: self.s.derniere.as_ref(),
                asyncs: &self.asyncs,
            };
            match &self.assistant {
                Some(a) => (a.lignes(&self.q).into_iter().enumerate().map(|(i, (titre, sous, case))| {
                    let titre = match case {
                        Some(c) => format!("{} {titre}", if c { "☑" } else { "☐" }),
                        None => titre,
                    };
                    let mut r = Res::new(if case.is_some() { Ico::App } else { Ico::Repeter }, titre, sous, Action::Espace(moteur::CmdEspace::Assistant(i)));
                    r.section = Some(tr!("Nouvel espace").into());
                    r
                }).collect(), vec![]),
                None => moteur::requete(&self.texte(), &cx),
            }
        };
        // Commandes d'apparence du socle : la barre tient lieu de palette Ctrl+K.
        let t = self.texte();
        if self.assistant.is_none() && self.prefixe.is_none() && t.trim().chars().count() >= 3 {
            for c in self.hab.commandes().into_iter().filter(|c| c.enabled && mots_commencent(&format!("{} {}", c.group, c.label), t.trim())) {
                res.push(Res::new(Ico::Commande, c.label, tr!("Launcher · apparence"), Action::Sys(Sys::Apparence(c.id.clone()))).cle(format!("cmd:{}", c.id)));
            }
        }
        // Après une conversion : proposer d'ouvrir le résultat (Files, sinon l'Explorateur).
        if !self.vide() {
            self.converti = None;
        }
        if self.assistant.is_none() && self.vide() && let Some(p) = &self.converti {
            let nom = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let dossier = p.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
            let action = match &self.d.apps.files {
                Some(f) => Action::Ouvrir { cible: f.to_string_lossy().into_owned(), args: Some(format!("\"{}\"", dossier.replace('"', "'"))), dossier: None },
                None => Action::Reveler(p.to_string_lossy().into_owned()),
            };
            let mut r = Res::new(Ico::Dossier, tr!("Ouvrir dans Files"), nom, action);
            r.alt = Some(Action::Reveler(p.to_string_lossy().into_owned()));
            r.section = Some(tr!("Fichier converti").into());
            res.insert(0, r);
        }
        // Barre vide : les épinglés d'abord (sans doublon dans les récents).
        if self.assistant.is_none() && self.vide() && self.sel.is_none() && !self.s.epingles.is_empty() {
            let ep = self.s.epingles.clone();
            res.retain(|r| r.section.as_deref() == Some(tr!("Dernière action")) || self.epingle(r).is_none());
            let sec = tr!("Épinglés").to_string();
            for (k, mut r) in ep.into_iter().enumerate() {
                r.section = Some(sec.clone());
                res.insert(k, r);
            }
        }
        // Regroupe par section, dans l'ordre de première apparition (le meilleur reste en tête).
        let mut ordre: Vec<String> = vec![];
        for r in &res {
            let s = section(r).to_string();
            if !ordre.contains(&s) {
                ordre.push(s);
            }
        }
        res.sort_by_key(|r| ordre.iter().position(|s| s == section(r)));
        if self.assistant.is_none() && self.vide() && let Some(m) = self.maj.disponible() {
            res.insert(0, Res::new(Ico::Repeter, tr!("Mettre à jour Launcher ({v})", v = m.tag), "", Action::Rien).cle("maj"));
        }
        let texte = self.texte();
        if self.q_calc.as_deref() != Some(texte.as_str()) {
            self.i = 0;
            self.confirm = None;
        }
        if std::env::var_os("LANCEUR_MESURE").is_some() {
            eprintln!("recherche « {texte} » : {:.2} ms", t0.elapsed().as_secs_f64() * 1000.0);
        }
        self.q_calc = Some(texte);
        for r in &res {
            if let Some(k) = &r.img
                && !self.icones.contains_key(k)
            {
                self.icones.insert(k.clone(), None);
                let _ = self.tx_ico.send(k.clone());
            }
        }
        self.i = self.i.min(res.len().saturating_sub(1));
        // La confirmation vaut pour un résultat, pas pour un numéro de ligne : la liste a pu bouger.
        if self.confirm.is_some_and(|c| res.get(c).map(|r| &r.action) != self.res.get(c).map(|r| &r.action)) {
            self.confirm = None;
        }
        self.res = res;
        for r in reqs {
            if !self.en_cours.insert(r.clone()) {
                continue;
            }
            match &r {
                Req::Fichiers(q) => {
                    let Some(fx) = self.fichiers.clone() else {
                        self.en_cours.remove(&r);
                        continue;
                    };
                    let (q, appris) = (q.clone(), self.s.appris.usage.clone());
                    self.fond(move || {
                        let t0 = Instant::now();
                        let mut v: Vec<(i32, Res)> = fx
                            .index
                            .search(&q, 8)
                            .into_iter()
                            .map(|h| {
                                let p = fx.chemin(h.index);
                                let ps = p.to_string_lossy().into_owned();
                                let dir = fx.dossier[h.index];
                                let parent = p.parent().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
                                let mut r = Res::new(if dir { Ico::Dossier } else { Ico::Fichier }, fx.nom(h.index), parent, Action::Ouvrir { cible: ps.clone(), args: None, dossier: None }).cle(ps.clone());
                                r.alt = Some(Action::Reveler(ps.clone()));
                                r.img = Some(if crate::icones::icone_propre(&ps) {
                                    format!("p:{ps}")
                                } else if dir {
                                    "t:/".to_string()
                                } else {
                                    format!("t:{}", p.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default())
                                });
                                let b = appris.get(&ps).map_or(0, |(n, _)| (*n).min(30) as i32 * 10);
                                (h.score + b, r)
                            })
                            .collect();
                        v.sort_by(|a, b| b.0.cmp(&a.0));
                        if std::env::var_os("LANCEUR_MESURE").is_some() {
                            eprintln!("fichiers « {q} » ({} entrées) : {:.1} ms", fx.len(), t0.elapsed().as_secs_f64() * 1000.0);
                        }
                        Evt::Async(r, v.into_iter().map(|x| x.1).collect())
                    });
                }
                _ => {
                    let apps = self.d.apps.clone();
                    self.fond(move || {
                        let v = integr::faire(&r, &apps);
                        Evt::Async(r, v)
                    });
                }
            }
        }
    }

    /// Événements des threads de fond.
    pub fn tick(&mut self) {
        self.en_capture = self.accueil && self.apparence && self.ctx.data(|d| d.get_temp::<usize>(id_raccourcis())).is_some();
        self.hab.debut(&self.ctx);
        if self.maj_debut() {
            self.quitter = true;
        }
        self.pal = *self.hab.palette();
        // Curseur fixe : un curseur qui clignote redessine toute la fenêtre deux fois par
        // seconde (l'accueil couvre l'écran). Le thème est réappliqué quand le fond change.
        if self.ctx.global_style().visuals.text_cursor.blink {
            self.ctx.all_styles_mut(|s| s.visuals.text_cursor.blink = false);
        }
        let mut changer = false;
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Evt::Donnees(d) => {
                    self.d = d;
                    self.vitrine = None;
                    changer = true;
                }
                Evt::Fichiers(f, date) => {
                    self.fichiers = Some(f);
                    self.fichiers_date = date;
                    self.asyncs.retain(|k, _| !matches!(k, Req::Fichiers(_)));
                    self.en_cours.retain(|k| !matches!(k, Req::Fichiers(_)));
                    changer = true;
                }
                Evt::BilanChiffres(Some(c)) => {
                    self.bilan = Some((Bilan { ligne: String::new(), chiffres: Some(c) }, Instant::now()));
                }
                Evt::BilanChiffres(None) => {
                    // `--chiffres` muet : la ligne de `--resume`, comme avant.
                    let apps = self.d.apps.clone();
                    if apps.bilan_resume {
                        self.fond(move || Evt::Async(Req::Bilan, integr::faire(&Req::Bilan, &apps)));
                    }
                }
                Evt::Async(Req::Bilan, v) if self.vide() || !self.asyncs.contains_key(&Req::Bilan) => {
                    let l = v.first().filter(|r| matches!(r.action, Action::Copier(_))).map(|r| r.titre.clone()).unwrap_or_default();
                    self.bilan = Some((Bilan { ligne: l, chiffres: None }, Instant::now()));
                    self.en_cours.remove(&Req::Bilan);
                    self.asyncs.insert(Req::Bilan, v);
                    changer = true;
                }
                Evt::Icone(k, img) => {
                    let t = img.map(|i| self.ctx.load_texture(&k, egui::ColorImage::from_rgba_unmultiplied([i.w as usize, i.h as usize], &i.rgba), egui::TextureOptions::LINEAR));
                    self.icones.insert(k, t);
                }
                Evt::Async(r, v) => {
                    self.en_cours.remove(&r);
                    if matches!(r, Req::Fichiers(_) | Req::Memoire(_) | Req::TachesComprendre(_) | Req::TachesLister(Some(_))) {
                        let meme = std::mem::discriminant(&r);
                        self.asyncs.retain(|k, _| std::mem::discriminant(k) != meme);
                    }
                    self.asyncs.insert(r, v);
                    changer = true;
                }
                Evt::Fait(r) => {
                    match r {
                        Ok(Some(m)) => self.msg = Some((m, false)),
                        Ok(None) => {}
                        Err(e) => self.msg = Some((e, true)),
                    }
                    if matches!(self.res.get(self.i).map(|r| &r.action), Some(Action::Sortie { .. })) {
                        self.asyncs.clear(); // l'état a changé (serveurs coupés…)
                        changer = true;
                    }
                }
                Evt::Espace(r) => {
                    if let Some(e) = r.espace {
                        match self.s.espaces.iter_mut().find(|x| x.nom == e.nom) {
                            Some(x) => *x = e,
                            None => self.s.espaces.push(e),
                        }
                    }
                    if let Some(f) = r.faites {
                        self.s.bascule = f;
                    }
                    if r.actif.is_some() {
                        self.s.espace_actif = r.actif;
                    }
                    self.saver.touch();
                    self.msg = Some((r.message, r.erreur));
                    changer = true;
                }
                Evt::SnippetsClip(v) => {
                    self.snippets_clip = v;
                    changer = true;
                }
                Evt::Converti(r) => match r {
                    Ok(Some(chemin)) => {
                        let p = std::path::PathBuf::from(chemin);
                        self.msg = Some((tr!("Converti : {f}", f = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()), false));
                        self.converti = Some(p);
                        self.q.clear();
                        self.prefixe = None;
                        changer = true;
                    }
                    Ok(None) => {}
                    Err(e) => self.msg = Some((e, true)),
                },
                Evt::Action(r, appris, derniere) => {
                    if let Err(e) = r {
                        self.msg = Some((e, true));
                    }
                    self.s.appris = appris;
                    self.s.derniere = derniere;
                    self.saver.touch();
                    changer = true;
                }
            }
        }
        if changer {
            self.calculer();
        }
        if self.affiche == 1 {
            self.affiche = 2;
        }
        self.suivre_apparence();
        self.tenir_verre();
        if let Some(wait) = self.saver.tick(ecriture(), &self.s) {
            self.ctx.request_repaint_after(wait);
        }
        if let Some(e) = self.saver.take_error() {
            self.msg = Some((e, true));
        }
    }

    pub fn flush(&mut self) {
        let _ = self.saver.flush(ecriture(), &self.s);
    }

    /// Snippets de Clip : relus en fond à l'ouverture (au plus toutes les 20 s), jamais pendant la frappe.
    fn relire_snippets_clip(&mut self) {
        if !self.d.apps.memoire_snippets || self.snippets_clip_le.is_some_and(|t| t.elapsed() < Duration::from_secs(20)) {
            return;
        }
        self.snippets_clip_le = Some(Instant::now());
        let apps = self.d.apps.clone();
        self.fond(move || Evt::SnippetsClip(integr::snippets_clip(&apps)));
    }

    /// La nouvelle version tourne : on enregistre et on ferme (même barre cachée).
    pub fn maj_terminee(&mut self) -> bool {
        let fin = self.maj.terminee();
        if fin {
            self.flush();
        }
        fin
    }

    /// Applique `s.langue`. Les détails des apps et jeux sont fabriqués au chargement : on recharge.
    fn changer_langue(&mut self) {
        langue(&self.s.langue);
        self.bilan = None;
        self.recharger();
    }

    /// Les snippets se modifient à la main dans settings.json : relus avant d'écrire, sinon effacés.
    fn relire_snippets(&mut self) {
        if let Ok(b) = std::fs::read(socle::settings::path(ecriture()))
            && let Ok(s) = serde_json::from_slice::<Settings>(&b)
        {
            self.s.snippets = s.snippets;
            if s.langue != self.s.langue {
                self.s.langue = s.langue;
                self.changer_langue();
            }
        }
    }

    /// Case « Démarrer avec Windows » du menu de l'icône. Écrit tout de suite : la barre est
    /// cachée, rien d'autre ne le ferait avant « Quitter ».
    pub fn set_demarrage(&mut self, on: bool) {
        self.relire_snippets();
        self.s.demarrage = on;
        self.saver.touch();
        self.flush();
    }

    /// Exécute le résultat `i` (`alt` = Maj+Entrée).
    fn choisir(&mut self, i: usize, alt: bool) {
        let Some(r) = self.res.get(i).cloned() else { return };
        let action = if alt { r.alt.clone().unwrap_or(r.action.clone()) } else { r.action.clone() };
        if r.cle.as_deref() == Some("maj") {
            self.maj_installer();
            return;
        }
        if r.confirmer && self.confirm != Some(i) {
            self.confirm = Some(i);
            self.msg = Some((tr!("Entrée encore pour confirmer : {t}", t = r.titre), false));
            return;
        }
        self.confirmer_vu(r.confirmer);
        self.confirm = None;
        self.executer(r, action);
        self.confirme_vu = false;
    }

    fn confirmer_vu(&mut self, vu: bool) {
        self.confirme_vu = vu;
    }

    /// Systèmes des espaces : le vrai, ou en test un système muet (aucune vraie fenêtre ni aucun vrai processus).
    fn systeme_espaces() -> Box<dyn crate::espace::Systeme + Send> {
        if socle::testmode::enabled() { Box::new(crate::espace::Muet) } else { Box::new(crate::fenetres::Reel) }
    }

    fn outils(&self) -> crate::espace::Outils {
        let a = &self.d.apps;
        let s = |p: &Option<std::path::PathBuf>| p.as_ref().map(|p| p.to_string_lossy().into_owned());
        crate::espace::Outils { lookout: s(&a.vigie), pause: a.vigie_pause, control: s(&a.control), scene: a.control_scene, ultimate: s(&a.ultimate) }
    }

    /// Une commande d'espace : l'assistant se fait ici (rapide), le reste sur un thread.
    fn commande_espace(&mut self, cmd: moteur::CmdEspace) {
        use moteur::CmdEspace as C;
        match &cmd {
            C::Nouveau(projet) => {
                let sys = Self::systeme_espaces();
                self.assistant = Some(crate::espace::Assistant::nouveau(sys.fenetres(), sys.ecrans(), projet.clone(), std::process::id()));
                self.q.clear();
                self.prefixe = None;
                self.focus = true;
                self.calculer();
            }
            C::Assistant(i) => {
                use crate::espace::Suite;
                let q = self.q.clone();
                let Some(a) = self.assistant.as_mut() else { return };
                let avant = a.etape;
                match a.entrer(*i, &q) {
                    Suite::Rien => {
                        if a.etape != avant {
                            self.q.clear();
                        }
                    }
                    Suite::Refus(m) => self.msg = Some((m, true)),
                    Suite::Fini(e) => {
                        self.msg = Some((tr!("Espace « {n} » enregistré", n = e.nom), false));
                        self.s.espace_actif = Some(e.nom.clone());
                        match self.s.espaces.iter_mut().find(|x| x.nom == e.nom) {
                            Some(x) => *x = e,
                            None => self.s.espaces.push(e),
                        }
                        self.saver.touch();
                        self.assistant = None;
                        self.q.clear();
                    }
                }
                self.focus = true;
                self.calculer();
            }
            C::Importer(chemin) => {
                let r = std::fs::read_to_string(chemin).map_err(|e| e.to_string()).and_then(|t| crate::espace::importer(&t));
                match r {
                    Ok(v) => {
                        let n = v.len();
                        for e in v {
                            match self.s.espaces.iter_mut().find(|x| x.nom == e.nom) {
                                Some(x) => *x = e,
                                None => self.s.espaces.push(e),
                            }
                        }
                        self.saver.touch();
                        self.msg = Some((tr!("{n} espace(s) importé(s) : la commande du serveur sera à accepter", n = n), false));
                    }
                    Err(e) => self.msg = Some((e, true)),
                }
                self.q.clear();
                self.calculer();
            }
            C::Ouvrir(nom) | C::Pause(nom) | C::Fermer(nom) | C::Jeu(Some(nom)) | C::Travail(Some(nom)) => self.lancer_espace(cmd.clone(), Some(nom.clone())),
            C::Jeu(None) | C::Travail(None) => {
                let nom = self.s.espace_actif.clone();
                self.lancer_espace(cmd.clone(), nom)
            }
        }
    }

    fn lancer_espace(&mut self, cmd: moteur::CmdEspace, nom: Option<String>) {
        let e = nom.as_ref().and_then(|n| self.s.espaces.iter().find(|e| &e.nom == n)).cloned();
        let (o, faites, vu) = (self.outils(), self.s.bascule.clone(), self.confirme_vu);
        self.msg = Some(("…".into(), false));
        self.fond_occupe(move || Evt::Espace(crate::espace::executer(&cmd, e, &o, faites, vu, &*Self::systeme_espaces())));
    }

    /// Exécute l'action d'un résultat (de la liste ou d'une carte de l'accueil).
    fn executer(&mut self, r: Res, action: Action) {
        match &action {
            Action::Rien => return,
            Action::Remplir(t) => {
                self.q = t.clone();
                self.prefixe = None;
                self.normaliser();
                self.focus = true;
                self.curseur_fin = true;
                self.calculer();
                return;
            }
            Action::Sys(Sys::Recharger) => {
                self.recharger();
                self.fichiers_date = None;
                self.fichiers = None;
                self.charger_fichiers();
                self.msg = Some((tr!("Index rechargé en arrière-plan").into(), false));
                return;
            }
            Action::Sys(Sys::Reglages) => {
                self.flush();
                let p = socle::settings::path(ecriture());
                let _ = crate::sysw::open(&p.to_string_lossy(), None, None);
                self.cacher = true;
                return;
            }
            Action::Sys(Sys::Quitter) => {
                self.quitter = true;
                return;
            }
            Action::Sys(Sys::Langue(code)) => {
                self.s.langue = code.clone();
                self.saver.touch();
                self.changer_langue();
                self.q.clear();
                self.prefixe = None;
                self.calculer();
                return;
            }
            Action::Sys(Sys::Accueil) => {
                self.ouvrir_accueil();
                return;
            }
            Action::Espace(cmd) => {
                self.commande_espace(cmd.clone());
                return;
            }
            Action::Sys(Sys::Apparence(id)) => {
                match self.hab.executer(&self.ctx, id) {
                    Some(socle::theme::Retour::OuvrirApparence) => self.ouvrir_apparence(),
                    Some(socle::theme::Retour::Fait) => {
                        self.msg = Some((r.titre.clone(), false));
                        self.q.clear();
                        self.prefixe = None;
                        self.calculer();
                    }
                    None => {}
                }
                self.suivre_apparence();
                return;
            }
            _ => {}
        }
        if let Some(c) = &r.cle {
            let t = self.texte();
            self.s.appris.noter(&t, c);
        }
        let mut derniere = r.clone();
        derniere.action = action.clone();
        derniere.alt = None;
        self.s.derniere = Some(derniere);
        self.saver.touch();
        let garder = matches!(action, Action::Sortie { .. });
        if garder {
            self.msg = Some(("…".into(), false));
            if let Action::Sortie { args, .. } = &action
                && args.first().map(String::as_str) == Some("--ajouter")
            {
                self.q.clear(); // la puce « Tâches » reste : on enchaîne la suivante
                self.calculer();
            }
        } else {
            self.cacher = true;
        }
        if matches!(&action, Action::Sortie { args, .. } if args.first().map(String::as_str) == Some("--convert")) {
            self.fond_occupe(move || Evt::Converti(integr::executer(&action)));
            return;
        }
        self.fond_occupe(move || Evt::Fait(integr::executer(&action)));
    }

    /// Sans interface (`--action`) : exécute le premier résultat, en attendant le travail lent.
    pub fn action_directe(d: &Donnees, s: &mut Settings, q: &str) -> Result<Option<String>, String> {
        let mut asyncs = HashMap::new();
        let clip = integr::snippets_clip(&d.apps);
        for _ in 0..2 {
            let cx = moteur::Ctx { items: &d.items, index: &d.index, appris: &s.appris, taux: &d.taux, snippets: &s.snippets, snippets_clip: &clip, espaces: &s.espaces, projets: &d.projets, apps: &d.apps, sel: None, derniere: s.derniere.as_ref(), asyncs: &asyncs };
            let (res, reqs) = moteur::requete(q, &cx);
            let lent: Vec<Req> = reqs.into_iter().filter(|r| !matches!(r, Req::Fichiers(_))).collect();
            if lent.is_empty() || res.iter().any(|r| r.action != Action::Rien) {
                let r = res.into_iter().find(|r| r.action != Action::Rien).ok_or_else(|| tr!("rien pour « {q} »", q = q))?;
                if let Some(c) = &r.cle {
                    s.appris.noter(q, c);
                }
                if let Action::Remplir(t) = &r.action {
                    // « volume » complète en « vol », qui se complète en lui-même : il manque la valeur.
                    if t == q {
                        return Err(tr!("« {q} » : il manque la suite", q = q));
                    }
                    return App::action_directe(d, s, t);
                }
                s.derniere = Some(r.clone());
                return integr::executer(&r.action);
            }
            for r in lent {
                let v = integr::faire(&r, &d.apps);
                asyncs.insert(r, v);
            }
        }
        Err(tr!("rien pour « {q} »", q = q))
    }

    pub fn handle_keys(&mut self) {
        if self.en_capture {
            return;
        }
        // Accueil sans recherche (ou réglages ouverts) : rien de caché n'est lancé au clavier.
        let n = if self.accueil && (self.apparence || self.vide()) { 0 } else { self.res.len() };
        let retour_vide = self.q.is_empty() && self.prefixe.is_some();
        let (bas, haut, maj_entree, entree, echap, tab, retour, epingler) = self.ctx.input_mut(|i| {
            let maj_entree = i.consume_key(Modifiers::SHIFT, Key::Enter);
            (
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                maj_entree,
                // Après Maj+Entrée : egui ignore un Maj en trop, `NONE` l'avalerait.
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
                i.consume_key(Modifiers::NONE, Key::Tab),
                retour_vide && i.consume_key(Modifiers::NONE, Key::Backspace),
                i.consume_key(Modifiers::COMMAND, Key::P),
            )
        });
        if epingler && n > 0 && let Some(r) = self.res.get(self.i).cloned() {
            self.basculer_epingle(&r);
        }
        if bas && n > 0 {
            self.i = (self.i + 1) % n;
            self.confirm = None;
        }
        if haut && n > 0 {
            self.i = (self.i + n - 1) % n;
            self.confirm = None;
        }
        if retour {
            self.prefixe = None;
            self.calculer();
        }
        if echap {
            if self.assistant.is_some() {
                self.assistant = None;
                self.q.clear();
                self.calculer();
            } else if self.apparence {
                self.apparence = false;
            } else if self.vide() && self.accueil {
                self.retour_barre();
            } else if self.vide() {
                self.cacher = true;
            } else {
                self.q.clear();
                self.prefixe = None;
                self.calculer();
            }
        }
        if tab && n > 0 && let Some(r) = self.res.get(self.i) {
            // Complète avec le titre (utile pour « d proj », « p jeu ») ; pour un projet, son seul nom.
            let nom = r.cle.as_deref().and_then(|c| c.strip_prefix("dev:")).unwrap_or(&r.titre).to_string();
            self.q = if self.prefixe.is_some() { format!("{nom} ") } else { nom };
            self.curseur_fin = true;
            self.calculer();
        }
        if entree && n > 0 {
            self.choisir(self.i, false);
        }
        if maj_entree && n > 0 {
            self.choisir(self.i, true);
        }
    }

    /// Icône d'un résultat (maquette A) : vraie icône / jaquette si chargée ; projet, app ou jeu
    /// sans icône : carré coloré de 34 ; action : carré gris de 30 avec l'icône en blanc.
    fn peindre_icone(&self, ui: &Ui, r: &Res, centre: egui::Pos2, _actif: bool) {
        let p = &self.pal;
        if let Some([r_, g, b]) = r.couleur {
            let rc = Rect::from_center_size(centre, vec2(30.0, 30.0));
            ui.painter().rect_filled(rc, 9.0, Color32::from_rgb(r_, g, b));
            ui.painter().rect_stroke(rc, 9.0, egui::Stroke::new(1.0, p.border), egui::StrokeKind::Outside);
            return;
        }
        if let Some(Some(t)) = r.img.as_ref().and_then(|k| self.icones.get(k)) {
            let [w, h] = t.size();
            let taille = if h > w { vec2(28.0, 42.0) } else { vec2(34.0, 34.0) };
            let rc = Rect::from_center_size(centre, taille);
            egui::Image::new((t.id(), taille)).corner_radius(if h > w { 5.0 } else { 0.0 }).paint_at(ui, rc);
            return;
        }
        if style_action(r) {
            let rc = Rect::from_center_size(centre, vec2(30.0, 30.0));
            let fond = if self.hab.sombre() { Color32::WHITE.gamma_multiply(0.08) } else { Color32::BLACK.gamma_multiply(0.06) };
            ui.painter().rect_filled(rc, 9.0, fond);
            socle::icons::paint(ui.painter(), Rect::from_center_size(centre, vec2(16.0, 16.0)), icone(r.ico), p.text);
            return;
        }
        let projet = r.cle.as_deref().and_then(|c| c.strip_prefix("dev:"));
        let nom = projet.unwrap_or(&r.titre);
        let ic = if projet.is_some() { socle::icons::Icon::Git } else { icone_de_nom(nom).unwrap_or(icone(r.ico)) };
        tuile(ui, Rect::from_center_size(centre, vec2(34.0, 34.0)), couleur_de(nom), ic);
    }

    /// Enregistre l'apparence quand le socle dit qu'elle a changé.
    fn suivre_apparence(&mut self) {
        if self.hab.modifie() {
            self.s.apparence = self.hab.apparence.clone();
            self.saver.touch();
        }
    }

    /// Remplit le tampon avant le rendu d'egui. Accueil : fond et verre du socle (la capture de
    /// l'écran floutée, imposée au socle). Barre : le bureau net autour (capture), assombri par
    /// l'ombre de la barre, et la vitre dans la barre (capture très floue et teintée ; ou l'image
    /// choisie vue à travers ; ou la surface du thème sur fond uni).
    pub fn composer(&mut self, buf: &mut [u32], w: usize, h: usize) {
        if buf.len() < w * h {
            return;
        }
        let capture = self.verre_capture();
        if self.accueil {
            let pret = self.impose.as_ref().is_some_and(|c| c.accueil);
            if capture && !pret {
                buf.fill(self.hab.palette_base().clear_u32());
            } else {
                self.hab.composer(&self.ctx, buf, w, h);
            }
            return;
        }
        // bureau net
        match &self.net {
            Some(n) => {
                let cw = (n.w as usize).min(w);
                for y in 0..h {
                    let d = &mut buf[y * w..(y + 1) * w];
                    if y < n.h as usize {
                        d[..cw].copy_from_slice(&n.px[y * n.w as usize..y * n.w as usize + cw]);
                        d[cw..].fill(0);
                    } else {
                        d.fill(0);
                    }
                }
            }
            None => buf.fill(self.hab.palette_base().clear_u32()),
        }
        // ombre portée (maquette : flou 40, décalage 18, noir 55 %)
        let z = self.barre_px;
        if z[2] <= z[0] || z[3] <= z[1] {
            return;
        }
        let cle = (w, h, z);
        if self.ombre.as_ref().is_none_or(|o| o.0 != cle) {
            let ppp = self.ctx.pixels_per_point();
            let force = if self.hab.sombre() { 0.55 } else { 0.3 };
            self.ombre = Some((cle, masque_ombre(w, h, z, 18.0 * ppp, 20.0 * ppp, force)));
        }
        if let Some((_, m)) = &self.ombre {
            for (p, &a) in buf.iter_mut().zip(m) {
                if a > 0 {
                    let k = 255 - a as u32;
                    let (r, g, b) = ((*p >> 16 & 0xFF) * k / 255, (*p >> 8 & 0xFF) * k / 255, (*p & 0xFF) * k / 255);
                    *p = r << 16 | g << 8 | b;
                }
            }
        }
        // vitre
        if !capture {
            self.precharger();
        }
        if capture {
            let Some((_, c)) = &self.verre_barre else {
                // pas encore prêt (~10 ms) : voile de la couleur moyenne du verre à venir ; verre
                // net sans teinte : le bureau net déjà copié est ce verre-là
                if self.cle_verre(false).is_some_and(|k| verre_net(k.fond.flou_verre) && k.fond.exact && k.fond.verre < 0.15) {
                    return;
                }
                let v = self.voile;
                remplir_zone(buf, w, h, z, |_, _| v);
                return;
            };
            let (vw, vh) = (c.vw as usize, c.vh as usize);
            let (cw, ch) = (c.w.max(1) as usize, c.h.max(1) as usize);
            remplir_zone(buf, w, h, z, |x, y| c.verre[(y * vh / ch).min(vh - 1) * vw + (x * vw / cw).min(vw - 1)]);
        } else if let Some(c) = self.hab.calques().filter(|_| self.hab.avec_image()) {
            let v = self.vitre;
            let (ew, eh) = (v.mw.max(1) as i64, v.mh.max(1) as i64);
            let (vw, vh) = (c.vw as i64, c.vh as i64);
            remplir_zone(buf, w, h, z, |x, y| {
                let sx = ((v.ox as i64 + x as i64).clamp(0, ew - 1) * vw / ew) as usize;
                let sy = ((v.oy as i64 + y as i64).clamp(0, eh - 1) * vh / eh) as usize;
                c.verre[sy * vw as usize + sx]
            });
        } else {
            let v = self.hab.palette_base().surface;
            remplir_zone(buf, w, h, z, |_, _| (v.r() as u32) << 16 | (v.g() as u32) << 8 | v.b() as u32);
        }
    }

    /// Le verre floute ce qu'il y a derrière la fenêtre (fond « Windows », celui par défaut). Une
    /// image choisie se voit à travers la barre ; un fond uni donne la surface du thème.
    fn verre_capture(&self) -> bool {
        matches!(self.hab.fond_actif().source, Source::FondWindows) && self.net.is_some()
    }

    /// Demande le fond de l'écran (sur un thread) quand ce n'est pas la capture : au démarrage,
    /// pour qu'il soit prêt à la première ouverture.
    pub fn precharger(&mut self) {
        let v = self.vitre;
        if v.mw > 0 && !matches!(self.hab.fond_actif().source, Source::FondWindows | Source::Uni) {
            self.hab.composer(&self.ctx, &mut [], v.mw.div_ceil(2) as usize, v.mh.div_ceil(2) as usize);
        }
    }

    /// Nouvelle capture, fenêtre cachée. Barre : `net` = bureau derrière la fenêtre de la barre
    /// (`zone`, taille maximale) ; son verre se prépare aussitôt, et l'écran `ecran` entier est
    /// capturé ensuite sur un thread (la barre visible n'est que dans `zone`, reprise de `net`),
    /// puis réduit au quart pour l'accueil. Accueil ouvert directement (`net` absent) : l'écran
    /// entier arrive par [`recevoir_ecran`](Self::recevoir_ecran) (pris au raccourci) ; en
    /// attendant, le dernier verre de l'accueil ou un voile.
    pub fn poser_capture(&mut self, net: Option<Capture>, zone: (i32, i32, u32, u32), ecran: (i32, i32, u32, u32)) {
        self.capture_n += 1;
        self.capture_active = true;
        self.zone = zone;
        self.ecran4 = None;
        self.ecran_plein = None;
        self.verre_barre = None;
        self.verre_accueil = None;
        self.ombre = None;
        let Some(net) = net else { return };
        let net = Arc::new(net);
        self.voile = self.voile_de(&net);
        self.net = Some(net.clone());
        self.preparer_verre(false);
        let (tx, n, c, garder) = (self.tx_verre.clone(), self.capture_n, self.ctx.clone(), self.garder_plein());
        std::thread::spawn(move || {
            let Some(mut plein) = crate::capture::prendre(ecran, ecran) else { return };
            plein.coller(&net);
            let e4 = Arc::new(plein.reduite(4));
            let _ = tx.send(MsgVerre::Ecran(n, e4, None, garder.then(|| Arc::new(plein))));
            c.request_repaint();
        });
    }

    /// L'accueil voudra l'écran pleine taille (fond net) : la capture entière est gardée.
    fn garder_plein(&self) -> bool {
        self.cle_verre(true).is_some_and(|k| fond_net(k.fond.flou))
    }

    /// Écran entier capturé au raccourci de l'accueil (avant que la fenêtre ne le couvre).
    pub fn recevoir_ecran(&mut self, plein: Capture) {
        if !self.capture_active || self.net.is_some() {
            return;
        }
        let (tx, n, c, z, garder) = (self.tx_verre.clone(), self.capture_n, self.ctx.clone(), self.zone, self.garder_plein());
        std::thread::spawn(move || {
            let net = Arc::new(plein.rogner(z.0, z.1, z.2, z.3));
            let e4 = Arc::new(plein.reduite(4));
            let _ = tx.send(MsgVerre::Ecran(n, e4, Some(net), garder.then(|| Arc::new(plein))));
            c.request_repaint();
        });
    }

    /// Couleur du voile de la barre : moyenne du bureau derrière, teintée comme le verre.
    fn voile_de(&self, net: &Capture) -> u32 {
        let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
        for &p in net.px.iter().step_by(31) {
            r += (p >> 16 & 0xFF) as u64;
            g += (p >> 8 & 0xFF) as u64;
            b += (p & 0xFF) as u64;
            n += 1;
        }
        let n = n.max(1);
        let moyenne = Color32::from_rgb((r / n) as u8, (g / n) as u8, (b / n) as u8);
        let (teinte, a) = match self.cle_verre(false) {
            Some(k) => (k.teintes.verre, k.fond.verre.clamp(0.0, 1.0)),
            None => (self.hab.palette_base().surface, 1.0),
        };
        let v = socle::theme::blend(moyenne, teinte, a);
        (v.r() as u32) << 16 | (v.g() as u32) << 8 | v.b() as u32
    }

    /// Fenêtre cachée : la capture et ses verres sont oubliés.
    pub fn oublier_capture(&mut self) {
        self.capture_active = false;
        self.net = None;
        self.ecran4 = None;
        self.ecran_plein = None;
        self.verre_barre = None;
        self.verre_accueil = None;
        self.ombre = None;
        if self.impose.take().is_some() {
            self.hab.imposer_calques(&self.ctx, None);
        }
    }

    /// Réglages du verre voulu (barre ou accueil), s'il vient de la capture.
    fn cle_verre(&self, accueil: bool) -> Option<CleVerre> {
        // fond affiché : profil Nuit compris (voile, opacité du verre)
        let f = self.hab.fond_affiche();
        if !matches!(f.source, Source::FondWindows) || !self.capture_active {
            return None;
        }
        let t = self.hab.teintes();
        if accueil {
            return Some(CleVerre { accueil, capture: self.capture_n, fond: Fond { source: Source::Uni, ..f }, teintes: t });
        }
        // barre : la teinte et le flou du curseur tels quels (socle 0.7 : aucun renfort ; sans choix
        // de l'utilisateur, le socle calcule la teinte de départ qui garde le texte lisible)
        let verre = f.verre;
        let teintes = t;
        // flou du verre choisi par l'utilisateur ; presque net : préparé depuis la capture pleine
        // taille (voir `verre_net`), sans flou de base
        let flou = if verre_net(f.flou_verre) { 0.0 } else { 0.1 };
        Some(CleVerre { accueil, capture: self.capture_n, fond: Fond { source: Source::Uni, flou, voile: 0.0, verre, exact: f.exact, flou_verre: f.flou_verre, cadrage: Cadrage::Remplir, ancre: [0.5, 0.5] }, teintes })
    }

    /// Lance la préparation du verre voulu s'il n'est ni prêt ni en cours.
    fn preparer_verre(&mut self, accueil: bool) {
        let Some(cle) = self.cle_verre(accueil) else { return };
        let pret = if accueil { &self.verre_accueil } else { &self.verre_barre };
        if pret.as_ref().is_some_and(|(c, _)| *c == cle) || self.verre_en_cours.contains(&cle) {
            return;
        }
        if accueil {
            let (Some(e), Some((w, h))) = (self.ecran4.clone(), self.vitre_ecran()) else { return };
            // fond net : depuis l'écran pleine taille, à pleine taille ; sinon à demi-taille
            // (4 fois moins de travail, l'agrandissement d'un fond flou ne se voit pas)
            let plein = self.ecran_plein.clone().filter(|_| fond_net(cle.fond.flou));
            self.verre_en_cours.push(cle.clone());
            let (tx, c) = (self.tx_verre.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let t0 = Instant::now();
                let calques = match plein {
                    Some(p) => socle::theme::fond::preparer(&p.en_image(), w, h, &cle.fond, cle.teintes),
                    None => socle::theme::fond::preparer(&e, w.div_ceil(2), h.div_ceil(2), &cle.fond, cle.teintes),
                };
                if std::env::var_os("LANCEUR_MESURE").is_some() {
                    eprintln!("verre de l'accueil : {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0);
                }
                let _ = tx.send(MsgVerre::Calques(cle, calques));
                c.request_repaint();
            });
            return;
        }
        let Some(n) = self.net.clone() else { return };
        let (w, h) = (n.w, n.h);
        self.verre_en_cours.push(cle.clone());
        let (tx, c) = (self.tx_verre.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let k = if verre_net(cle.fond.flou_verre) { 1 } else { 4 };
            let calques = socle::theme::fond::preparer(&n.reduite(k), w, h, &cle.fond, cle.teintes);
            if std::env::var_os("LANCEUR_MESURE").is_some() {
                eprintln!("verre de la barre : {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0);
            }
            let _ = tx.send(MsgVerre::Calques(cle, calques));
            c.request_repaint();
        });
    }

    /// Taille de l'écran capturé (pixels physiques).
    fn vitre_ecran(&self) -> Option<(u32, u32)> {
        (self.vitre.mw > 0).then_some((self.vitre.mw, self.vitre.mh))
    }

    /// Verres reçus des threads ; impose au socle celui de la vue affichée.
    fn suivre_verre(&mut self, msg: MsgVerre) {
        match msg {
            MsgVerre::Ecran(n, e, net, plein) if n == self.capture_n => {
                self.ecran4 = Some(e);
                self.ecran_plein = plein;
                if let Some(net) = net.filter(|_| self.net.is_none()) {
                    self.voile = self.voile_de(&net);
                    self.net = Some(net);
                }
            }
            MsgVerre::Ecran(..) => {}
            MsgVerre::Calques(cle, c) => {
                self.verre_en_cours.retain(|k| *k != cle);
                if self.cle_verre(cle.accueil).as_ref() == Some(&cle) {
                    let v = Some((cle.clone(), Arc::new(c)));
                    if cle.accueil {
                        // seul un verre flou (demi-taille) sert de « dernier » : un bureau net
                        // périmé se verrait, et il pèserait 4 fois plus fenêtre cachée
                        let demi = self.vitre_ecran().map(|(w, h)| (w.div_ceil(2), h.div_ceil(2)));
                        self.dernier_accueil = v.clone().filter(|(_, k)| Some((k.w, k.h)) == demi);
                        self.verre_accueil = v;
                    } else {
                        self.verre_barre = v;
                    }
                }
            }
        }
    }

    /// À chaque image : verres prêts, verre à refaire si un réglage a changé, verre imposé.
    fn tenir_verre(&mut self) {
        while let Ok(m) = self.rx_verre.try_recv() {
            self.suivre_verre(m);
        }
        if self.capture_active {
            self.preparer_verre(self.accueil);
        }
        let cle_v = self.cle_verre(self.accueil);
        let voulu = if self.accueil { &self.verre_accueil } else { &self.verre_barre };
        // une coquille vide (verre cédé au socle) n'est jamais imposée de nouveau
        let voulu = voulu.as_ref().filter(|(c, v)| Some(c) == cle_v.as_ref() && (!v.base.is_empty() || self.impose.as_ref() == Some(c)));
        // accueil sans verre frais : le dernier, s'il a les mêmes réglages et la taille de l'écran
        let demi = self.vitre_ecran().map(|(w, h)| (w.div_ceil(2), h.div_ceil(2)));
        let voulu = voulu.or_else(|| {
            self.dernier_accueil.as_ref().filter(|(c, k)| self.accueil && cle_v.as_ref().is_some_and(|v| v.fond == c.fond && v.teintes == c.teintes) && Some((k.w, k.h)) == demi)
        });
        let voulu = voulu.cloned();
        let cle = voulu.as_ref().map(|(c, _)| c.clone());
        if cle != self.impose {
            self.reprendre_accueil();
            let calques = voulu.map(|(k, c)| {
                // verre de l'accueil pleine taille (~60 Mo sur un grand écran) : cédé au socle
                // sans copie ; il ne reste ici qu'une coquille vide, remplie de nouveau
                // (`reprendre_accueil`) si un autre verre le remplace pendant la même ouverture
                match self.verre_accueil.as_mut().filter(|(a, v)| *a == k && Arc::ptr_eq(v, &c) && fond_net(k.fond.flou)) {
                    Some((_, v)) => {
                        drop(c);
                        let coquille = Arc::new(coquille(v));
                        Arc::try_unwrap(std::mem::replace(v, coquille)).unwrap_or_else(|a| copie(&a))
                    }
                    None => copie(&c),
                }
            });
            self.impose = cle;
            self.hab.imposer_calques(&self.ctx, calques);
            self.pal = *self.hab.palette();
        }
    }

    /// Le verre de l'accueil cédé au socle va être remplacé : on en reprend une copie.
    fn reprendre_accueil(&mut self) {
        if let (Some(i), Some((k, v))) = (&self.impose, &mut self.verre_accueil)
            && i == k
            && v.base.is_empty()
            && let Some(c) = self.hab.calques()
        {
            *v = Arc::new(copie(c));
        }
    }

    /// Attend au plus `max` le verre de la barre (ouverture : la fenêtre apparaît avec son vrai
    /// verre s'il est prêt à temps, sinon avec un voile uni remplacé dès qu'il l'est).
    pub fn attendre_verre(&mut self, max: Duration) {
        let fin = Instant::now() + max;
        while self.verre_barre.is_none() && self.cle_verre(false).is_some() {
            let reste = fin.saturating_duration_since(Instant::now());
            match self.rx_verre.recv_timeout(reste) {
                Ok(m) => self.suivre_verre(m),
                Err(_) => break,
            }
        }
        self.tenir_verre();
    }

    /// Passe à l'accueil plein écran (Alt+Espace avec la barre ouverte, bouton, commande).
    pub fn ouvrir_accueil(&mut self) {
        if self.affiche == 0 {
            // Segoe UI Black (+0,9 Mo) : seulement si l'accueil sert. Active à l'image suivante.
            self.affiche = if socle::theme::install_display(&self.ctx) { 1 } else { 3 };
        }
        self.accueil = true;
        self.apparence = false;
        // Tout l'accueil grandit avec la hauteur de l'écran (maquette de 800 points de haut).
        let ppp = self.ctx.native_pixels_per_point().unwrap_or(1.0);
        self.ctx.set_zoom_factor((self.vitre.mh as f32 / ppp / 800.0).clamp(1.0, 3.0));
        self.confirm_clic = None;
        self.hab.vue("accueil");
        self.q.clear();
        self.prefixe = None;
        self.focus = true;
        self.vitrine = None;
        self.calculer();
        self.ctx.request_repaint();
    }

    /// Accueil avec les réglages d'apparence ouverts.
    pub fn ouvrir_apparence(&mut self) {
        self.ouvrir_accueil();
        self.apparence = true;
    }

    /// Retour à la barre (Échap dans l'accueil, ou fermeture).
    pub fn retour_barre(&mut self) {
        if !self.accueil {
            return;
        }
        self.accueil = false;
        self.apparence = false;
        self.ctx.set_zoom_factor(self.zoom_barre);
        self.hab.vue("");
        self.q.clear();
        self.prefixe = None;
        self.focus = true;
        self.calculer();
        self.ctx.request_repaint();
    }

    pub fn draw(&mut self, ui: &mut Ui) {
        if !self.apparence && self.hab.gerer_depot(ui.ctx()) {
            self.msg = Some((tr!("Nouveau fond").into(), false));
        }
        if self.accueil {
            self.dessiner_accueil(ui);
        } else {
            self.dessiner_barre(ui);
        }
        self.suivre_apparence();
    }

    /// Champ de recherche (maquette A) : loupe en accent, préfixe en pastille ronde, saisie, la
    /// fin du résultat choisi en grisé (Tab la complète), nom du préfixe à droite.
    fn dessiner_champ(&mut self, ui: &mut Ui, champ: Rect, taille: f32) {
        let p = self.pal;
        let cy = champ.center().y;
        socle::icons::paint(ui.painter(), Rect::from_center_size(pos2(champ.left() + 30.0, cy), vec2(20.0, 20.0)), socle::icons::Icon::Search, p.accent);
        let mut x0 = champ.left() + 52.0;
        let mut droite = champ.right() - 22.0;
        // Mise à jour prête : la pastille du socle, à droite du champ de la barre (l'accueil a la sienne)
        if !self.accueil && let Some(r) = self.maj.disponible() {
            let w = ui.painter().layout_no_wrap(r.tag.clone(), FontId::proportional(12.5), p.on_accent).size().x.max(34.0) + 34.0;
            let rc = Rect::from_min_size(pos2(droite - w, cy - 11.0), vec2(w, 22.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(rc).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| self.maj.pastille(ui, &p));
            droite = rc.left() - 10.0;
        }
        if let Some(pf) = self.prefixe {
            let lib = PREFIXES.iter().find(|x| x.0 == pf).map_or("", |x| x.1);
            let g = ui.painter().layout_no_wrap(pf.to_string(), gras(15.0), p.on_accent);
            let rc = Rect::from_min_size(pos2(x0, cy - 14.0), vec2((g.size().x + 18.0).max(30.0), 28.0));
            ui.painter().add(egui::Shadow { offset: [0, 2], blur: 10, spread: 0, color: p.accent.gamma_multiply(0.5) }.as_shape(rc, egui::CornerRadius::same(14)));
            ui.painter().rect_filled(rc, 14.0, p.accent);
            ui.painter().galley(rc.center() - g.size() / 2.0, g, p.on_accent);
            x0 = rc.right() + 10.0;
            let r = ui.painter().text(pos2(droite, cy), egui::Align2::RIGHT_CENTER, tr!(lib), FontId::proportional(13.0), p.muted);
            droite = r.left() - 12.0;
        }
        let edit_rect = Rect::from_min_max(pos2(x0, cy - taille * 0.7), pos2(droite, cy + taille * 0.7));
        let avant = self.q.clone();
        let invite = self.assistant.as_ref().map(|a| a.invite());
        let aide = match self.prefixe {
            _ if invite.is_some() => invite.as_deref().unwrap_or_default(),
            Some("p") => tr!("Jeu"),
            Some("d") => tr!("Projet"),
            Some("k") => tr!("Serveur ou :port"),
            Some("c") => tr!("Session"),
            Some("t") => tr!("Tâche"),
            Some("n") => tr!("nuit, soir, 20, +5"),
            Some(_) => tr!("Rechercher"),
            None if self.sel.is_some() => tr!("Texte sélectionné"),
            None => tr!("Rechercher"),
        };
        let resp = ui
            .scope(|ui| {
                ui.visuals_mut().text_cursor.stroke = egui::Stroke::new(2.0, p.accent);
                ui.put(
                    edit_rect,
                    egui::TextEdit::singleline(&mut self.q)
                        .id_salt("q")
                        .interactive(!self.en_capture)
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::ZERO)
                        .font(FontId::proportional(taille))
                        .text_color(p.text)
                        .hint_text(egui::RichText::new(aide).color(p.muted).size(taille))
                        .desired_width(edit_rect.width()),
                )
            })
            .inner;
        // fin grisée du résultat choisi (ce que Tab complète)
        if !self.q.is_empty() && resp.has_focus() && let Some(fin) = self.completion() {
            let g = ui.painter().layout_no_wrap(self.q.clone(), FontId::proportional(taille), p.text);
            let x = edit_rect.left() + g.size().x + 4.0;
            if x < droite {
                let gf = socle::ui::trunc(ui, &fin, FontId::proportional(taille), p.muted.gamma_multiply(0.6), droite - x);
                ui.painter().galley(pos2(x, cy - gf.size().y / 2.0), gf, p.muted.gamma_multiply(0.6));
            }
        }
        if std::mem::take(&mut self.curseur_fin)
            && let Some(mut etat) = egui::TextEdit::load_state(ui.ctx(), resp.id)
        {
            let fin = egui::text::CCursor::new(self.q.chars().count());
            etat.cursor.set_char_range(Some(egui::text::CCursorRange::one(fin)));
            etat.store(ui.ctx(), resp.id);
            ui.ctx().request_repaint();
        }
        if self.focus {
            resp.request_focus();
            self.focus = false;
        }
        if self.q != avant {
            self.normaliser();
            self.calculer();
        }
    }

    /// Ce que Tab ajouterait à la saisie : la fin du nom du résultat choisi s'il commence par elle.
    fn completion(&self) -> Option<String> {
        let r = self.res.get(self.i)?;
        let nom = r.cle.as_deref().and_then(|c| c.strip_prefix("dev:")).unwrap_or(&r.titre);
        let q = self.q.trim_end();
        let (nf, qf) = (nom.to_lowercase(), q.to_lowercase());
        (nf.len() > qf.len() && nf.starts_with(&qf) && q.len() == self.q.len()).then(|| nom.chars().skip(q.chars().count()).collect())
    }

    /// Liste des résultats par section, dans `zone` (défilement qui suit la ligne active).
    /// Renvoie le résultat cliqué (et Maj). Clic droit : épingler / désépingler.
    fn dessiner_liste(&mut self, ui: &mut Ui, zone: Rect) -> Option<(usize, bool)> {
        let p = self.pal;
        let lignes = self.lignes();
        let total: f32 = lignes.iter().map(|x| x.1).sum();
        if total <= 0.0 {
            return None;
        }
        let mut clic = None;
        let mut epingler = None;
        let (mut debut_sel, mut acc) = (0.0, 0.0);
        for (l, h) in &lignes {
            if let Ligne::Res(i) = l
                && *i == self.i
            {
                debut_sel = acc;
                acc += h;
                break;
            }
            acc += h;
        }
        let decalage = (acc - zone.height()).max(0.0).min(debut_sel);
        let painter = ui.painter().with_clip_rect(zone);
        let mut yy = zone.top() - decalage;
        // densité (écarts) et taille du texte (écart entre titre et sous-titre)
        let (d, tt) = (self.hab.densite(), self.hab.apparence.taille_texte);
        let rl = (self.rayon() * 0.6).round();
        let projet_choisi = self.res.get(self.i).and_then(|r| r.cle.clone()).filter(|c| c.starts_with("dev:") && !style_action(&self.res[self.i]));
        // icônes peintes avec `ui.painter()` : la ligne coupée en bas ne déborde pas sur le pied
        let clip = ui.clip_rect();
        ui.set_clip_rect(zone.intersect(clip));
        for (n, (l, h)) in lignes.iter().enumerate() {
            let (top, h) = (yy, *h);
            yy += h;
            if top + h < zone.top() || top > zone.bottom() {
                continue;
            }
            match l {
                Ligne::Section(s) => {
                    // « ACTIONS · explorateur » : seul le nom de section en capitales
                    let t = match s.split_once(" · ") {
                        Some((a, b)) => format!("{} · {b}", a.to_uppercase()),
                        None => s.to_uppercase(),
                    };
                    let cy = top + (if n == 0 { 18.0 } else { 8.0 }) * d;
                    painter.text(pos2(zone.left() + 22.0, cy), egui::Align2::LEFT_CENTER, t, gras(10.5), p.muted);
                }
                Ligne::Res(k) => {
                    let k = *k;
                    let r = &self.res[k];
                    let row = Rect::from_min_size(pos2(zone.left() + 8.0, top), vec2(zone.width() - 16.0, h - 2.0));
                    let rep = ui.interact(row.intersect(zone), ui.scope_id().with(("ligne", k)), Sense::click());
                    if rep.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                        self.i = k;
                    }
                    if rep.clicked() {
                        clic = Some((k, ui.input(|i| i.modifiers.shift)));
                    }
                    let epingle = self.epingle(r).is_some();
                    if !matches!(r.action, Action::Rien) {
                        rep.context_menu(|ui| {
                            let t = if epingle { tr!("Désépingler") } else { tr!("Épingler") };
                            if ui.button(format!("{t}   Ctrl+P")).clicked() {
                                epingler = Some(k);
                                ui.close();
                            }
                        });
                    }
                    let actif = k == self.i;
                    let action = style_action(r);
                    if actif {
                        painter.rect_filled(row, rl, p.sel_bg);
                        let bh = if action { 22.0 } else { 28.0 };
                        painter.rect_filled(Rect::from_min_size(pos2(row.left(), row.center().y - bh / 2.0), vec2(3.0, bh)), 2.0, p.accent);
                    } else {
                        socle::theme::anim::fond(ui, row, &rep, false, p.hover_bg, p.sel_bg, egui::CornerRadius::same(rl as u8));
                    }
                    self.peindre_icone(ui, r, pos2(row.left() + 32.0, row.center().y), actif);
                    let x = row.left() + 62.0;
                    let droite = if actif { 250.0 } else if action { 90.0 } else { 16.0 };
                    let max_w = row.right() - x - droite;
                    let calc = r.ico == Ico::Calc && h == self.haut(LIGNE_CALC);
                    let (police, dy_t, dy_s) = if calc {
                        (FontId::proportional(26.0), -10.0, 16.0)
                    } else if action {
                        (FontId::proportional(14.0), -8.0, 10.0)
                    } else {
                        (gras(14.5), -9.0, 11.0)
                    };
                    let (dy_t, dy_s) = (dy_t * tt, dy_s * tt);
                    let cy = row.center().y;
                    let g = socle::ui::trunc(ui, &r.titre, police, p.text, max_w);
                    let ty = if r.sous.is_empty() { cy } else { cy + dy_t };
                    painter.galley(pos2(x, ty - g.size().y / 2.0), g, p.text);
                    if !r.sous.is_empty() {
                        let g = socle::ui::trunc(ui, &r.sous, FontId::proportional(12.0), p.muted, max_w);
                        painter.galley(pos2(x, cy + dy_s - g.size().y / 2.0), g, p.muted);
                    }
                    if epingle && !actif {
                        socle::icons::paint(&painter, Rect::from_center_size(pos2(row.right() - 22.0, cy), vec2(12.0, 12.0)), socle::icons::Icon::Pin, p.muted);
                    }
                    // touches dessinées à droite de la ligne active : [↵] effet  [Maj ↵] effet
                    let mut touches: Vec<(String, &str)> = vec![];
                    if actif {
                        if self.confirm == Some(k) {
                            touches.push(("↵".into(), tr!("confirmer")));
                        } else {
                            let projet = r.cle.as_deref().is_some_and(|c| c.starts_with("dev:")) && !action;
                            touches.push(("↵".into(), if projet { tr!("code") } else { tr!("ouvrir") }));
                            if let Some(alt) = &r.alt {
                                // Tâches et Pénombre : Maj+Entrée ouvre l'app, pas un dossier.
                                let app = matches!(alt, Action::Ouvrir { cible, .. } if cible.to_lowercase().ends_with(".exe"));
                                let nom = match alt {
                                    Action::Espace(moteur::CmdEspace::Pause(_)) => tr!("pause"),
                                    Action::Espace(_) => tr!("fermer"),
                                    _ if app => tr!("app"),
                                    _ => tr!("dossier"),
                                };
                                touches.push((format!("{} ↵", tr!("Maj")), nom));
                            }
                        }
                    } else if action && projet_choisi.is_some() && r.cle == projet_choisi {
                        // actions du projet choisi : la touche qui fait la même chose depuis sa ligne
                        let t = match r.ico {
                            Ico::Code => Some("↵".to_string()),
                            Ico::Dossier => Some(format!("{} ↵", tr!("Maj"))),
                            _ => None,
                        };
                        touches.extend(t.map(|t| (t, "")));
                    }
                    let mut xr = row.right() - 14.0;
                    for (t, lib) in touches.iter().rev() {
                        if !lib.is_empty() {
                            let gl = painter.layout_no_wrap(lib.to_string(), FontId::proportional(11.5), p.muted);
                            xr -= gl.size().x;
                            painter.galley(pos2(xr, cy - gl.size().y / 2.0), gl, if *lib == tr!("confirmer") { p.del } else { p.muted });
                            xr -= 4.0;
                        }
                        let kw = largeur_touche(&painter, t);
                        xr -= kw;
                        touche(&painter, pos2(xr, cy - 9.0), t, &p);
                        xr -= 10.0;
                    }
                }
            }
        }
        ui.set_clip_rect(clip);
        if let Some(k) = epingler
            && let Some(r) = self.res.get(k).cloned()
        {
            self.basculer_epingle(&r);
        }
        clic
    }

    /// Barre flottante (maquette A) : verre sombre posé sur le bureau avec son ombre, champ,
    /// liste par sections, pied avec les touches ; préfixes rappelés en pastilles sous la barre.
    fn dessiner_barre(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let fen = ui.max_rect();
        // un clic sur le bureau autour de la barre la ferme (comme un clic ailleurs)
        let dehors = ui.interact(fen, ui.scope_id().with("dehors"), Sense::click());
        let barre = Rect::from_min_size(fen.min + vec2(MARGE, MARGE), vec2(LARGEUR, self.hauteur()));
        let ppp = ui.ctx().pixels_per_point();
        let px = |v: f32| (v * ppp).round() as i32;
        let rayon = self.rayon();
        self.barre_px = [px(barre.left()), px(barre.top()), px(barre.right()), px(barre.bottom()), px(rayon)];
        let reflet = if !self.hab.avec_image() && !self.verre_capture() {
            p.border
        } else if self.hab.sombre() {
            Color32::WHITE.gamma_multiply(0.14)
        } else {
            Color32::WHITE.gamma_multiply(0.75)
        };
        ui.painter().rect_stroke(barre, rayon, egui::Stroke::new(1.0, reflet), egui::StrokeKind::Inside);

        let champ = Rect::from_min_size(barre.min, vec2(barre.width(), CHAMP));
        self.dessiner_champ(ui, champ, 21.0);
        let mut y = champ.bottom();
        ui.painter().hline(barre.left() + 1.0..=barre.right() - 1.0, y, egui::Stroke::new(1.0, p.border));

        // --- Barre vide : le Bilan du jour ---
        if let Some(b) = self.bilan_ligne() {
            let rc = Rect::from_min_size(pos2(barre.left(), y), vec2(barre.width(), BILAN));
            socle::icons::paint(ui.painter(), Rect::from_center_size(pos2(rc.left() + 30.0, rc.center().y + 2.0), vec2(16.0, 16.0)), socle::icons::Icon::Chart, p.accent);
            socle::ui::paint_text_left(ui, Rect::from_min_size(rc.min + vec2(0.0, 2.0), rc.size()), rc.left() + 52.0, &b, FontId::proportional(12.5), p.muted, rc.width() - 70.0);
            y += BILAN;
        }

        // --- Résultats par section ---
        let total: f32 = self.lignes().iter().map(|x| x.1).sum();
        let zone = Rect::from_min_size(pos2(barre.left(), y), vec2(barre.width(), total.min(LISTE_MAX)));
        let clic = self.dessiner_liste(ui, zone);
        // --- Mise à jour en cours ou ratée : le bandeau du socle, visible quoi qu'on tape ---
        {
            let haut = zone.bottom() + if total > 0.0 { BAS_LISTE } else { 0.0 } + 6.0;
            let rc = Rect::from_min_size(pos2(barre.left() + 12.0, haut), vec2(barre.width() - 24.0, BANDEAU_MAJ - 10.0));
            let vu = ui.scope_builder(egui::UiBuilder::new().max_rect(rc), |ui| self.maj.bandeau(ui, &p)).response.rect.height() > 1.0;
            if vu != self.maj_actif {
                self.maj_actif = vu;
                ui.ctx().request_repaint();
            }
        }

        // --- Pied : touches de la maquette, ou message ; « Alt+Espace » ouvre l'accueil ---
        let pied = Rect::from_min_size(pos2(barre.left(), barre.bottom() - PIED), vec2(barre.width(), PIED));
        ui.painter().hline(barre.left() + 1.0..=barre.right() - 1.0, pied.top(), egui::Stroke::new(1.0, p.border));
        let k = if self.s.raccourci_barre.is_empty() { tr!("Accueil").to_string() } else { socle::i18n::keys(&self.s.raccourci_barre) };
        let g = ui.painter().layout_no_wrap(k, gras(12.0), p.accent);
        let bouton = Rect::from_min_max(pos2(pied.right() - 20.0 - g.size().x - 8.0, pied.center().y - 12.0), pos2(pied.right() - 12.0, pied.center().y + 12.0));
        let rep = ui.interact(bouton, ui.scope_id().with("accueil"), Sense::click()).on_hover_text(tr!("Accueil"));
        socle::theme::anim::fond(ui, bouton, &rep, false, p.hover_bg, p.sel_bg, egui::CornerRadius::same(6));
        ui.painter().galley(pos2(pied.right() - 20.0 - g.size().x, pied.center().y - g.size().y / 2.0), g, p.accent);
        let place = bouton.left() - pied.left() - 24.0;
        match &self.msg {
            Some((m, err)) => socle::ui::paint_text_left(ui, pied, pied.left() + 20.0, m, FontId::proportional(12.0), if *err { p.del } else { p.accent }, place),
            None => {
                let maj = format!("{} ↵", tr!("Maj"));
                let mut x = pied.left() + 20.0;
                for (k, l) in [("↵", tr!("ouvrir")), (maj.as_str(), tr!("dossier")), ("Tab", tr!("compléter")), ("↑↓", tr!("choisir")), (tr!("Échap"), tr!("fermer"))] {
                    let gl = ui.painter().layout_no_wrap(l.to_string(), FontId::proportional(12.0), p.muted);
                    let kw = largeur_touche(ui.painter(), k);
                    if x + kw + 5.0 + gl.size().x > pied.left() + place {
                        break;
                    }
                    touche(ui.painter(), pos2(x, pied.center().y - 9.0), k, &p);
                    x += kw + 5.0;
                    ui.painter().galley(pos2(x, pied.center().y - gl.size().y / 2.0), gl.clone(), p.muted);
                    x += gl.size().x + 14.0;
                }
            }
        }

        // --- Préfixes rappelés sous la barre, sur le bureau (pastilles sombres) ---
        let mut puce_clic = None;
        let mut x = barre.left() + 12.0;
        for (t, lib, _) in self.puces() {
            let nom = libelle_puce(lib);
            let g = ui.painter().layout_no_wrap(format!("{t}  {nom}"), FontId::proportional(12.5), Color32::WHITE);
            let rc = Rect::from_min_size(pos2(x, barre.bottom() + 16.0), vec2(g.size().x + 20.0, 28.0));
            if rc.right() > barre.right() {
                break;
            }
            let rep = ui.interact(rc, ui.scope_id().with(("puce", t)), Sense::click());
            let choisie = self.prefixe == Some(t);
            let fond = if rep.hovered() || choisie { Color32::BLACK.gamma_multiply(0.55) } else { Color32::BLACK.gamma_multiply(0.35) };
            ui.painter().rect_filled(rc, 14.0, fond);
            ui.painter().rect_stroke(rc, 14.0, egui::Stroke::new(1.0, if choisie { p.accent } else { Color32::WHITE.gamma_multiply(0.16) }), egui::StrokeKind::Inside);
            ui.painter().text(pos2(rc.left() + 10.0, rc.center().y), egui::Align2::LEFT_CENTER, t, gras(12.5), p.accent);
            let gt = ui.painter().layout_no_wrap(t.to_string(), gras(12.5), Color32::WHITE).size().x;
            ui.painter().text(pos2(rc.left() + (14.0 + gt).max(24.0), rc.center().y), egui::Align2::LEFT_CENTER, nom, FontId::proportional(12.5), Color32::WHITE.gamma_multiply(0.9));
            if rep.clicked() {
                puce_clic = Some(t);
            }
            x = rc.right() + 8.0;
        }

        let hors = ui.input(|i| i.pointer.interact_pos()).is_some_and(|q| !barre.contains(q));
        if (dehors.clicked() || dehors.secondary_clicked()) && hors {
            self.cacher = true;
            return;
        }
        if rep.clicked() {
            self.ouvrir_accueil();
            return;
        }
        if let Some(t) = puce_clic {
            if t == ";" {
                self.q = ";".into();
                self.prefixe = None;
            } else {
                self.prefixe = PREFIXES.iter().find(|x| x.0 == t).map(|x| x.0);
            }
            self.focus = true;
            self.curseur_fin = true;
            self.calculer();
        }
        if let Some((k, alt)) = clic {
            self.i = k;
            self.choisir(k, alt);
        }
    }

    /// Réponse du thread du fond au changement d'un raccourci.
    pub fn raccourci_pris(&mut self, cible: crate::fond::Cible, r: Result<(), String>) {
        let t = match cible {
            crate::fond::Cible::Barre => &self.s.raccourci_barre,
            crate::fond::Cible::Accueil => &self.s.raccourci_accueil,
        };
        self.msg = Some(match r {
            Ok(()) => (tr!("Raccourci : {r}", r = socle::i18n::keys(t)), false),
            Err(e) => (format!("{} : {e}", socle::i18n::keys(t)), true),
        });
    }

    /// Raccourcis globaux de la barre et de l'accueil (réglages de l'accueil). Double appui sur
    /// celui de la barre = accueil.
    fn reglage_raccourci(&mut self, ui: &mut Ui) {
        use socle::ui::raccourcis::{Entree, Raccourci, editeur};
        ui.label(egui::RichText::new(tr!("Raccourcis")).size(socle::theme::taille::TITRE).strong());
        ui.add_space(4.0);
        let entree = |id: &str, nom: &str, defaut: &str, v: &str| Entree::depuis_texte(id, nom, Raccourci::lire(defaut), v);
        let mut liste = vec![
            entree("barre", tr!("Barre"), RACCOURCI_BARRE, &self.s.raccourci_barre),
            entree("accueil", tr!("Accueil"), RACCOURCI_ACCUEIL, &self.s.raccourci_accueil),
        ];
        if let Some(i) = editeur(ui, &self.pal, id_raccourcis(), "Launcher", &mut liste) {
            let v = liste[i].texte().unwrap_or_default();
            let cible = if i == 0 { crate::fond::Cible::Barre } else { crate::fond::Cible::Accueil };
            match cible {
                crate::fond::Cible::Barre => self.s.raccourci_barre = v.clone(),
                crate::fond::Cible::Accueil => self.s.raccourci_accueil = v.clone(),
            }
            self.saver.touch();
            self.raccourci_change = Some((cible, v));
        }
    }

    pub fn erreur(&mut self, e: String) {
        self.msg = Some((e, true));
    }

    /// Mode test : tape une requête comme l'utilisateur.
    pub fn taper(&mut self, q: &str) {
        // Captures : `assistant:<dossier>|<n>` démarre l'assistant d'espace et passe `n` étapes (« Suivant »).
        if let Some(r) = q.strip_prefix("assistant:") {
            let (projet, n) = r.split_once('|').unwrap_or((r, "0"));
            self.commande_espace(moteur::CmdEspace::Nouveau(Some(projet.to_string()).filter(|p| !p.is_empty())));
            for _ in 0..n.parse::<usize>().unwrap_or(0) {
                let i = self.assistant.as_ref().map_or(0, |a| if a.etape == crate::espace::EtapeAssistant::Fenetres { a.fenetres.len() } else { 0 });
                self.commande_espace(moteur::CmdEspace::Assistant(i));
            }
            return;
        }
        self.q = q.to_string();
        self.prefixe = None;
        self.normaliser();
        self.calculer();
        #[cfg(feature = "capture")]
        {
            self.curseur_fin = true; // requêtes successives (script) : le curseur suit la fin du texte
        }
    }

    /// `--action` reçu par l'instance ouverte : exécuté en fond, sans montrer la barre.
    pub fn action_en_fond(&mut self, q: String) {
        let d = self.d.clone();
        let mut s = Settings { demarrage: self.s.demarrage, appris: self.s.appris.clone(), snippets: self.s.snippets.clone(), derniere: self.s.derniere.clone(), maj: Default::default(), langue: self.s.langue.clone(), apparence: self.s.apparence.clone(), epingles: vec![], espaces: self.s.espaces.clone(), espace_actif: None, bascule: vec![], raccourci_accueil: String::new(), raccourci_barre: String::new() };
        self.fond(move || {
            let r = App::action_directe(&d, &mut s, &q);
            Evt::Action(r, s.appris, s.derniere)
        });
    }
}

/// Chaque mot de `q` commence un mot de `texte` (« fond uni », « appar »).
fn mots_commencent(texte: &str, q: &str) -> bool {
    let t = socle::fuzzy::fold(texte);
    let mots: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|m| !m.is_empty()).collect();
    let q = socle::fuzzy::fold(q);
    q.split_whitespace().all(|w| mots.iter().any(|m| m.starts_with(w)))
}

/// Nom d'un préfixe sous la barre : en minuscules comme sur la maquette (sauf les noms d'apps).
fn libelle_puce(lib: &str) -> String {
    let t = tr!(lib);
    if ["Tube", "Clip", "Tasks", "Control", "Lookout", "Claude"].contains(&lib) { t.to_string() } else { t.to_lowercase() }
}

fn gras(t: f32) -> FontId {
    FontId::new(t, socle::theme::bold())
}

/// Remplit la barre (rectangle arrondi `z` : x0, y0, x1, y1, rayon) avec `f(x, y)`.
fn remplir_zone(buf: &mut [u32], w: usize, h: usize, z: [i32; 5], f: impl Fn(usize, usize) -> u32) {
    let [x0, y0, x1, y1, r] = z;
    let r = r.min((x1 - x0) / 2).min((y1 - y0) / 2).max(0);
    for y in y0.max(0)..y1.min(h as i32) {
        let dy = (y - y0).min(y1 - 1 - y);
        let ins = if dy < r {
            let d = (r - dy) as f32 - 0.5;
            r - ((r * r) as f32 - d * d).max(0.0).sqrt().round() as i32
        } else {
            0
        };
        let (a, b) = ((x0 + ins).max(0) as usize, (x1 - ins).min(w as i32).max(0) as usize);
        let ligne = &mut buf[y as usize * w..(y as usize + 1) * w];
        for x in a..b.max(a) {
            ligne[x] = f(x, y as usize);
        }
    }
}

/// Ombre portée d'un rectangle arrondi (opacité 0..255 par pixel, nulle dans la barre) : bord
/// flou de ±`s` autour du rectangle décalé de `dy` vers le bas, comme `egui::Shadow` de la maquette.
fn masque_ombre(w: usize, h: usize, z: [i32; 5], dy: f32, s: f32, force: f32) -> Vec<u8> {
    let mut m = vec![0u8; w * h];
    let [x0, y0, x1, y1, r] = z.map(|v| v as f32);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0 + dy);
    let (bx, by) = ((x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
    // distance signée au rectangle arrondi décalé (négative dedans)
    let dist = |px: f32, py: f32| {
        let (qx, qy) = ((px - cx).abs() - bx, (py - cy).abs() - by);
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
    };
    for y in 0..h {
        let py = y as f32 + 0.5;
        if py < y0 + dy - s || py > y1 + dy + s {
            continue;
        }
        for x in 0..w {
            let px = x as f32 + 0.5;
            if dist(px, py - dy) < -0.5 {
                continue; // dans la barre : le verre recouvre
            }
            let d = dist(px, py);
            let t = ((d + s) / (2.0 * s)).clamp(0.0, 1.0);
            let a = force * (1.0 - t * t * (3.0 - 2.0 * t));
            m[y * w + x] = (a * 255.0) as u8;
        }
    }
    m
}

/// Ligne en style « action » (carré gris, titre normal, plus basse) : sections d'actions et commandes.
fn style_action(r: &Res) -> bool {
    r.ico == Ico::Commande || section(r).starts_with(tr!("Actions"))
}

/// Couleurs des tuiles sans vraie icône (celles de la maquette).
const TUILES: [u32; 10] = [0x3EC6B5, 0x79B8FF, 0xC3A1FF, 0xFF6B9A, 0xF5B83D, 0xFF8A65, 0x8C9BFF, 0xC97CF0, 0x3EE6A8, 0x56D4C8];

/// Couleur stable d'un nom (projets, apps sans icône) ; une app maison garde la sienne.
pub(crate) fn couleur_de(nom: &str) -> Color32 {
    if let Some(i) = socle::theme::identite::TOUTES.iter().find(|i| socle::fuzzy::fold(i.nom) == socle::fuzzy::fold(nom)) {
        return i.accent_sombre;
    }
    let h = nom.bytes().fold(0x811C_9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    socle::theme::hex(TUILES[(h % TUILES.len() as u32) as usize])
}

/// Icône d'une app maison d'après son nom (Explorateur : dossier, Tube : vidéo…).
pub(crate) fn icone_de_nom(nom: &str) -> Option<socle::icons::Icon> {
    socle::theme::identite::TOUTES.iter().find(|i| socle::fuzzy::fold(i.nom) == socle::fuzzy::fold(nom)).map(|i| i.icone)
}

/// Carré d'appli de la maquette : dégradé de la couleur, icône blanche (coins à 26 %).
pub(crate) fn tuile(ui: &Ui, r: Rect, c: Color32, ic: socle::icons::Icon) {
    let haut = socle::theme::blend(c, Color32::WHITE, 0.18);
    let bas = socle::theme::blend(c, Color32::BLACK, 0.22);
    degrade_vertical(ui, r, haut, bas, egui::CornerRadius::same((r.width() * 0.26) as u8));
    socle::icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(r.width() * 0.56, r.width() * 0.56)), ic, Color32::WHITE);
}

/// Dégradé vertical `a` → `b` à coins arrondis : texture de 64 px étirée, gardée par egui.
pub(crate) fn degrade_vertical(ui: &Ui, r: Rect, a: Color32, b: Color32, coins: egui::CornerRadius) {
    let id = egui::Id::unique("lanceur.degrade-v").with((a, b));
    let tex = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let px: Vec<Color32> = (0..64).map(|i| socle::theme::blend(a, b, i as f32 / 63.0)).collect();
        let t = ui.ctx().load_texture("lanceur-degrade-v", egui::ColorImage::new([1, 64], px), egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().add(egui::epaint::RectShape::filled(r, coins, Color32::WHITE).with_texture(tex.id(), uv));
}

/// Touche dessinée de la maquette (« Maj ↵ ») : boîte de 18 de haut, coins de 5, texte 11.
/// `pos` = coin haut gauche ; renvoie sa largeur.
pub(crate) fn touche(painter: &egui::Painter, pos: egui::Pos2, s: &str, p: &socle::theme::Palette) -> f32 {
    let g = painter.layout_no_wrap(s.to_string(), FontId::proportional(11.0), p.muted);
    let r = Rect::from_min_size(pos, vec2(g.size().x + 10.0, 18.0));
    painter.rect(r, 5.0, p.soft, egui::Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
    painter.galley(pos2(r.left() + 5.0, r.center().y - g.size().y / 2.0), g, p.muted);
    r.width()
}

/// Largeur d'une touche dessinée.
pub(crate) fn largeur_touche(painter: &egui::Painter, s: &str) -> f32 {
    painter.layout_no_wrap(s.to_string(), FontId::proportional(11.0), Color32::WHITE).size().x + 10.0
}

fn icone(i: Ico) -> socle::icons::Icon {
    use socle::icons::Icon;
    match i {
        Ico::App => Icon::Grid,
        Ico::Maison => Icon::Logo,
        Ico::Jeu => Icon::Gamepad,
        Ico::Dossier => Icon::Folder,
        Ico::Fichier => Icon::File,
        Ico::Calc => Icon::Command,
        Ico::Web => Icon::Link,
        Ico::Commande => Icon::Settings,
        Ico::Code => Icon::Code,
        Ico::Terminal | Ico::Claude => Icon::Terminal,
        Ico::Git => Icon::Git,
        Ico::Copier => Icon::Copy,
        Ico::Tuer => Icon::Close,
        Ico::Son => Icon::Volume,
        Ico::Memoire => Icon::History,
        Ico::Tache => Icon::Check,
        Ico::Jauge => Icon::Memory,
        Ico::Video => Icon::Play,
        Ico::Repeter => Icon::Refresh,
        Ico::Texte => Icon::TextFile,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anglais_complet() {
        socle::i18n::check(EN).unwrap();
        let manque = socle::i18n::missing(std::path::Path::new("src"), EN);
        assert!(manque.is_empty(), "textes sans anglais : {manque:#?}");
        // Textes passés par une variable : invisibles pour `missing`.
        let variables = PREFIXES.iter().map(|p| p.1).chain(["Snippets", "Jour", "Soir", "Nuit", "Grotte", "o", "Ko", "Mo", "Go", "To", "j", "sem", "an", "tasse"]);
        // Identiques dans les deux langues : pas besoin d'une ligne.
        let pareils = ["Tube", "Clip", "Tasks", "Control", "Lookout", "Claude", "Google", "YouTube", "GitHub", "Snippets"];
        for k in variables.filter(|k| !pareils.contains(k)) {
            assert!(EN.lines().any(|l| l.starts_with(&format!("{k} = "))), "sans anglais : {k}");
        }
    }

    #[test]
    fn ancien_raccourci_win_garde() {
        use socle::ui::raccourcis::{Entree, Raccourci};
        let e = Entree::depuis_texte("accueil", "Accueil", Raccourci::lire(RACCOURCI_ACCUEIL), "Win+Maj+Espace");
        assert_eq!(e.texte_libre.as_deref(), Some("Win+Maj+Espace"), "affiché tel quel");
        assert_eq!(e.texte().as_deref(), Some("Win+Maj+Espace"), "réenregistré tel quel");
        assert!(crate::fond::analyser(&e.texte().unwrap_or_default()).is_some(), "toujours pris par Windows");
        let b = Entree::depuis_texte("barre", "Barre", Raccourci::lire(RACCOURCI_BARRE), RACCOURCI_BARRE);
        assert_eq!(b.texte().as_deref(), Some(RACCOURCI_BARRE));
    }

    #[test]
    fn chiffres_de_bilan() {
        assert_eq!(integr::lire_chiffres("ecran\t312\njeu\t65\ncommits\t23\n"), [Some(312), Some(65), Some(23)]);
        assert_eq!(integr::lire_chiffres("ecran\t5\nconcentre\t3\n"), [Some(5), None, None]);
        assert_eq!(duree(312), "5 h 12");
        assert_eq!(duree(52), "52 min");
    }

    #[test]
    fn action_incomplete_ne_boucle_pas() {
        let d = Donnees { items: vec![], index: socle::fuzzy::Index::new(), projets: vec![], apps: Apps::default(), taux: Default::default() };
        let mut s = Settings::default();
        assert!(App::action_directe(&d, &mut s, "volume").is_err());
    }
}

#[cfg(test)]
mod tests_renommage {
    /// Faux profil : `%APPDATA%\\Lanceur` et `%LOCALAPPDATA%\\Lanceur` → Launcher, ancien en `.migre`.
    #[test]
    fn migration_lanceur_vers_launcher() {
        let t = std::env::temp_dir().join(format!("launcher-migration-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let (roam, local) = (t.join("Roaming"), t.join("Local"));
        std::fs::create_dir_all(roam.join(super::ANCIEN)).unwrap();
        std::fs::create_dir_all(local.join(super::ANCIEN).join("jaquettes")).unwrap();
        std::fs::write(roam.join(super::ANCIEN).join("settings.json"), b"{\"langue\":\"fr\"}").unwrap();
        std::fs::write(local.join(super::ANCIEN).join("jaquettes").join("a.png"), b"png").unwrap();
        let m = socle::paths::migrer_dans(&[roam.clone(), local.clone()], super::ANCIEN, super::NOUVEAU);
        assert!(!matches!(m, socle::paths::Migration::Echec(_)));
        assert_eq!(std::fs::read(roam.join("Launcher").join("settings.json")).unwrap(), b"{\"langue\":\"fr\"}");
        assert_eq!(std::fs::read(local.join("Launcher").join("jaquettes").join("a.png")).unwrap(), b"png");
        assert!(roam.join("Lanceur.migre").is_dir() && local.join("Lanceur.migre").is_dir() && !roam.join("Lanceur").exists());
        let _ = std::fs::remove_dir_all(&t);
    }
}

/// Essai d'une vraie mise à jour (`cargo test -- --ignored essai_maj`) : une copie de l'exe de test,
/// sous le nom de l'appli dans un dossier temporaire, se remplace par la release publiée.
#[cfg(test)]
mod essai_maj {
    use super::UPDATER;

    #[test]
    #[ignore]
    fn essai_maj_lance() {
        let dossier = std::env::temp_dir().join("LauncherEssaiMaj");
        let _ = std::fs::remove_dir_all(&dossier);
        std::fs::create_dir_all(&dossier).unwrap();
        let copie = dossier.join("Launcher.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &copie).unwrap();
        let st = std::process::Command::new(&copie).args(["--exact", "app::essai_maj::essai_maj_interne", "--ignored", "--nocapture"]).env("LANCEUR_ESSAI_MAJ", "1").status().unwrap();
        assert!(st.success());
        println!("exe remplacé : {}", copie.display());
    }

    #[test]
    #[ignore]
    fn essai_maj_interne() {
        if std::env::var_os("LANCEUR_ESSAI_MAJ").is_none() {
            return;
        }
        let u = socle::update::Updater { current: "0.0.1", ..UPDATER.clone() };
        let r = u.check().unwrap().expect("une release publiée");
        u.install(&r, &|_| {}).unwrap();
    }
}

#[cfg(test)]
mod reglages_anciens {
    #[test]
    fn un_ancien_reglage_se_lit_toujours() {
        let s: super::Settings = serde_json::from_str(r#"{"last_update_check": 123, "demarrage": false}"#).unwrap();
        assert!(!s.demarrage && s.maj.auto && s.maj.derniere == 0);
    }
}
