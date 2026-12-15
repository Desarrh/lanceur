//! Le moteur : une requête tapée → une liste de résultats, chacun avec son action.
//! Pur et synchrone (testable) : ce qui est lent (fichiers, Vigie, Mémoire…) est demandé par une
//! `Req`, calculé ailleurs sur un thread, puis relu dans `Ctx::asyncs` au tour suivant.
use crate::calc;
use crate::espace::Espace;
use crate::sources::{Genre, Item};
use serde::{Deserialize, Serialize};
use socle::tr;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ico {
    App,
    Maison,
    Jeu,
    Dossier,
    Fichier,
    Calc,
    Web,
    Commande,
    Code,
    Terminal,
    Git,
    Copier,
    Tuer,
    Son,
    Memoire,
    Tache,
    Jauge,
    Video,
    Repeter,
    Claude,
    Texte,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Sys {
    Verrouiller,
    Veille,
    ViderCorbeille,
    Volume(f32),
    Muet,
    Sortie(String),
    Recharger,
    Reglages,
    Quitter,
    /// Code de langue (`fr`, `en`).
    Langue(String),
    /// Accueil plein écran.
    Accueil,
    /// Commande d'apparence du socle (`apparence.*`).
    Apparence(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    /// ShellExecute : fichier, dossier, .lnk, URL, exe.
    Ouvrir { cible: String, args: Option<String>, dossier: Option<String> },
    /// Ouvrir le dossier parent, fichier sélectionné.
    Reveler(String),
    Copier(String),
    /// Lance un exe et affiche sa sortie (une ligne) dans la barre, qui reste ouverte.
    Sortie { exe: String, args: Vec<String> },
    /// Lance un exe sans l'attendre (un jeu par Ultimate) : la barre se ferme.
    Lancer { exe: String, args: Vec<String> },
    Tuer { pid: u32, exe: String },
    Sys(Sys),
    /// Remplace le texte de la barre (complétion).
    Remplir(String),
    /// Un espace de travail : ouvrir, fermer, basculer, enregistrer.
    Espace(CmdEspace),
    Rien,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CmdEspace {
    Ouvrir(String),
    /// Mettre le projet en pause (Lookout), en retenant les positions.
    Pause(String),
    /// Fermer poliment les fenêtres de l'espace, en retenant les positions.
    Fermer(String),
    /// Basculer vers le jeu (espace par son nom, sinon le dernier ouvert).
    Jeu(Option<String>),
    Travail(Option<String>),
    /// Assistant « Enregistrer ce qui est ouvert » (dossier du projet, si on part de `d projet`).
    Nouveau(Option<String>),
    Importer(String),
    /// Ligne choisie dans l'assistant.
    Assistant(usize),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Res {
    pub ico: Ico,
    pub titre: String,
    pub sous: String,
    pub action: Action,
    /// Maj+Entrée.
    #[serde(default)]
    pub alt: Option<Action>,
    /// Clé d'apprentissage (fréquence et récence).
    #[serde(default)]
    pub cle: Option<String>,
    /// Demande une 2e validation (Entrée deux fois).
    #[serde(default)]
    pub confirmer: bool,
    #[serde(default)]
    pub couleur: Option<[u8; 3]>,
    /// Image : `p:<chemin>` icône Windows du fichier, `t:<ext>` icône d'un type, `j:<clé>|<appid>|<url>` jaquette.
    #[serde(default)]
    pub img: Option<String>,
    /// Section imposée (sinon déduite de l'icône).
    #[serde(default)]
    pub section: Option<String>,
}

impl Res {
    pub fn new(ico: Ico, titre: impl Into<String>, sous: impl Into<String>, action: Action) -> Res {
        Res { ico, titre: titre.into(), sous: sous.into(), action, alt: None, cle: None, confirmer: false, couleur: None, img: None, section: None }
    }
    pub fn cle(mut self, c: impl Into<String>) -> Res {
        self.cle = Some(c.into());
        self
    }
    pub fn confirmer(mut self) -> Res {
        self.confirmer = true;
        self
    }
}

/// Travail lent demandé par le moteur.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Req {
    Fichiers(String),
    Memoire(String),
    VigieDev,
    Ram,
    Bilan,
    Claude,
    Sorties,
    /// `Taches.exe --comprendre "<texte>" --json` : aperçu de la tâche qui sera ajoutée.
    TachesComprendre(String),
    /// `Taches.exe --lister … --json` : `None` = Ma journée, `Some(t)` = recherche dans tout.
    TachesLister(Option<String>),
    /// `Control.exe --etat --json` : niveau d'écran actuel.
    PenombreEtat,
    /// `Viewer.exe --formats <ext>` : conversions possibles pour une extension.
    Formats(String),
    /// Fichiers copiés dans le presse-papiers (pour « convertir »).
    PressePapiers,
}

/// Apps maison trouvées, avec ce que leur CLI sait faire (règle 4 : absente = entrée masquée).
#[derive(Clone, Debug, Default)]
pub struct Apps {
    pub tube: Option<PathBuf>,
    pub vigie: Option<PathBuf>,
    /// Vigie déclare `etat-dev couper-dev` dans `VigieCli`.
    pub vigie_dev: bool,
    /// Lookout sait `--pause-projet` et `--reveil-projet`.
    pub vigie_pause: bool,
    pub memoire: Option<PathBuf>,
    pub memoire_cherche: bool,
    /// `MemoireCli` (ou `ClipCli`) contient `snippets` et `snippet` : « ;nom » montre aussi ceux de Clip.
    pub memoire_snippets: bool,
    pub bilan: Option<PathBuf>,
    pub bilan_resume: bool,
    /// `BilanCli` contient `chiffres` : minutes d'écran, de concentration et de jeu du jour.
    pub bilan_chiffres: bool,
    pub taches: Option<PathBuf>,
    /// `TachesCli` contient `ajouter comprendre lister cocher`.
    pub taches_cli: bool,
    pub penombre: Option<PathBuf>,
    /// `PenombreCli` contient `niveau urgence etat`.
    pub penombre_cli: bool,
    /// Control (écran, son, micro, scènes) : `ControlCli` (ou l'ancien `CentreCli`) liste ses commandes.
    pub control: Option<PathBuf>,
    pub control_scene: bool,
    pub control_micro: bool,
    /// `volume` et `sortie` : le son passe par Control quand il est là.
    pub control_son: bool,
    /// Ultimate : `UltimateCli` contient `play` (lancer un jeu par son id) et `pick` (« à quoi je joue »).
    pub ultimate: Option<PathBuf>,
    pub ultimate_play: bool,
    pub ultimate_pick: bool,
    /// Viewer : `ViewerCli` (ou `LecteurCli`) contient `convert` et `formats`.
    pub viewer: Option<PathBuf>,
    pub viewer_convert: bool,
    pub files: Option<PathBuf>,
    pub code: Option<PathBuf>,
    pub wt: Option<PathBuf>,
    pub claude: Option<PathBuf>,
}

/// Un snippet de Clip : son nom et les champs à remplir (jamais son texte).
#[derive(Clone, Debug, PartialEq)]
pub struct SnippetClip {
    pub nom: String,
    pub champs: Vec<String>,
}

/// Mémoire des choix : fréquence + récence par clé, et dernier choix pour une requête exacte.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Appris {
    #[serde(default)]
    pub usage: HashMap<String, (u32, u64)>,
    #[serde(default)]
    pub requetes: HashMap<String, String>,
}

pub fn maintenant() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Appris {
    /// Bonus de score (0–300) : fréquence plafonnée + récence.
    pub fn bonus(&self, cle: &str) -> i32 {
        let Some(&(n, t)) = self.usage.get(cle) else { return 0 };
        let age = maintenant().saturating_sub(t);
        let recent = if age < 3600 { 120 } else if age < 86_400 { 80 } else if age < 7 * 86_400 { 40 } else if age < 30 * 86_400 { 15 } else { 0 };
        (n.min(30) as i32) * 6 + recent
    }
    pub fn noter(&mut self, requete: &str, cle: &str) {
        let e = self.usage.entry(cle.to_string()).or_insert((0, 0));
        e.0 = e.0.saturating_add(1);
        e.1 = maintenant();
        let q = socle::fuzzy::fold(requete.trim());
        if !q.is_empty() && q.len() <= 24 {
            self.requetes.insert(q, cle.to_string());
        }
        // Borne : on oublie les moins utiles.
        if self.usage.len() > 2000 {
            let mut v: Vec<_> = self.usage.iter().map(|(k, (n, t))| (k.clone(), *n as u64 * 86_400 + t)).collect();
            v.sort_by_key(|x| x.1);
            for (k, _) in v.iter().take(500) {
                self.usage.remove(k);
            }
        }
        if self.requetes.len() > 1000 {
            self.requetes.clear();
        }
    }
}

pub struct Ctx<'a> {
    pub items: &'a [Item],
    pub index: &'a socle::fuzzy::Index,
    pub appris: &'a Appris,
    pub taux: &'a calc::Rates,
    pub snippets: &'a BTreeMap<String, String>,
    pub snippets_clip: &'a [SnippetClip],
    pub espaces: &'a [Espace],
    pub projets: &'a [PathBuf],
    pub apps: &'a Apps,
    pub sel: Option<&'a str>,
    pub derniere: Option<&'a Res>,
    pub asyncs: &'a HashMap<Req, Vec<Res>>,
}

/// Commandes intégrées. La clé d'apprentissage reste en français : elle survit au changement de langue.
pub fn commandes(apps: &Apps) -> Vec<Res> {
    let ouvrir = |c: &str| Action::Ouvrir { cible: c.into(), args: None, dossier: None };
    let mut v = vec![
        Res::new(Ico::Commande, tr!("Verrouiller"), tr!("Windows · verrouiller la session"), Action::Sys(Sys::Verrouiller)).cle("cmd:Verrouiller"),
        Res::new(Ico::Commande, tr!("Veille"), tr!("Windows · mettre en veille"), Action::Sys(Sys::Veille)).confirmer().cle("cmd:Veille"),
        Res::new(Ico::Commande, tr!("Vider la corbeille"), tr!("Windows · Windows demandera confirmation"), Action::Sys(Sys::ViderCorbeille)).cle("cmd:Vider la corbeille"),
        Res::new(Ico::Dossier, tr!("Corbeille"), tr!("Windows · ouvrir"), ouvrir("shell:RecycleBinFolder")).cle("cmd:Corbeille"),
        Res::new(Ico::Son, tr!("Muet"), tr!("Son · couper ou remettre"), Action::Sys(Sys::Muet)).cle("cmd:Muet"),
        Res::new(Ico::Son, tr!("Volume"), tr!("Son · tape « vol 30 »"), Action::Remplir("vol ".into())).cle("cmd:Volume"),
        Res::new(Ico::Son, tr!("Sortie audio"), tr!("Son · changer de périphérique"), Action::Remplir(format!("{} ", tr!("sortie")))).cle("cmd:Sortie audio"),
        Res::new(Ico::Commande, tr!("Accueil de Launcher"), tr!("Plein écran : reprendre, fréquents, projets · Alt+Espace deux fois"), Action::Sys(Sys::Accueil)).cle("cmd:Accueil du Lanceur"),
        Res::new(Ico::Commande, tr!("Paramètres de Launcher"), tr!("Ouvre settings.json (snippets, réglages)"), Action::Sys(Sys::Reglages)).cle("cmd:Paramètres du Lanceur"),
        Res::new(Ico::Commande, tr!("Recharger l'index de Launcher"), tr!("Relit apps, jeux et fichiers"), Action::Sys(Sys::Recharger)).cle("cmd:Recharger l'index du Lanceur"),
        Res::new(Ico::Commande, tr!("Quitter Launcher"), tr!("Ferme l'app (Alt+Espace ne marchera plus)"), Action::Sys(Sys::Quitter)).cle("cmd:Quitter le Lanceur"),
    ];
    // « Langue : English » (« Language: Français » en anglais).
    for (code, nom) in socle::i18n::languages().into_iter().filter(|l| l.0 != socle::i18n::current()) {
        v.push(Res::new(Ico::Commande, tr!("Langue : {nom}", nom = nom), tr!("Launcher · changer de langue"), Action::Sys(Sys::Langue(code.into()))).cle(format!("cmd:langue-{code}")));
    }
    if let Some(vg) = &apps.vigie {
        let e = vg.to_string_lossy().into_owned();
        v.push(Res::new(Ico::Jeu, tr!("Mode jeu"), tr!("Lookout · endort les apps lourdes, plan performances"), Action::Sortie { exe: e.clone(), args: vec!["--avant-jeu".into()] }).confirmer().cle("cmd:Mode jeu"));
        v.push(Res::new(Ico::Jeu, tr!("Fin du mode jeu"), tr!("Lookout · réveille les apps, rétablit le plan"), Action::Sortie { exe: e, args: vec!["--apres-jeu".into()] }).cle("cmd:Fin du mode jeu"));
        v.push(Res::new(Ico::Jauge, "RAM", tr!("Mémoire utilisée"), Action::Remplir("ram".into())).cle("cmd:RAM"));
    }
    if let (Some(u), true) = (&apps.ultimate, apps.ultimate_pick) {
        v.push(Res::new(Ico::Jeu, tr!("À quoi je joue ?"), tr!("Ultimate · choisit un jeu pour toi"), Action::Lancer { exe: u.to_string_lossy().into_owned(), args: vec!["--pick".into()] }).cle("cmd:À quoi je joue ?"));
    }
    if apps.bilan_resume {
        v.push(Res::new(Ico::Jauge, "Recap", tr!("Résumé de la semaine"), Action::Remplir("bilan".into())).cle("cmd:Bilan"));
    }
    v
}

/// Remplace les lettres d'une frappe AZERTY ↔ QWERTY (a/q, z/w, m/;).
pub fn clavier_inverse(q: &str) -> String {
    q.chars()
        .map(|c| match c {
            'a' => 'q',
            'q' => 'a',
            'z' => 'w',
            'w' => 'z',
            'A' => 'Q',
            'Q' => 'A',
            'Z' => 'W',
            'W' => 'Z',
            ';' => 'm',
            c => c,
        })
        .collect()
}

fn url(s: &str) -> String {
    let mut o = String::new();
    for b in s.trim().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            b' ' => o.push('+'),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

fn web(titre: &str, sous: &str, u: String) -> Res {
    Res::new(Ico::Web, titre, sous, Action::Ouvrir { cible: u, args: None, dossier: None })
}

fn ico(g: Genre) -> Ico {
    match g {
        Genre::App => Ico::App,
        Genre::Maison => Ico::Maison,
        Genre::Jeu => Ico::Jeu,
        Genre::Commande => Ico::Commande,
    }
}

pub fn item_res(it: &Item, apps: &Apps) -> Res {
    // Un jeu de la bibliothèque d'Ultimate se lance par Ultimate (mode jeu, suivi) ; sans ça, comme avant.
    let action = match (&it.id, &apps.ultimate) {
        (Some(id), Some(u)) if it.genre == Genre::Jeu && apps.ultimate_play => Action::Lancer { exe: u.to_string_lossy().into_owned(), args: vec!["--play".into(), id.clone()] },
        _ => Action::Ouvrir { cible: it.cible.clone(), args: None, dossier: None },
    };
    let mut r = Res::new(ico(it.genre), it.nom.clone(), it.detail.clone(), action).cle(it.cible.clone());
    r.img = it.img.clone();
    if !it.cible.contains("://") {
        r.alt = Some(Action::Reveler(it.cible.clone()));
    }
    r
}

/// Recherche floue dans les apps et jeux (+ commandes), avec repli AZERTY ↔ QWERTY.
fn chercher(q: &str, cx: &Ctx, seulement: Option<Genre>, limit: usize) -> Vec<(i32, Res)> {
    let mut out: Vec<(i32, Res)> = vec![];
    let mut vus = std::collections::HashSet::new();
    let mut une = |q: &str, malus: i32, out: &mut Vec<(i32, Res)>| {
        for h in cx.index.search(q, limit * 2) {
            let it = &cx.items[h.index];
            if seulement.is_some_and(|g| g != it.genre) || !vus.insert(h.index) {
                continue;
            }
            out.push((h.score + cx.appris.bonus(&it.cible) - malus, item_res(it, cx.apps)));
        }
    };
    une(q, 0, &mut out);
    let inv = clavier_inverse(q);
    if inv != q && out.iter().all(|(s, _)| *s < 1500) {
        une(&inv, 400, &mut out);
    }
    if seulement.is_none() {
        for c in commandes(cx.apps) {
            // Le nom français (dans la clé) marche aussi en anglais : les boutons Stream Deck restent valables.
            let fr = c.cle.as_deref().and_then(|k| k.strip_prefix("cmd:")).unwrap_or("");
            // Quelques phrases anglaises marchent aussi dans l'interface française (et l'inverse par la clé).
            let en = if fr == "À quoi je joue ?" { "what should i play" } else { "" };
            let score = |q: &str| socle::fuzzy::score(&c.titre, q).max(socle::fuzzy::score(fr, q)).max(socle::fuzzy::score(en, q));
            let s = score(q).or_else(|| score(&inv).map(|s| s - 400));
            if let Some(s) = s {
                let bonus = c.cle.as_deref().map_or(0, |k| cx.appris.bonus(k));
                out.push((s + bonus + 50, c));
            }
        }
    }
    out
}

fn trier(mut v: Vec<(i32, Res)>, q: &str, cx: &Ctx) -> Vec<Res> {
    // Le dernier choix pour exactement cette requête passe devant.
    if let Some(cle) = cx.appris.requetes.get(&socle::fuzzy::fold(q.trim())) {
        for (s, r) in v.iter_mut() {
            if r.cle.as_deref() == Some(cle) {
                *s += 10_000;
            }
        }
    }
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|x| x.1).collect()
}

/// Actions sur le texte sélectionné dans l'app au premier plan.
fn selection(sel: &str, cx: &Ctx) -> Vec<Res> {
    let court: String = sel.chars().take(40).collect::<String>().replace(['\n', '\r'], " ");
    let court = if sel.chars().count() > 40 { format!("{court}…") } else { court };
    let mut v = vec![];
    let t = sel.trim();
    if (t.starts_with("http://") || t.starts_with("https://")) && !t.contains(char::is_whitespace) {
        v.push(web(tr!("Ouvrir le lien"), &court, t.to_string()));
    }
    // Chemin réseau : proposé sans vérifier, sinon ouvrir la barre contacterait le serveur (gel, identifiants envoyés).
    let reseau = t.starts_with("\\\\") && !t.contains('\n');
    if reseau || t.len() > 2 && t.as_bytes().get(1) == Some(&b':') && std::path::Path::new(t).exists() {
        v.push(Res::new(Ico::Dossier, tr!("Ouvrir le chemin"), &court, Action::Ouvrir { cible: t.to_string(), args: None, dossier: None }));
    }
    if let Some(c) = calc::eval(t, cx.taux) {
        v.push(Res::new(Ico::Calc, c.display.clone(), tr!("Sélection « {s} » · Entrée copie", s = court), Action::Copier(c.copy.clone())));
    }
    if (t.starts_with('{') || t.starts_with('[')) && let Ok(j) = serde_json::from_str::<serde_json::Value>(t) {
        let joli = serde_json::to_string_pretty(&j).unwrap_or_default();
        v.push(Res::new(Ico::Code, tr!("JSON : formater et copier"), &court, Action::Copier(joli)));
        let compact = serde_json::to_string(&j).unwrap_or_default();
        v.push(Res::new(Ico::Code, tr!("JSON : compacter et copier"), &court, Action::Copier(compact)));
    }
    v.push(web(tr!("Traduire en français"), &court, format!("https://translate.google.com/?sl=auto&tl=fr&text={}", url(t))));
    v.push(web(tr!("Traduire en anglais"), &court, format!("https://translate.google.com/?sl=auto&tl=en&text={}", url(t))));
    v.push(web(tr!("Chercher sur le web"), &court, format!("https://www.google.com/search?q={}", url(t))));
    v
}

/// Résultats pour une requête, et le travail lent à lancer.
pub fn requete(q: &str, cx: &Ctx) -> (Vec<Res>, Vec<Req>) {
    let mut reqs = vec![];
    let r = requete_(q, cx, &mut reqs);
    (r, reqs)
}

fn asyncs(cx: &Ctx, r: &Req, reqs: &mut Vec<Req>) -> Vec<Res> {
    match cx.asyncs.get(r) {
        Some(v) => v.clone(),
        None => {
            reqs.push(r.clone());
            vec![]
        }
    }
}

fn requete_(q: &str, cx: &Ctx, reqs: &mut Vec<Req>) -> Vec<Res> {
    let brut = q;
    let q = q.trim_start();
    // « +acheter du lait » vaut « + acheter du lait » (mais « +5 » reste un calcul).
    let plus;
    let q = if q.starts_with('+') && q[1..].trim_start().chars().next().is_some_and(char::is_alphabetic) {
        plus = format!("+ {}", q[1..].trim_start());
        plus.as_str()
    } else {
        q
    };
    if q == "?" {
        return aide(cx, usize::MAX, 0);
    }
    if q.is_empty() {
        let mut v = cx.sel.map(|s| selection(s, cx)).unwrap_or_default();
        for r in v.iter_mut() {
            r.section = Some(tr!("Texte sélectionné").into());
        }
        if let Some(d) = cx.derniere {
            let mut r = d.clone();
            // La dernière action enregistrée peut déjà porter la mention, dans l'une ou l'autre langue.
            let sous = r.sous.trim_start_matches("! · refaire · ").trim_start_matches("! · again · ");
            r.sous = format!("{} · {sous}", tr!("! · refaire"));
            r.section = Some(tr!("Dernière action").into());
            v.push(r);
        }
        // Récents et fréquents.
        let mut top: Vec<(i32, &Item)> = cx.items.iter().map(|i| (cx.appris.bonus(&i.cible), i)).filter(|x| x.0 > 0).collect();
        top.sort_by(|a, b| b.0.cmp(&a.0));
        v.extend(top.into_iter().take(7).map(|(_, i)| {
            let mut r = item_res(i, cx.apps);
            r.section = Some(tr!("Récents et fréquents").into());
            r
        }));
        // Quelques astuces (une par appli installée, qui tournent chaque jour) : les mots s'apprennent seuls.
        v.extend(aide(cx, 3, maintenant() / 86_400));
        return v;
    }
    if q == "!" {
        return cx.derniere.cloned().into_iter().collect();
    }
    let (tete, reste) = match q.split_once(' ') {
        Some((a, b)) => (a.to_lowercase(), b.trim()),
        None => (q.to_lowercase(), ""),
    };
    let a_espace = q.contains(' ');

    // Mots clairs (français et anglais) : même résultat que la lettre ; les résultats normaux restent dessous.
    let mot = mot_cle(&tete, reste, a_espace, cx, reqs);
    if !mot.is_empty() {
        let mut v = mot;
        v.extend(general(q, brut, cx, reqs, !matches!(socle::fuzzy::fold(&tete).as_str(), "convertir" | "convert")));
        return v;
    }

    // Préfixes web.
    if a_espace {
        let web_pref = match tete.as_str() {
            "g" => Some(("Google", "https://www.google.com/search?q=")),
            "yt" => Some(("YouTube", "https://www.youtube.com/results?search_query=")),
            "gh" => Some(("GitHub", "https://github.com/search?q=")),
            _ => None,
        };
        if let Some((nom, base)) = web_pref {
            if reste.is_empty() {
                return vec![Res::new(Ico::Web, tr!("{nom} : tape ta recherche", nom = nom), "", Action::Rien)];
            }
            return vec![web(&tr!("{nom} : {q}", nom = nom, q = reste), tr!("Recherche web"), format!("{base}{}", url(reste)))];
        }
    }

    // Branché sur les apps maison.
    match tete.as_str() {
        "y" if a_espace => {
            if let Some(t) = &cx.apps.tube {
                if reste.is_empty() {
                    return vec![Res::new(Ico::Video, tr!("Tube : tape ta recherche"), "", Action::Rien)];
                }
                return vec![Res::new(Ico::Video, tr!("Tube : {q}", q = reste), tr!("Recherche dans Tube"), Action::Ouvrir { cible: t.to_string_lossy().into_owned(), args: Some(quote(reste)), dossier: None })];
            }
        }
        "v" if a_espace && cx.apps.memoire_cherche => {
            if reste.chars().count() < 2 {
                return vec![Res::new(Ico::Memoire, tr!("Clip : tape ce que tu cherches"), tr!("Presse-papiers et captures"), Action::Rien)];
            }
            let v = asyncs(cx, &Req::Memoire(reste.to_string()), reqs);
            return if v.is_empty() && !reqs.is_empty() { vec![Res::new(Ico::Memoire, tr!("Clip : recherche…"), reste, Action::Rien)] } else { v };
        }
        "t" if cx.apps.taches_cli => return taches(reste, cx, reqs),
        "n" if cx.apps.penombre_cli => return penombre(reste, cx, reqs),
        "k" if a_espace => return tuer(reste, cx, reqs),
        "p" if a_espace => {
            return trier(chercher(reste, cx, Some(Genre::Jeu), 8), reste, cx);
        }
        "d" => return dev(reste, cx),
        "c" if cx.apps.claude.is_some() => {
            let v = asyncs(cx, &Req::Claude, reqs);
            if reste.is_empty() {
                return v.into_iter().take(12).collect();
            }
            let mut s: Vec<(i32, Res)> = v.into_iter().filter_map(|r| socle::fuzzy::score(&format!("{} {}", r.titre, r.sous), reste).map(|s| (s, r))).collect();
            s.sort_by(|a, b| b.0.cmp(&a.0));
            return s.into_iter().map(|x| x.1).take(12).collect();
        }
        "vol" | "volume" if a_espace => {
            let v = volume(reste, cx);
            if !v.is_empty() {
                return v;
            }
        }
        "sortie" | "output" | "audio" => {
            let v = asyncs(cx, &Req::Sorties, reqs);
            let mut s: Vec<(i32, Res)> = v.into_iter().filter_map(|r| if reste.is_empty() { Some((0, r)) } else { socle::fuzzy::score(&r.titre, reste).map(|s| (s, r)) }).collect();
            s.sort_by(|a, b| b.0.cmp(&a.0));
            return s.into_iter().map(|x| x.1).collect();
        }
        _ => {}
    }
    if tete == "ram" && reste.is_empty() {
        return asyncs(cx, &Req::Ram, reqs);
    }
    if matches!(tete.as_str(), "bilan" | "recap") && reste.is_empty() && cx.apps.bilan_resume {
        let v = asyncs(cx, &Req::Bilan, reqs);
        return if v.is_empty() { vec![Res::new(Ico::Jauge, tr!("Recap : calcul…"), "", Action::Rien)] } else { v };
    }

    // Snippets ;nom (ceux de Clip d'abord, puis ceux de Launcher)
    if let Some(n) = q.strip_prefix(';') {
        return snippets(n, cx);
    }

    // :3000 → ce qui écoute sur le port.
    if let Some(p) = q.strip_prefix(':').and_then(|p| p.trim().parse::<u16>().ok()) {
        return port(p);
    }

    general(q, brut, cx, reqs, true)
}

/// Le cas ordinaire : calcul, texte sélectionné, apps, jeux, commandes, puis fichiers (en fond).
fn general(q: &str, brut: &str, cx: &Ctx, reqs: &mut Vec<Req>, fichiers: bool) -> Vec<Res> {
    let mut v = vec![];
    if let Some(c) = calc::eval(q, cx.taux) {
        let mut r = Res::new(Ico::Calc, c.display.clone(), tr!("Entrée copie le résultat"), Action::Copier(c.copy.clone()));
        r.couleur = c.color;
        v.push(r);
    }
    if let Some(s) = cx.sel {
        let sel: Vec<(i32, Res)> = selection(s, cx).into_iter().filter_map(|r| socle::fuzzy::score(&r.titre, q).map(|s| (s + 100, r))).collect();
        v.extend(trier(sel, q, cx));
    }
    v.extend(trier(chercher(q, cx, None, 8), q, cx).into_iter().take(8));
    // Fichiers et dossiers : en fond, après le reste.
    if fichiers && q.chars().count() >= 2 {
        v.extend(asyncs(cx, &Req::Fichiers(brut.trim().to_string()), reqs));
    }
    v
}

// ---------------------------------------------------------------------------------------------
// Mots clairs
// ---------------------------------------------------------------------------------------------

/// L'appli derrière une lettre est-elle là ? (une appli absente : son mot n'apparaît pas)
fn lettre_dispo(l: &str, a: &Apps) -> bool {
    match l {
        "v" => a.memoire_cherche,
        "t" => a.taches_cli,
        "n" => a.penombre_cli,
        "c" => a.claude.is_some(),
        "y" => a.tube.is_some(),
        _ => true,
    }
}

/// Résultats d'un mot clair (vide : ce n'est pas un mot, ou l'appli manque). `reste` suit le mot.
fn mot_cle(tete: &str, reste: &str, a_espace: bool, cx: &Ctx, reqs: &mut Vec<Req>) -> Vec<Res> {
    let t = socle::fuzzy::fold(tete);
    if !a_espace {
        return match t.as_str() {
            "aide" | "help" | "astuces" | "tips" => aide(cx, usize::MAX, 0),
            "espace" | "workspace" | "ws" => espaces(&t, "", cx),
            _ => vec![],
        };
    }
    let lettre = match t.as_str() {
        "clip" | "clipboard" | "presse-papiers" => "v",
        "+" | "tache" | "taches" | "task" | "tasks" | "todo" => "t",
        "jouer" | "play" => "p",
        "projet" | "project" => "d",
        "serveur" | "server" => "k",
        "session" => "c",
        "niveau" | "level" | "ecran" | "screen" => "n",
        "mode" | "scene" => return scenes(reste, cx),
        "micro" | "mic" => return micro(reste, cx),
        "convertir" | "convert" => return convertir(reste, cx, reqs),
        "espace" | "workspace" | "ws" | "ouvrir" | "open" | "fermer" | "close" => return espaces(&t, reste, cx),
        _ => return vec![],
    };
    if lettre_dispo(lettre, cx.apps) { requete_(&format!("{lettre} {reste}"), cx, reqs) } else { vec![] }
}

/// Scènes de Control (`mode film`, `scene game`) ; à défaut, un niveau d'écran (`mode nuit`).
fn scenes(reste: &str, cx: &Ctx) -> Vec<Res> {
    let Some(exe) = &cx.apps.control else { return vec![] };
    let e = exe.to_string_lossy().into_owned();
    let q = reste.trim();
    let mut v: Vec<(i32, Res)> = vec![];
    let juge = |noms: &[&str]| if q.is_empty() { Some(0) } else { noms.iter().filter_map(|n| socle::fuzzy::score(n, q)).max() };
    if cx.apps.control_scene {
        let liste: [(&str, &str, &str); 5] = [("jeu", tr!("Jeu"), "game"), ("film", tr!("Film"), "movie"), ("dodo", tr!("Dodo"), "sleep"), ("travail", tr!("Travail"), "work"), ("ia", tr!("IA"), "ai")];
        for (id, nom, en) in liste {
            if let Some(s) = juge(&[id, nom, en]) {
                let mut r = Res::new(Ico::Commande, tr!("Scène {nom}", nom = nom), tr!("Control · la lancer deux fois y met fin"), Action::Sortie { exe: e.clone(), args: vec!["--scene".into(), id.into()] }).cle(format!("scene:{id}"));
                r.section = Some(tr!("Scènes").into());
                v.push((s + 100, r));
            }
        }
    }
    if cx.apps.penombre_cli && !q.is_empty() {
        let niveaux: [(&str, &str); 4] = [("jour", tr!("Jour")), ("soir", tr!("Soir")), ("nuit", tr!("Nuit")), ("grotte", tr!("Grotte"))];
        for (id, nom) in niveaux {
            if let Some(s) = juge(&[id, nom]) {
                let mut r = Res::new(Ico::Jauge, tr!("Écran : {nom}", nom = nom), tr!("Control · niveau d'écran"), Action::Sortie { exe: e.clone(), args: vec!["--niveau".into(), id.into()] }).cle(format!("niveau:{id}"));
                r.section = Some(tr!("Scènes").into());
                v.push((s, r));
            }
        }
    }
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|x| x.1).collect()
}

// ---------------------------------------------------------------------------------------------
// Espaces de travail
// ---------------------------------------------------------------------------------------------

fn ligne_espace(mut r: Res) -> Res {
    r.section = Some(tr!("Espaces").into());
    r
}

/// « Ouvrir X » : avec la commande du serveur en clair, et deux Entrée, tant qu'elle n'est pas acceptée.
fn ligne_ouvrir(e: &Espace, cx: &Ctx) -> Res {
    let a_accepter = e.serveur.as_ref().filter(|s| !s.approuve);
    let sous = match a_accepter {
        Some(s) => tr!("lance « {c} » : Entrée deux fois pour accepter", c = s.ligne),
        None => tr!("{n} fenêtre(s) · {u} adresse(s)", n = e.fenetres.len(), u = e.urls.len()),
    };
    let mut r = Res::new(Ico::Code, tr!("Ouvrir « {n} »", n = e.nom), sous, Action::Espace(CmdEspace::Ouvrir(e.nom.clone()))).cle(format!("espace:{}", e.nom));
    r.confirmer = a_accepter.is_some();
    r.alt = Some(Action::Espace(if cx.apps.vigie_pause && e.projet.is_some() { CmdEspace::Pause(e.nom.clone()) } else { CmdEspace::Fermer(e.nom.clone()) }));
    ligne_espace(r)
}

fn ligne_fermer(e: &Espace, cx: &Ctx, seulement_fenetres: bool) -> Vec<Res> {
    let mut v = vec![];
    if cx.apps.vigie_pause && e.projet.is_some() && !seulement_fenetres {
        v.push(ligne_espace(Res::new(Ico::Jauge, tr!("Mettre « {n} » en pause", n = e.nom), tr!("Lookout · libère la RAM, retient les positions"), Action::Espace(CmdEspace::Pause(e.nom.clone())))));
    }
    v.push(ligne_espace(Res::new(Ico::Tuer, tr!("Fermer les fenêtres de « {n} »", n = e.nom), tr!("poliment : chaque appli peut demander d'enregistrer"), Action::Espace(CmdEspace::Fermer(e.nom.clone())))));
    v
}

/// `espace`, `ouvrir x`, `fermer x`, `espace jeu`, `espace travail`, `espace importer <fichier>`.
fn espaces(mot: &str, reste: &str, cx: &Ctx) -> Vec<Res> {
    let q = reste.trim();
    let trouve = |q: &str| -> Vec<&Espace> {
        let mut v: Vec<(i32, &Espace)> = cx.espaces.iter().filter_map(|e| if q.is_empty() { Some((0, e)) } else { socle::fuzzy::score(&e.nom, q).map(|s| (s, e)) }).collect();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        v.into_iter().map(|x| x.1).collect()
    };
    match mot {
        "ouvrir" | "open" => {
            if q.is_empty() { vec![] } else { trouve(q).into_iter().map(|e| ligne_ouvrir(e, cx)).collect() }
        }
        "fermer" | "close" => {
            let bas = q.to_lowercase();
            let (nom, fen) = ["fenetres", "fenêtres", "windows"].iter().find_map(|s| bas.strip_suffix(s).map(|n| (&q[..n.len()], true))).unwrap_or((q, false));
            if nom.trim().is_empty() { vec![] } else { trouve(nom.trim()).into_iter().flat_map(|e| ligne_fermer(e, cx, fen)).collect() }
        }
        _ => {
            let (premier, suite) = q.split_once(' ').map_or((q, ""), |(a, b)| (a, b.trim()));
            let suite_nom = || Some(suite.to_string()).filter(|s| !s.is_empty());
            let jeu = |nom: Option<String>| ligne_espace(Res::new(Ico::Jeu, tr!("Basculer vers le jeu"), tr!("pause du projet, mode jeu, scène, Ultimate"), Action::Espace(CmdEspace::Jeu(nom))).confirmer());
            let travail = |nom: Option<String>| ligne_espace(Res::new(Ico::Terminal, tr!("Revenir au travail"), tr!("défait le mode jeu et la scène, range l'espace"), Action::Espace(CmdEspace::Travail(nom))));
            let nouveau = || ligne_espace(Res::new(Ico::Fichier, tr!("Enregistrer ce qui est ouvert"), tr!("fenêtres, adresses web, serveur de dev"), Action::Espace(CmdEspace::Nouveau(None))).cle("espace:nouveau"));
            match socle::fuzzy::fold(premier).as_str() {
                "jeu" | "game" | "play" => vec![jeu(suite_nom())],
                "travail" | "work" => vec![travail(suite_nom())],
                "importer" | "import" if !suite.is_empty() => vec![ligne_espace(Res::new(Ico::Fichier, tr!("Importer des espaces"), tr!("rien ne s'exécute sans ton accord"), Action::Espace(CmdEspace::Importer(suite.trim_matches('"').to_string()))))],
                "nouveau" | "new" | "enregistrer" | "save" => vec![nouveau()],
                _ if q.is_empty() => {
                    let mut v = vec![nouveau()];
                    v.extend(cx.espaces.iter().take(8).map(|e| ligne_ouvrir(e, cx)));
                    if cx.apps.ultimate.is_some() || cx.apps.control_scene || cx.apps.vigie.is_some() {
                        v.push(jeu(None));
                        v.push(travail(None));
                    }
                    v
                }
                _ => {
                    let mut v: Vec<Res> = trouve(q).into_iter().map(|e| ligne_ouvrir(e, cx)).collect();
                    if v.is_empty() {
                        v.push(nouveau());
                    }
                    v
                }
            }
        }
    }
}

/// `micro off`, `micro on` : sourdine par Control.
fn micro(reste: &str, cx: &Ctx) -> Vec<Res> {
    let (Some(exe), true) = (&cx.apps.control, cx.apps.control_micro) else { return vec![] };
    let e = exe.to_string_lossy().into_owned();
    let q = socle::fuzzy::fold(reste.trim());
    let choix: [(&str, &str, &str); 3] = [
        (tr!("Couper le micro"), "couper", "off mute couper coupe muet"),
        (tr!("Rouvrir le micro"), "activer", "on unmute activer active rouvrir"),
        (tr!("Basculer le micro"), "basculer", "toggle basculer"),
    ];
    choix
        .into_iter()
        .filter(|(_, _, mots)| q.is_empty() || mots.split(' ').any(|m| m.starts_with(&q)))
        .map(|(titre, arg, _)| {
            let mut r = Res::new(Ico::Son, titre, tr!("Control · sourdine"), Action::Sortie { exe: e.clone(), args: vec!["--micro".into(), arg.into()] }).cle(format!("micro:{arg}"));
            r.section = Some(tr!("Son").into());
            r
        })
        .collect()
}

/// `vol 30`, `vol +5`, `vol discord 30` : par Control s'il est là (sinon le volume général, en direct).
fn volume(reste: &str, cx: &Ctx) -> Vec<Res> {
    let mots: Vec<&str> = reste.split_whitespace().collect();
    let Some(val) = mots.last().map(|m| m.trim_end_matches('%')) else { return vec![] };
    let Ok(n) = val.parse::<f32>() else { return vec![] };
    let relatif = val.starts_with(['+', '-']);
    let nombre = if relatif { format!("{:+}", n as i32) } else { format!("{}", n.clamp(0.0, 100.0) as i32) };
    let titre = if relatif { tr!("Volume {d} %", d = nombre) } else { tr!("Volume à {n} %", n = nombre) };
    match &cx.apps.control {
        Some(exe) if cx.apps.control_son && mots.len() <= 2 => {
            let (cible, titre) = if mots.len() == 2 { (mots[0].to_string(), format!("{} · {}", mots[0], titre)) } else { ("general".to_string(), titre) };
            let args = vec!["--volume".into(), cible, nombre];
            vec![Res::new(Ico::Son, titre, tr!("Son"), Action::Sortie { exe: exe.to_string_lossy().into_owned(), args })]
        }
        _ if mots.len() == 1 && !relatif => vec![Res::new(Ico::Son, titre, tr!("Son"), Action::Sys(Sys::Volume(n.clamp(0.0, 100.0) / 100.0)))],
        _ => vec![],
    }
}

/// `convertir <fichier> en <format>` (Viewer) : le fichier vient de l'index de Files ou du presse-papiers.
fn convertir(reste: &str, cx: &Ctx, reqs: &mut Vec<Req>) -> Vec<Res> {
    let (Some(viewer), true) = (&cx.apps.viewer, cx.apps.viewer_convert) else { return vec![] };
    let section = tr!("Convertir").to_string();
    let infos = |titre: String| {
        let mut r = Res::new(Ico::Fichier, titre, "", Action::Rien);
        r.section = Some(section.clone());
        vec![r]
    };
    // « <fichier> en <format> » : on coupe au dernier séparateur.
    let bas = format!(" {}", reste.to_ascii_lowercase());
    let coupe = [" en ", " to ", " vers ", " -> ", " → "].iter().filter_map(|s| bas.rfind(s).map(|i| (i, s.len()))).max_by_key(|x| x.0);
    let (gauche, fmt) = match coupe {
        Some((i, n)) => (format!(" {reste}")[..i].trim().to_string(), format!(" {reste}")[i + n..].trim().to_lowercase()),
        None => (reste.trim().to_string(), String::new()),
    };
    // 1. le fichier
    let dans_presse_papiers = gauche.is_empty() || matches!(socle::fuzzy::fold(&gauche).as_str(), "presse-papiers" | "clipboard" | "clip");
    let chemin: PathBuf = if dans_presse_papiers {
        let v = asyncs(cx, &Req::PressePapiers, reqs);
        match v.first().and_then(|r| r.cle.clone()) {
            Some(p) => PathBuf::from(p),
            None if v.is_empty() && !reqs.is_empty() => return infos(tr!("Convertir : lecture du presse-papiers…").into()),
            None => return infos(tr!("Convertir : aucun fichier dans le presse-papiers").into()),
        }
    } else if std::path::Path::new(&gauche).is_absolute() && !gauche.starts_with("\\\\") && std::path::Path::new(&gauche).is_file() {
        PathBuf::from(&gauche)
    } else {
        let v = asyncs(cx, &Req::Fichiers(gauche.clone()), reqs);
        match v.iter().find(|r| r.ico == Ico::Fichier).and_then(|r| r.cle.clone()) {
            Some(p) => PathBuf::from(p),
            None if v.is_empty() && !reqs.is_empty() => return infos(tr!("Convertir : je cherche le fichier…").into()),
            None => return infos(tr!("Convertir : aucun fichier « {f} »", f = gauche)),
        }
    };
    // 2. les formats que Viewer propose pour son extension
    let ext = chemin.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext.is_empty() {
        return infos(tr!("Convertir : « {f} » n'a pas d'extension", f = chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
    }
    let formats = asyncs(cx, &Req::Formats(ext.clone()), reqs);
    if formats.is_empty() {
        return infos(if reqs.is_empty() { tr!("Convertir : aucune conversion possible pour .{e}", e = ext) } else { tr!("Convertir : formats possibles…").into() });
    }
    let nom = chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let e = viewer.to_string_lossy().into_owned();
    let mut v: Vec<(i32, Res)> = formats
        .into_iter()
        .filter(|t| t.cle.as_deref() != Some(ext.as_str())) // jamais sur le fichier d'origine
        .filter_map(|t| {
            let f = t.cle.clone().unwrap_or_default();
            let s = if fmt.is_empty() { Some(0) } else if f == fmt { Some(1000) } else { socle::fuzzy::score(&f, &fmt).max(socle::fuzzy::score(&t.titre, &fmt)) }?;
            let mut r = Res::new(Ico::Fichier, tr!("Convertir en {f}", f = t.titre), format!("{nom} · {}", t.sous), Action::Sortie { exe: e.clone(), args: vec!["--convert".into(), f.clone(), chemin.to_string_lossy().into_owned()] }).cle(format!("conv:{f}"));
            r.section = Some(section.clone());
            Some((s, r))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|x| x.1).collect()
}

/// Un exemple par appli installée : les mots clairs s'apprennent seuls. `max` lignes, en partant de `rot`.
fn aide(cx: &Ctx, max: usize, rot: u64) -> Vec<Res> {
    let a = cx.apps;
    let mut v: Vec<(Ico, String, String)> = vec![];
    if a.memoire_cherche {
        v.push((Ico::Memoire, tr!("clip mot de passe wifi").into(), tr!("Clip · cherche dans ce que tu as copié").into()));
    }
    if a.taches_cli {
        v.push((Ico::Tache, tr!("+ acheter du lait demain").into(), tr!("Tasks · ajoute une tâche").into()));
    }
    if cx.items.iter().any(|i| i.genre == Genre::Jeu) {
        v.push((Ico::Jeu, tr!("jouer elden").into(), if a.ultimate_play { tr!("Ultimate · lance le jeu, mode jeu compris") } else { tr!("Lance un jeu") }.into()));
    }
    if a.ultimate_pick {
        v.push((Ico::Jeu, tr!("à quoi je joue ?").into(), tr!("Ultimate · choisit un jeu pour toi").into()));
    }
    if a.control_scene || a.penombre_cli {
        v.push((Ico::Commande, tr!("mode nuit").into(), tr!("Control · une scène ou un niveau d'écran").into()));
    }
    if a.control_micro {
        v.push((Ico::Son, tr!("micro off").into(), tr!("Control · coupe le micro").into()));
    }
    if a.viewer_convert {
        v.push((Ico::Fichier, tr!("convertir video.mov en mp4").into(), tr!("Viewer · convertit un fichier de Files ou du presse-papiers").into()));
    }
    if a.vigie_dev {
        v.push((Ico::Tuer, tr!("k :3000").into(), tr!("Lookout · coupe un serveur de dev").into()));
    }
    if a.bilan_resume {
        v.push((Ico::Jauge, tr!("recap").into(), tr!("Recap · ta semaine en une ligne").into()));
    }
    if let Some(p) = cx.projets.first().and_then(|p| p.file_name()) {
        v.push((Ico::Code, tr!("projet {p}", p = p.to_string_lossy().to_lowercase()), tr!("Ouvre le projet dans l'éditeur").into()));
    }
    let n = v.len();
    (0..n.min(max))
        .map(|k| {
            let (ico, ex, sous) = v[(k + rot as usize) % n].clone();
            let mut r = Res::new(ico, ex.clone(), sous, Action::Remplir(ex));
            r.section = Some(tr!("Essaie").into());
            r
        })
        .collect()
}

/// `;nom` : les snippets de Clip, puis ceux de Launcher. Un snippet de Clip à champs : « ;nom » le
/// choisit, puis `;nom valeur | valeur` remplit ses champs dans l'ordre.
fn snippets(n: &str, cx: &Ctx) -> Vec<Res> {
    let mut v: Vec<(i32, Res)> = vec![];
    if let Some(exe) = cx.apps.memoire.as_ref().filter(|_| cx.apps.memoire_snippets) {
        let e = exe.to_string_lossy().into_owned();
        if let Some((nom, valeurs)) = n.split_once(' ')
            && let Some(s) = cx.snippets_clip.iter().find(|s| !s.champs.is_empty() && s.nom.to_lowercase() == nom.to_lowercase())
        {
            return vec![snippet_champs(&e, s, valeurs)];
        }
        for s in cx.snippets_clip {
            let Some(sc) = (if n.is_empty() { Some(0) } else { socle::fuzzy::score(&s.nom, n) }) else { continue };
            let (action, sous) = if s.champs.is_empty() {
                (Action::Sortie { exe: e.clone(), args: vec!["--snippet".into(), s.nom.clone()] }, tr!("Clip · Entrée copie").to_string())
            } else {
                (Action::Remplir(format!(";{} ", s.nom)), tr!("Clip · champs : {c}", c = s.champs.join(", ")))
            };
            v.push((sc, Res::new(Ico::Copier, format!(";{}", s.nom), sous, action).cle(format!("snipclip:{}", s.nom))));
        }
    }
    for (k, t) in cx.snippets {
        let Some(s) = (if n.is_empty() { Some(0) } else { socle::fuzzy::score(k, n) }) else { continue };
        let apercu: String = t.chars().take(60).collect::<String>().replace('\n', " ⏎ ");
        v.push((s, Res::new(Ico::Copier, format!(";{k}"), apercu, Action::Copier(t.clone())).cle(format!("snip:{k}"))));
    }
    if v.is_empty() {
        return vec![Res::new(Ico::Copier, tr!("Aucun snippet"), tr!("Ajoute-les dans « snippets » des paramètres"), Action::Sys(Sys::Reglages))];
    }
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|x| x.1).collect()
}

/// Le snippet de Clip dont on remplit les champs dans la barre : valeurs séparées par `|`, dans l'ordre.
fn snippet_champs(exe: &str, s: &SnippetClip, valeurs: &str) -> Res {
    let vals: Vec<&str> = valeurs.split('|').map(str::trim).collect();
    let mut args = vec!["--snippet".to_string(), s.nom.clone()];
    let mut infos = vec![];
    for (i, c) in s.champs.iter().enumerate() {
        match vals.get(i).filter(|x| !x.is_empty()) {
            Some(x) => {
                args.extend(["--champ".to_string(), format!("{c}={x}")]);
                infos.push(format!("{c} : {x}"));
            }
            None => infos.push(format!("{c} : …")),
        }
    }
    let sous = format!("{} · {}", infos.join(" · "), tr!("« | » entre les champs"));
    Res::new(Ico::Copier, tr!("Copier « {nom} »", nom = s.nom), sous, Action::Sortie { exe: exe.into(), args })
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "'"))
}

fn port(p: u16) -> Vec<Res> {
    let l = crate::sysw::listeners(p);
    if l.is_empty() {
        return vec![Res::new(Ico::Web, tr!("Rien n'écoute sur le port {p}", p = p), "", Action::Rien)];
    }
    let mut v = vec![web(&tr!("Ouvrir http://localhost:{p}", p = p), tr!("Navigateur"), format!("http://localhost:{p}"))];
    for x in l {
        let Some(exe) = x.exe else {
            v.push(Res::new(Ico::Tuer, format!("{} (pid {})", x.name, x.pid), tr!("Processus protégé : impossible à tuer d'ici"), Action::Rien));
            continue;
        };
        v.push(Res::new(Ico::Tuer, tr!("Tuer {nom} (pid {pid})", nom = x.name, pid = x.pid), exe.to_string_lossy(), Action::Tuer { pid: x.pid, exe: exe.to_string_lossy().into_owned() }).confirmer());
    }
    v
}

/// `k <nom|:port>` : serveurs de dev vus par Vigie (si elle sait), sinon le port en direct.
fn tuer(reste: &str, cx: &Ctx, reqs: &mut Vec<Req>) -> Vec<Res> {
    let port_q = reste.strip_prefix(':').and_then(|p| p.parse::<u16>().ok());
    if cx.apps.vigie_dev {
        let v = asyncs(cx, &Req::VigieDev, reqs);
        if v.is_empty() && !reqs.is_empty() {
            return vec![Res::new(Ico::Tuer, tr!("Lookout : lecture des serveurs…"), "", Action::Rien)];
        }
        let f: Vec<Res> = v
            .into_iter()
            .filter(|r| match port_q {
                Some(p) => r.sous.split(|c: char| !c.is_ascii_digit()).any(|x| x == p.to_string()),
                None => reste.is_empty() || socle::fuzzy::score(&format!("{} {}", r.titre, r.sous), reste).is_some(),
            })
            .collect();
        if !f.is_empty() {
            return f;
        }
    }
    match port_q {
        Some(p) => port(p).into_iter().filter(|r| matches!(r.action, Action::Tuer { .. })).collect(),
        None => vec![Res::new(Ico::Tuer, tr!("Aucun serveur de dev trouvé"), if cx.apps.vigie_dev { tr!("d'après Lookout") } else { tr!("Lookout absent : tape « k :port »") }, Action::Rien)],
    }
}

/// `t` : Ma journée ; `t <texte>` : ajouter (avec l'aperçu de ce que Tâches comprend) et chercher.
fn taches(reste: &str, cx: &Ctx, reqs: &mut Vec<Req>) -> Vec<Res> {
    let Some(exe) = &cx.apps.taches else { return vec![] };
    let e = exe.to_string_lossy().into_owned();
    let mut v = vec![];
    if !reste.is_empty() {
        let apercu = asyncs(cx, &Req::TachesComprendre(reste.to_string()), reqs);
        let (titre, sous) = match apercu.first() {
            Some(a) => (tr!("Ajouter : {t}", t = a.titre), a.sous.clone()),
            None => (tr!("Ajouter : {t}", t = reste), "…".to_string()),
        };
        let mut r = Res::new(Ico::Tache, titre, sous, Action::Sortie { exe: e.clone(), args: vec!["--ajouter".into(), reste.to_string()] });
        r.section = Some(tr!("Nouvelle tâche").into());
        r.alt = Some(Action::Ouvrir { cible: e.clone(), args: None, dossier: None });
        v.push(r);
    }
    let liste = asyncs(cx, &Req::TachesLister((!reste.is_empty()).then(|| reste.to_string())), reqs);
    if reste.is_empty() && liste.is_empty() && reqs.is_empty() {
        v.push(Res::new(Ico::Tache, tr!("Ma journée est vide"), tr!("Tape « t » puis ta tâche pour l'ajouter"), Action::Rien));
    }
    v.extend(liste);
    v
}

/// `n` : état et niveaux de Pénombre ; `n nuit`, `n 20` (%), `n +5`, `n urgence`.
fn penombre(reste: &str, cx: &Ctx, reqs: &mut Vec<Req>) -> Vec<Res> {
    let Some(exe) = &cx.apps.penombre else { return vec![] };
    let e = exe.to_string_lossy().into_owned();
    let cmd = |titre: String, sous: &str, args: &[&str]| {
        let mut r = Res::new(Ico::Jauge, titre, sous, Action::Sortie { exe: e.clone(), args: args.iter().map(|a| a.to_string()).collect() });
        r.alt = Some(Action::Ouvrir { cible: e.clone(), args: None, dossier: None });
        r.section = Some("Control".into());
        r
    };
    let q = reste.trim().to_lowercase();
    let mut v = vec![];
    if q.is_empty() {
        v.extend(asyncs(cx, &Req::PenombreEtat, reqs));
    }
    let nombre = q.trim_end_matches('%').trim();
    if !q.is_empty() && (nombre.parse::<u8>().is_ok() || (q.starts_with(['+', '-']) && q.parse::<i32>().is_ok())) {
        let titre = if q.starts_with(['+', '-']) { tr!("Luminosité {d}", d = q) } else { tr!("Luminosité {n} %", n = nombre) };
        v.push(cmd(titre, "Control", &["--niveau", if q.starts_with(['+', '-']) { &q } else { nombre }]));
        return v;
    }
    // (nom français, nom affiché, détail, arguments) : « n nuit » et « n night » marchent tous les deux.
    let choix: [(&str, &str, &str, &[&str]); 8] = [
        ("Jour", tr!("Jour"), tr!("Écran normal"), &["--niveau", "jour"]),
        ("Soir", tr!("Soir"), tr!("Chaud, rétroéclairage au minimum"), &["--niveau", "soir"]),
        ("Nuit", tr!("Nuit"), tr!("Sombre et rouge"), &["--niveau", "nuit"]),
        ("Grotte", tr!("Grotte"), tr!("Presque noir, zéro bleu"), &["--niveau", "grotte"]),
        ("Urgence", tr!("Urgence"), tr!("Tout remettre à la normale"), &["--urgence"]),
        ("Pause 1 min", tr!("Pause 1 min"), tr!("Couleurs normales une minute"), &["--pause"]),
        ("Encore 15 min", tr!("Encore 15 min"), tr!("Retarde la bascule automatique"), &["--report"]),
        ("Noir pur", tr!("Noir pur"), tr!("Éteint l'écran"), &["--noir"]),
    ];
    let mut s: Vec<(i32, Res)> = choix
        .iter()
        .filter_map(|(fr, t, sous, a)| {
            let sc = if q.is_empty() { Some(0) } else { socle::fuzzy::score(t, &q).max(socle::fuzzy::score(fr, &q)) }?;
            Some((sc, cmd(t.to_string(), sous, a)))
        })
        .collect();
    s.sort_by(|a, b| b.0.cmp(&a.0));
    v.extend(s.into_iter().map(|x| x.1));
    v
}

/// `d <projet> [t|gh]` : VS Code, terminal, GitHub.
fn dev(reste: &str, cx: &Ctx) -> Vec<Res> {
    let (nom, mode) = match reste.rsplit_once(' ') {
        Some((n, m)) if m == "t" || m == "gh" => (n.trim(), m),
        _ => (reste, ""),
    };
    let noms: Vec<String> = cx.projets.iter().map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect();
    let mut s: Vec<(i32, usize)> = noms.iter().enumerate().filter_map(|(i, n)| if nom.is_empty() { Some((cx.appris.bonus(&format!("dev:{n}")), i)) } else { socle::fuzzy::score(n, nom).map(|s| (s + cx.appris.bonus(&format!("dev:{n}")), i)) }).collect();
    s.sort_by(|a, b| b.0.cmp(&a.0));
    let mut v = vec![];
    let premier = s.first().map(|x| x.1);
    for (_, i) in s.into_iter().take(8) {
        let p = &cx.projets[i];
        let ps = p.to_string_lossy().into_owned();
        let n = &noms[i];
        let r = match mode {
            "t" => {
                let (cible, args) = match &cx.apps.wt {
                    Some(wt) => (wt.to_string_lossy().into_owned(), Some(format!("-d {}", quote(&ps)))),
                    None => ("powershell.exe".to_string(), None),
                };
                Res::new(Ico::Terminal, tr!("{n} : terminal", n = n), &ps, Action::Ouvrir { cible, args, dossier: Some(ps.clone()) })
            }
            "gh" => match crate::sources::github(p) {
                Some(u) => web(&tr!("{n} : GitHub", n = n), &u, u.clone()),
                None => Res::new(Ico::Git, tr!("{n} : pas de dépôt GitHub", n = n), tr!("remote « origin » absent"), Action::Rien),
            },
            _ => match &cx.apps.code {
                Some(code) => Res::new(Ico::Code, n.as_str(), &ps, Action::Ouvrir { cible: code.to_string_lossy().into_owned(), args: Some(quote(&ps)), dossier: None }),
                None => Res::new(Ico::Dossier, n.as_str(), &ps, Action::Ouvrir { cible: ps.clone(), args: None, dossier: None }),
            },
        };
        let mut r = r.cle(format!("dev:{n}"));
        r.alt = Some(Action::Ouvrir { cible: ps, args: None, dossier: None });
        v.push(r);
    }
    // Un projet nommé : ses actions dessous (terminal, éditeur, dossier, GitHub).
    if mode.is_empty() && !nom.is_empty() && let Some(i) = premier {
        let p = &cx.projets[i];
        let ps = p.to_string_lossy().into_owned();
        let n = &noms[i];
        let sec = format!("{} · {n}", tr!("Actions"));
        let (cible, args) = match &cx.apps.wt {
            Some(wt) => (wt.to_string_lossy().into_owned(), Some(format!("-d {}", quote(&ps)))),
            None => ("powershell.exe".to_string(), None),
        };
        let mut a = vec![Res::new(Ico::Terminal, tr!("Ouvrir dans le terminal"), if cx.apps.wt.is_some() { "Windows Terminal" } else { "PowerShell" }, Action::Ouvrir { cible, args, dossier: Some(ps.clone()) })];
        if let Some(code) = &cx.apps.code {
            a.push(Res::new(Ico::Code, tr!("Ouvrir dans l'éditeur"), "VS Code", Action::Ouvrir { cible: code.to_string_lossy().into_owned(), args: Some(quote(&ps)), dossier: None }));
        }
        a.push(Res::new(Ico::Dossier, tr!("Ouvrir le dossier"), ps.clone(), Action::Ouvrir { cible: ps.clone(), args: None, dossier: None }));
        match cx.espaces.iter().find(|e| e.projet.as_deref().is_some_and(|d| d.eq_ignore_ascii_case(&ps))) {
            Some(e) => a.push(ligne_ouvrir(e, cx)),
            None => a.push(Res::new(Ico::Fichier, tr!("Enregistrer un espace pour ce projet"), tr!("fenêtres, adresses web, serveur de dev"), Action::Espace(CmdEspace::Nouveau(Some(ps.clone()))))),
        }
        if let Some(u) = crate::sources::github(p) {
            a.push(Res::new(Ico::Web, tr!("Voir sur GitHub"), u.trim_start_matches("https://").to_string(), Action::Ouvrir { cible: u, args: None, dossier: None }));
        }
        for mut r in a {
            r.section = Some(sec.clone());
            v.push(r.cle(format!("dev:{n}")));
        }
    }
    if v.is_empty() {
        v.push(Res::new(Ico::Code, tr!("Aucun projet « {nom} »", nom = nom), crate::sources::racine_dev().to_string_lossy(), Action::Rien));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Monde {
        items: Vec<Item>,
        index: socle::fuzzy::Index,
        appris: Appris,
        taux: calc::Rates,
        snippets: BTreeMap<String, String>,
        snippets_clip: Vec<SnippetClip>,
        espaces: Vec<Espace>,
        projets: Vec<PathBuf>,
        apps: Apps,
        asyncs: HashMap<Req, Vec<Res>>,
    }

    fn monde() -> Monde {
        let items = vec![
            Item { genre: Genre::App, nom: "Google Chrome".into(), cible: "C:\\x\\Chrome.lnk".into(), detail: "App".into(), img: None, id: None },
            Item { genre: Genre::App, nom: "Calculatrice".into(), cible: "C:\\x\\Calc.lnk".into(), detail: "App".into(), img: None, id: None },
            Item { genre: Genre::Jeu, nom: "Hades".into(), cible: "steam://rungameid/1145360".into(), detail: "Jeu".into(), img: None, id: None },
            Item { genre: Genre::Maison, nom: "Explorateur".into(), cible: "C:\\Dev\\explorateur\\dist\\Explorateur.exe".into(), detail: "App maison".into(), img: None, id: None },
        ];
        let index = socle::fuzzy::Index::from_iter(items.iter().map(|i| i.nom.as_str()));
        let mut snippets = BTreeMap::new();
        snippets.insert("mail".to_string(), "moi@exemple.fr".to_string());
        Monde { items, index, appris: Appris::default(), taux: calc::Rates::default(), snippets, snippets_clip: vec![], espaces: vec![], projets: vec![PathBuf::from("C:\\Dev\\lanceur"), PathBuf::from("C:\\Dev\\vigie")], apps: Apps::default(), asyncs: HashMap::new() }
    }

    fn cx<'a>(m: &'a Monde, derniere: Option<&'a Res>) -> Ctx<'a> {
        Ctx { items: &m.items, index: &m.index, appris: &m.appris, taux: &m.taux, snippets: &m.snippets, snippets_clip: &m.snippets_clip, espaces: &m.espaces, projets: &m.projets, apps: &m.apps, sel: None, derniere, asyncs: &m.asyncs }
    }

    #[test]
    fn deux_lettres_trouvent_l_app() {
        let m = monde();
        let (r, reqs) = requete("ch", &cx(&m, None));
        assert_eq!(r[0].titre, "Google Chrome");
        assert_eq!(reqs, vec![Req::Fichiers("ch".into())]);
    }

    #[test]
    fn apprentissage_et_requete_exacte() {
        let mut m = monde();
        m.appris.noter("ca", "C:\\x\\Calc.lnk");
        let (r, _) = requete("ca", &cx(&m, None));
        assert_eq!(r[0].titre, "Calculatrice");
        assert!(m.appris.bonus("C:\\x\\Calc.lnk") > 0);
    }

    #[test]
    fn mauvais_clavier() {
        let m = monde();
        // « hqdes » : Hades tapé en QWERTY sur un clavier AZERTY.
        let (r, _) = requete("hqdes", &cx(&m, None));
        assert!(r.iter().any(|x| x.titre == "Hades"));
    }

    #[test]
    fn prefixes() {
        let m = monde();
        let c = cx(&m, None);
        let (r, _) = requete("g rust egui", &c);
        assert_eq!(r[0].action, Action::Ouvrir { cible: "https://www.google.com/search?q=rust+egui".into(), args: None, dossier: None });
        let (r, _) = requete("p had", &c);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].titre, "Hades");
        let (r, _) = requete(";ma", &c);
        assert_eq!(r[0].action, Action::Copier("moi@exemple.fr".into()));
        let (r, _) = requete("d lanc", &c);
        assert!(r[0].titre.starts_with("lanceur"));
        let (r, _) = requete("d vig t", &c);
        assert!(r[0].titre.starts_with("vigie : terminal"));
    }

    #[test]
    fn apps_absentes_masquees() {
        let m = monde();
        let c = cx(&m, None);
        // Sans Tube, « y » n'est pas une commande : recherche normale.
        let (r, _) = requete("y hades", &c);
        assert!(r.iter().all(|x| !x.titre.starts_with("Tube")));
        let (r, reqs) = requete("v mot", &c);
        assert!(r.iter().all(|x| x.ico != Ico::Memoire) && !reqs.contains(&Req::Memoire("mot".into())));
        let (r, _) = requete("mode jeu", &c);
        assert!(r.iter().all(|x| x.titre != "Mode jeu"));
    }

    #[test]
    fn tube_present() {
        let mut m = monde();
        m.apps.tube = Some(PathBuf::from("C:\\Dev\\tube\\dist\\Tube.exe"));
        let (r, _) = requete("y lofi \"girl\"", &cx(&m, None));
        assert_eq!(r[0].action, Action::Ouvrir { cible: "C:\\Dev\\tube\\dist\\Tube.exe".into(), args: Some("\"lofi 'girl'\"".into()), dossier: None });
    }

    #[test]
    fn repeter_et_calcul() {
        let m = monde();
        let d = Res::new(Ico::App, "Hades", "Jeu", Action::Ouvrir { cible: "steam://rungameid/1145360".into(), args: None, dossier: None });
        let (r, _) = requete("!", &cx(&m, Some(&d)));
        assert_eq!(r[0].titre, "Hades");
        let (r, _) = requete("2+3*4", &cx(&m, None));
        assert_eq!(r[0].action, Action::Copier("14".into()));
    }

    #[test]
    fn derniere_action_garde_sa_confirmation() {
        let m = monde();
        let veille = Res::new(Ico::Commande, "Veille", "Windows", Action::Sys(Sys::Veille)).confirmer();
        let (r, _) = requete("", &cx(&m, Some(&veille)));
        assert!(r[0].confirmer, "Alt+Espace puis Entrée ne doit pas mettre en veille");
        // Rechoisie puis réaffichée : le sous-titre ne s'allonge pas.
        let (r2, _) = requete("", &cx(&m, Some(&r[0])));
        assert_eq!(r2[0].sous, r[0].sous);
    }

    #[test]
    fn selection_json() {
        let m = monde();
        let mut c = cx(&m, None);
        c.sel = Some("{\"a\":1}");
        let (r, _) = requete("", &c);
        assert!(r.iter().any(|x| x.titre.starts_with("JSON : formater")));
        assert!(r.iter().any(|x| x.titre == "Traduire en français"));
    }

    #[test]
    fn taches_ajout_et_liste() {
        let mut m = monde();
        let c = cx(&m, None);
        // Sans le marqueur : « t » n'est pas un préfixe.
        let (r, _) = requete("t beurre", &c);
        assert!(r.iter().all(|x| x.ico != Ico::Tache));
        m.apps.taches = Some(PathBuf::from("C:\\Dev\\taches\\dist\\Taches.exe"));
        m.apps.taches_cli = true;
        let (r, reqs) = requete("t beurre demain 18h #courses !", &cx(&m, None));
        assert_eq!(r[0].action, Action::Sortie { exe: "C:\\Dev\\taches\\dist\\Taches.exe".into(), args: vec!["--ajouter".into(), "beurre demain 18h #courses !".into()] });
        assert!(reqs.contains(&Req::TachesComprendre("beurre demain 18h #courses !".into())));
        m.asyncs.insert(Req::TachesComprendre("beurre".into()), vec![Res::new(Ico::Tache, "beurre", "courses · demain 18:00 · ★", Action::Rien)]);
        let (r, _) = requete("t beurre", &cx(&m, None));
        assert_eq!(r[0].titre, "Ajouter : beurre");
        assert_eq!(r[0].sous, "courses · demain 18:00 · ★");
        let (_, reqs) = requete("t", &cx(&m, None));
        assert_eq!(reqs, vec![Req::TachesLister(None)]);
    }

    #[test]
    fn penombre() {
        let mut m = monde();
        let (r, _) = requete("n nuit", &cx(&m, None));
        assert!(r.iter().all(|x| x.section.as_deref() != Some("Control")));
        m.apps.penombre = Some(PathBuf::from("C:\\Dev\\penombre\\dist\\Penombre.exe"));
        m.apps.penombre_cli = true;
        let sortie = |a: &[&str]| Action::Sortie { exe: "C:\\Dev\\penombre\\dist\\Penombre.exe".into(), args: a.iter().map(|x| x.to_string()).collect() };
        let (r, _) = requete("n nuit", &cx(&m, None));
        assert_eq!(r[0].action, sortie(&["--niveau", "nuit"]));
        let (r, _) = requete("n 20", &cx(&m, None));
        assert_eq!((r[0].titre.as_str(), &r[0].action), ("Luminosité 20 %", &sortie(&["--niveau", "20"])));
        let (r, _) = requete("n +5", &cx(&m, None));
        assert_eq!(r[0].action, sortie(&["--niveau", "+5"]));
        let (r, _) = requete("n urgence", &cx(&m, None));
        assert_eq!(r[0].action, sortie(&["--urgence"]));
        let (r, reqs) = requete("n", &cx(&m, None));
        assert_eq!(reqs, vec![Req::PenombreEtat]);
        assert_eq!(r.len(), 8);
    }

    #[test]
    fn port_vide() {
        // Port très probablement libre : la requête ne doit rien proposer à tuer.
        let m = monde();
        let (r, _) = requete(":1", &cx(&m, None));
        assert!(r.iter().all(|x| !matches!(x.action, Action::Tuer { .. })));
    }

    // ---- Launcher, porte d'entrée de la suite : mots clairs, jeux, Control, Viewer (jamais exécutés ici)

    fn sortie(exe: &str, a: &[&str]) -> Action {
        Action::Sortie { exe: exe.into(), args: a.iter().map(|x| x.to_string()).collect() }
    }

    fn monde_suite() -> Monde {
        let mut m = monde();
        m.items.push(Item { genre: Genre::App, nom: "Clip Studio".into(), cible: "C:\\x\\ClipStudio.lnk".into(), detail: "App".into(), img: None, id: None });
        m.items[2].id = Some("42".into());
        m.index = socle::fuzzy::Index::from_iter(m.items.iter().map(|i| i.nom.as_str()));
        m.apps.memoire = Some("C:\\s\\Clip.exe".into());
        m.apps.memoire_cherche = true;
        m.apps.taches = Some("C:\\s\\Tasks.exe".into());
        m.apps.taches_cli = true;
        m.apps.control = Some("C:\\s\\Control.exe".into());
        (m.apps.control_scene, m.apps.control_micro, m.apps.control_son, m.apps.penombre_cli) = (true, true, true, true);
        m.apps.penombre = m.apps.control.clone();
        m.apps.viewer = Some("C:\\s\\Viewer.exe".into());
        m.apps.viewer_convert = true;
        m
    }

    #[test]
    fn mots_clairs_comme_les_lettres_sans_rien_cacher() {
        let m = monde_suite();
        let c = cx(&m, None);
        let (r, reqs) = requete("clip mot de passe wifi", &c);
        assert!(reqs.contains(&Req::Memoire("mot de passe wifi".into())));
        assert_eq!(r[0].titre, "Clip : recherche…");
        // Une appli nommée « Clip Studio » reste trouvable : le mot clé ne cache rien.
        let (r, _) = requete("clip studio", &c);
        assert!(r.iter().any(|x| x.titre == "Clip Studio"));
        let (r, _) = requete("+ acheter du lait demain", &c);
        assert_eq!(r[0].action, sortie("C:\\s\\Tasks.exe", &["--ajouter", "acheter du lait demain"]));
        let (r, _) = requete("+acheter du lait", &c);
        assert_eq!(r[0].action, sortie("C:\\s\\Tasks.exe", &["--ajouter", "acheter du lait"]));
        let (r, _) = requete("task acheter du lait", &c);
        assert_eq!(r[0].action, sortie("C:\\s\\Tasks.exe", &["--ajouter", "acheter du lait"]));
        // « +5 » reste un calcul.
        let (r, _) = requete("2 +5", &c);
        assert_eq!(r[0].action, Action::Copier("7".into()));
        // Appli absente : le mot n'existe pas.
        let m = monde();
        let (r, reqs) = requete("clip wifi", &cx(&m, None));
        assert!(reqs.iter().all(|x| !matches!(x, Req::Memoire(_))) && r.iter().all(|x| x.ico != Ico::Memoire));
    }

    #[test]
    fn jouer_passe_par_ultimate_si_il_sait() {
        let mut m = monde_suite();
        let (r, _) = requete("jouer had", &cx(&m, None));
        assert_eq!(r[0].titre, "Hades");
        assert!(matches!(r[0].action, Action::Ouvrir { .. }), "sans Ultimate récent : comme avant");
        m.apps.ultimate = Some("C:\\u\\Ultimate.exe".into());
        m.apps.ultimate_play = true;
        m.apps.ultimate_pick = true;
        for q in ["jouer had", "play had", "p had"] {
            let (r, _) = requete(q, &cx(&m, None));
            assert_eq!(r[0].action, Action::Lancer { exe: "C:\\u\\Ultimate.exe".into(), args: vec!["--play".into(), "42".into()] }, "{q}");
        }
        let (r, _) = requete("a quoi je joue", &cx(&m, None));
        assert_eq!(r[0].action, Action::Lancer { exe: "C:\\u\\Ultimate.exe".into(), args: vec!["--pick".into()] });
        let (r, _) = requete("what should i play", &cx(&m, None));
        assert_eq!(r[0].action, Action::Lancer { exe: "C:\\u\\Ultimate.exe".into(), args: vec!["--pick".into()] });
    }

    #[test]
    fn scenes_micro_et_volume_par_control() {
        let m = monde_suite();
        let c = cx(&m, None);
        let ctl = "C:\\s\\Control.exe";
        let (r, _) = requete("mode film", &c);
        assert_eq!(r[0].action, sortie(ctl, &["--scene", "film"]));
        let (r, _) = requete("scene game", &c);
        assert_eq!(r[0].action, sortie(ctl, &["--scene", "jeu"]));
        let (r, _) = requete("mode nuit", &c);
        assert_eq!(r[0].action, sortie(ctl, &["--niveau", "nuit"]));
        let (r, _) = requete("micro off", &c);
        assert_eq!(r[0].action, sortie(ctl, &["--micro", "couper"]));
        let (r, _) = requete("mic on", &c);
        assert_eq!(r[0].action, sortie(ctl, &["--micro", "activer"]));
        let (r, _) = requete("vol 30", &c);
        assert_eq!(r[0].action, sortie(ctl, &["--volume", "general", "30"]));
        let (r, _) = requete("vol +5", &c);
        assert_eq!(r[0].action, sortie(ctl, &["--volume", "general", "+5"]));
        let (r, _) = requete("vol discord 40%", &c);
        assert_eq!(r[0].action, sortie(ctl, &["--volume", "discord", "40"]));
        // Sans Control : le volume général reste direct, pas de scène, pas de micro.
        let m = monde();
        let (r, _) = requete("vol 30", &cx(&m, None));
        assert_eq!(r[0].action, Action::Sys(Sys::Volume(0.3)));
        let (r, _) = requete("mode film", &cx(&m, None));
        assert!(r.iter().all(|x| !matches!(x.action, Action::Sortie { .. })));
        let (r, _) = requete("micro off", &cx(&m, None));
        assert!(r.iter().all(|x| x.ico != Ico::Son));
    }

    #[test]
    fn convertir_un_fichier_de_files_ou_du_presse_papiers() {
        let mut m = monde_suite();
        let vw = "C:\\s\\Viewer.exe";
        let fichier = |n: &str, p: &str| Res::new(Ico::Fichier, n, "", Action::Ouvrir { cible: p.into(), args: None, dossier: None }).cle(p);
        let format = |e: &str, l: &str| Res::new(Ico::Fichier, l, "détail", Action::Rien).cle(e);
        let (r, reqs) = requete("convertir video.mov en mp4", &cx(&m, None));
        assert_eq!(reqs, vec![Req::Fichiers("video.mov".into())], "d'abord le fichier ; Viewer n'est lancé qu'ensuite");
        assert_eq!(r[0].action, Action::Rien);
        m.asyncs.insert(Req::Fichiers("video.mov".into()), vec![fichier("video.mov", "C:\\v\\video.mov")]);
        let (_, reqs) = requete("convertir video.mov en mp4", &cx(&m, None));
        assert_eq!(reqs, vec![Req::Formats("mov".into())]);
        m.asyncs.insert(Req::Formats("mov".into()), vec![format("mp4", "MP4"), format("mov", "MOV"), format("gif", "GIF")]);
        let (r, reqs) = requete("convertir video.mov en mp4", &cx(&m, None));
        assert!(reqs.is_empty());
        assert_eq!(r[0].action, sortie(vw, &["--convert", "mp4", "C:\\v\\video.mov"]));
        let (r, _) = requete("convert video.mov to gif", &cx(&m, None));
        assert_eq!(r[0].action, sortie(vw, &["--convert", "gif", "C:\\v\\video.mov"]));
        // Sans format : toutes les conversions, jamais vers le format d'origine.
        let (r, _) = requete("convertir video.mov", &cx(&m, None));
        let cibles: Vec<_> = r.iter().filter_map(|x| if let Action::Sortie { args, .. } = &x.action { Some(args[1].clone()) } else { None }).collect();
        assert_eq!(cibles, vec!["mp4", "gif"]);
        // Presse-papiers.
        m.asyncs.insert(Req::PressePapiers, vec![fichier("photo.png", "C:\\p\\photo.png")]);
        m.asyncs.insert(Req::Formats("png".into()), vec![format("jpg", "JPG")]);
        let (r, _) = requete("convertir en jpg", &cx(&m, None));
        assert_eq!(r[0].action, sortie(vw, &["--convert", "jpg", "C:\\p\\photo.png"]));
        // Viewer trop ancien : rien.
        m.apps.viewer_convert = false;
        let (r, _) = requete("convertir video.mov en mp4", &cx(&m, None));
        assert!(r.iter().all(|x| !matches!(x.action, Action::Sortie { .. })));
    }

    #[test]
    fn aide_un_exemple_par_appli_installee() {
        let m = monde_suite();
        let (r, _) = requete("?", &cx(&m, None));
        let ex: Vec<&str> = r.iter().map(|x| x.titre.as_str()).collect();
        for attendu in ["clip mot de passe wifi", "+ acheter du lait demain", "jouer elden", "mode nuit", "micro off", "convertir video.mov en mp4", "projet lanceur"] {
            assert!(ex.contains(&attendu), "{attendu} manque dans {ex:?}");
        }
        assert!(r.iter().all(|x| matches!(x.action, Action::Remplir(_))));
        // Barre vide : trois astuces seulement.
        let (r, _) = requete("", &cx(&m, None));
        assert_eq!(r.iter().filter(|x| x.section.as_deref() == Some("Essaie")).count(), 3);
        // Aucune appli : seulement ce qui existe (un jeu, un projet).
        let m = monde();
        let (r, _) = requete("?", &cx(&m, None));
        assert!(r.iter().all(|x| !x.titre.contains("clip") && !x.titre.contains("convertir")));
    }

    #[test]
    fn snippets_de_clip_puis_ceux_de_launcher_avec_champs() {
        let mut m = monde_suite();
        m.apps.memoire_snippets = true;
        m.snippets.insert("signature".into(), "texte de Launcher".into());
        m.snippets_clip = vec![SnippetClip { nom: "signature".into(), champs: vec!["Nom".into(), "Lieu".into()] }, SnippetClip { nom: "mail".into(), champs: vec![] }];
        let clip = "C:\\s\\Clip.exe";
        // Même nom des deux côtés : Clip d'abord, rien n'est retiré.
        let (r, reqs) = requete(";sign", &cx(&m, None));
        assert!(reqs.is_empty(), "rien à lancer pendant la frappe");
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].action, Action::Remplir(";signature ".into()));
        assert_eq!(r[1].action, Action::Copier("texte de Launcher".into()));
        // Sans champ : copie directe par Clip.
        let (r, _) = requete(";mail", &cx(&m, None));
        assert_eq!(r[0].action, sortie(clip, &["--snippet", "mail"]));
        // Avec champs : valeurs séparées par « | », dans l'ordre, un argument par champ.
        let (r, _) = requete(";signature Léa | Lyon", &cx(&m, None));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].action, sortie(clip, &["--snippet", "signature", "--champ", "Nom=Léa", "--champ", "Lieu=Lyon"]));
        let (r, _) = requete(";SIGNATURE Léa", &cx(&m, None));
        assert_eq!(r[0].action, sortie(clip, &["--snippet", "signature", "--champ", "Nom=Léa"]));
        assert!(r[0].sous.contains("Lieu : …"));
        // Clip trop ancien : comme avant.
        m.apps.memoire_snippets = false;
        let (r, _) = requete(";sign", &cx(&m, None));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].action, Action::Copier("texte de Launcher".into()));
    }

    fn espace_demo(approuve: bool) -> Espace {
        Espace {
            nom: "atelier".into(),
            projet: Some("C:\\Dev\\lanceur".into()),
            fenetres: vec![],
            urls: vec![],
            serveur: Some(crate::espace::Serveur { ligne: "npm run dev".into(), port: Some(3000), approuve }),
        }
    }

    #[test]
    fn espaces_ouvrir_fermer_basculer_sans_rien_cacher() {
        let mut m = monde_suite();
        m.espaces = vec![espace_demo(false)];
        m.apps.vigie = Some("C:\\s\\Lookout.exe".into());
        m.apps.vigie_pause = true;
        let c = cx(&m, None);
        let cmd = |a: &Action| if let Action::Espace(c) = a { Some(c.clone()) } else { None };
        // Liste : enregistrer, l'espace, jeu et travail.
        let (r, reqs) = requete("espace", &c);
        assert!(reqs.iter().all(|x| matches!(x, Req::Fichiers(_))), "aucun programme lancé pendant la frappe");
        let cmds: Vec<_> = r.iter().filter_map(|x| cmd(&x.action)).collect();
        assert_eq!(cmds, vec![CmdEspace::Nouveau(None), CmdEspace::Ouvrir("atelier".into()), CmdEspace::Jeu(None), CmdEspace::Travail(None)]);
        // La commande du serveur est montrée en clair, avec deux Entrée, tant qu'elle n'est pas acceptée.
        let o = r.iter().find(|x| cmd(&x.action) == Some(CmdEspace::Ouvrir("atelier".into()))).unwrap();
        assert!(o.confirmer && o.sous.contains("npm run dev"), "{}", o.sous);
        assert_eq!(cmd(o.alt.as_ref().unwrap()), Some(CmdEspace::Pause("atelier".into())));
        m.espaces = vec![espace_demo(true)];
        let (r, _) = requete("ouvrir ate", &cx(&m, None));
        assert!(!r[0].confirmer, "acceptée : plus de question");
        assert_eq!(cmd(&r[0].action), Some(CmdEspace::Ouvrir("atelier".into())));
        let (r, _) = requete("open atelier", &cx(&m, None));
        assert_eq!(cmd(&r[0].action), Some(CmdEspace::Ouvrir("atelier".into())));
        // « ouvrir » sans espace correspondant : rien de plus, la recherche normale continue.
        let (r, _) = requete("ouvrir chrome", &cx(&m, None));
        assert!(r.iter().all(|x| !matches!(x.action, Action::Espace(_))));
        // Fermer : pause d'abord, puis fenêtres ; « fenêtres » seulement ces dernières.
        let (r, _) = requete("fermer atelier", &cx(&m, None));
        assert_eq!(r.iter().filter_map(|x| cmd(&x.action)).collect::<Vec<_>>(), vec![CmdEspace::Pause("atelier".into()), CmdEspace::Fermer("atelier".into())]);
        let (r, _) = requete("close atelier windows", &cx(&m, None));
        assert_eq!(r.iter().filter_map(|x| cmd(&x.action)).collect::<Vec<_>>(), vec![CmdEspace::Fermer("atelier".into())]);
        m.apps.vigie_pause = false;
        let (r, _) = requete("fermer atelier", &cx(&m, None));
        assert_eq!(r.iter().filter_map(|x| cmd(&x.action)).collect::<Vec<_>>(), vec![CmdEspace::Fermer("atelier".into())], "Lookout trop ancien : pas de pause proposée");
        // Basculer, revenir, importer.
        let (r, _) = requete("espace jeu", &cx(&m, None));
        assert_eq!(cmd(&r[0].action), Some(CmdEspace::Jeu(None)));
        assert!(r[0].confirmer);
        let (r, _) = requete("workspace work atelier", &cx(&m, None));
        assert_eq!(cmd(&r[0].action), Some(CmdEspace::Travail(Some("atelier".into()))));
        let (r, _) = requete("espace importer C:\\x\\e.json", &cx(&m, None));
        assert_eq!(cmd(&r[0].action), Some(CmdEspace::Importer("C:\\x\\e.json".into())));
    }

    #[test]
    fn d_projet_propose_l_espace() {
        let mut m = monde_suite();
        let (r, _) = requete("d lanc", &cx(&m, None));
        assert!(r.iter().any(|x| x.action == Action::Espace(CmdEspace::Nouveau(Some("C:\\Dev\\lanceur".into())))));
        m.espaces = vec![espace_demo(true)];
        let (r, _) = requete("d lanc", &cx(&m, None));
        assert!(r.iter().any(|x| x.action == Action::Espace(CmdEspace::Ouvrir("atelier".into()))));
    }
}
