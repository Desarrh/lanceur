//! Espaces de travail : ouvrir, ranger, mettre en pause ou fermer tout un contexte d'un coup
//! (éditeur, terminal, Files, navigateur, serveur de dev). Rien ici ne touche au système :
//! tout passe par `Systeme` (fenêtres, programmes, adresses), simulé dans les tests.
//! Aucune injection, aucun droit admin, aucune fermeture de force : `WM_CLOSE` seulement.
use serde::{Deserialize, Serialize};
use socle::tr;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub l: i32,
    pub h: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EtatFen {
    #[default]
    Normal,
    Max,
    Min,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ecran {
    pub nom: String,
    pub zone: Rect,
    pub primaire: bool,
}

/// Une fenêtre d'application ouverte (haut niveau, visible).
#[derive(Clone, Debug, PartialEq)]
pub struct Fenetre {
    pub h: isize,
    pub pid: u32,
    pub exe: String,
    pub titre: String,
    pub rect: Rect,
    pub etat: EtatFen,
}

/// Place d'une fenêtre : écran (par son nom) et fractions de cet écran, donc valable quand la
/// résolution change ; si l'écran est débranché, on prend l'écran principal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub ecran: String,
    pub x: f32,
    pub y: f32,
    pub l: f32,
    pub h: f32,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Fen {
    /// Chemin du programme.
    pub exe: String,
    #[serde(default)]
    pub dossier: Option<String>,
    /// Texte du titre qui la reconnaît (le nom du dossier du projet, en général).
    #[serde(default)]
    pub cle: Option<String>,
    /// Titre exact au moment de l'enregistrement (repli quand il n'y a pas de clé).
    #[serde(default)]
    pub titre: Option<String>,
    #[serde(default)]
    pub place: Option<Place>,
    #[serde(default)]
    pub etat: EtatFen,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Serveur {
    /// Commande tapée par l'utilisateur : programme et arguments, sans shell.
    pub ligne: String,
    #[serde(default)]
    pub port: Option<u16>,
    /// Vu en clair puis accepté par l'utilisateur. Jamais vrai pour un espace importé.
    #[serde(default)]
    pub approuve: bool,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Espace {
    pub nom: String,
    /// Dossier du projet.
    #[serde(default)]
    pub projet: Option<String>,
    #[serde(default)]
    pub fenetres: Vec<Fen>,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub serveur: Option<Serveur>,
}

/// Ce que le système sait faire pour un espace. Réel : `fenetres.rs`. Faux : les tests.
pub trait Systeme {
    fn fenetres(&self) -> Vec<Fenetre>;
    fn ecrans(&self) -> Vec<Ecran>;
    fn lancer(&self, exe: &str, args: &[String], dossier: Option<&str>) -> Result<(), String>;
    fn url(&self, url: &str) -> Result<(), String>;
    fn placer(&self, h: isize, r: Rect, etat: EtatFen) -> Result<(), String>;
    /// Demande poliment (`WM_CLOSE`) : l'appli peut proposer d'enregistrer.
    fn fermer(&self, h: isize) -> Result<(), String>;
    /// Une appli de la suite (Lookout, Control, Ultimate) : code de sortie et sortie.
    fn cli(&self, exe: &str, args: &[&str]) -> Result<(i32, String), String>;
    fn ecoute(&self, port: u16) -> bool;
    fn attendre(&self, ms: u64);
}

/// Les applis de la suite que les espaces appellent (absente : l'étape n'existe pas).
#[derive(Clone, Debug, Default)]
pub struct Outils {
    pub lookout: Option<String>,
    /// Lookout sait `--pause-projet` et `--reveil-projet`.
    pub pause: bool,
    pub control: Option<String>,
    pub scene: bool,
    pub ultimate: Option<String>,
}

/// Une étape du bilan : nom court et résultat (message court).
#[derive(Clone, Debug, PartialEq)]
pub struct Etape {
    pub nom: String,
    pub res: Result<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bilan {
    pub etapes: Vec<Etape>,
}

impl Bilan {
    fn ok(&mut self, nom: impl Into<String>, m: impl Into<String>) {
        self.etapes.push(Etape { nom: nom.into(), res: Ok(m.into()) });
    }
    fn ko(&mut self, nom: impl Into<String>, m: impl Into<String>) {
        self.etapes.push(Etape { nom: nom.into(), res: Err(m.into()) });
    }
    pub fn echecs(&self) -> usize {
        self.etapes.iter().filter(|e| e.res.is_err()).count()
    }
    /// « 3/4 · serveur : refusé » : court, une ligne.
    pub fn resume(&self, titre: &str) -> String {
        let n = self.etapes.len();
        let bien = n - self.echecs();
        let mut s = format!("{titre} · {bien}/{n}");
        for e in self.etapes.iter().filter(|e| e.res.is_err()) {
            if let Err(m) = &e.res {
                s += &format!(" · {} : {m}", e.nom);
            }
        }
        s
    }
}

fn nom_exe(exe: &str) -> String {
    exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_lowercase()
}

fn dernier(dossier: &str) -> String {
    dossier.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(dossier).to_string()
}

/// Arguments pour ouvrir un dossier dans un programme qu'on connaît ; sinon aucun (on ne devine pas).
fn args_dossier(exe: &str, dossier: &str) -> Vec<String> {
    match nom_exe(exe).as_str() {
        "code.exe" | "cursor.exe" | "files.exe" | "explorateur.exe" | "explorer.exe" => vec![dossier.into()],
        "windowsterminal.exe" | "wt.exe" => vec!["-d".into(), dossier.into()],
        _ => vec![],
    }
}

/// Programme à lancer : Windows Terminal tourne sous `WindowsTerminal.exe` (dans WindowsApps), mais se lance par `wt.exe`.
fn exe_a_lancer(exe: &str) -> String {
    if nom_exe(exe) == "windowsterminal.exe" { "wt.exe".into() } else { exe.into() }
}

/// Découpe une ligne de commande en programme et arguments (guillemets doubles), sans shell.
pub fn decouper(ligne: &str) -> Vec<String> {
    let (mut v, mut cur, mut guill, mut plein) = (vec![], String::new(), false, false);
    for c in ligne.chars() {
        match c {
            '"' => {
                guill = !guill;
                plein = true;
            }
            c if c.is_whitespace() && !guill => {
                if plein || !cur.is_empty() {
                    v.push(std::mem::take(&mut cur));
                    plein = false;
                }
            }
            c => cur.push(c),
        }
    }
    if plein || !cur.is_empty() {
        v.push(cur);
    }
    v
}

/// Seules les adresses web : ni `file:`, ni programme, ni raccourci.
pub fn url_valide(u: &str) -> bool {
    let l = u.to_lowercase();
    (l.starts_with("http://") || l.starts_with("https://")) && !u.contains(char::is_whitespace) && u.len() < 2000
}

// ---------------------------------------------------------------------------------------------
// Reconnaître et placer les fenêtres
// ---------------------------------------------------------------------------------------------

/// Cette fenêtre fait-elle partie de l'espace ? Règle stricte (sert aussi à fermer) : même programme
/// et, soit la clé dans le titre, soit le titre exact enregistré. Sans l'un ni l'autre : jamais.
pub fn membre(f: &Fen, w: &Fenetre) -> bool {
    if nom_exe(&f.exe) != nom_exe(&w.exe) {
        return false;
    }
    if let Some(c) = &f.cle {
        return w.titre.to_lowercase().contains(&c.to_lowercase());
    }
    f.titre.as_deref() == Some(w.titre.as_str())
}

fn trouver<'a>(f: &Fen, ws: &'a [Fenetre], pris: &HashSet<isize>) -> Option<&'a Fenetre> {
    let libre = |w: &&Fenetre| !pris.contains(&w.h);
    ws.iter().filter(libre).find(|w| membre(f, w)).or_else(|| {
        // Pour ouvrir seulement : sans clé ni titre, n'importe quelle fenêtre du programme (appli à instance unique).
        if f.cle.is_none() && f.titre.is_none() { ws.iter().filter(libre).find(|w| nom_exe(&w.exe) == nom_exe(&f.exe)) } else { None }
    })
}

fn ecran_de<'a>(r: Rect, ecrans: &'a [Ecran]) -> Option<&'a Ecran> {
    let (cx, cy) = (r.x + r.l / 2, r.y + r.h / 2);
    ecrans.iter().find(|e| cx >= e.zone.x && cy >= e.zone.y && cx < e.zone.x + e.zone.l && cy < e.zone.y + e.zone.h).or_else(|| ecrans.iter().find(|e| e.primaire)).or(ecrans.first())
}

pub fn place_de(r: Rect, ecrans: &[Ecran]) -> Option<Place> {
    let e = ecran_de(r, ecrans)?;
    if e.zone.l <= 0 || e.zone.h <= 0 {
        return None;
    }
    let (l, h) = (e.zone.l as f32, e.zone.h as f32);
    Some(Place { ecran: e.nom.clone(), x: (r.x - e.zone.x) as f32 / l, y: (r.y - e.zone.y) as f32 / h, l: r.l as f32 / l, h: r.h as f32 / h })
}

/// Rectangle en pixels : l'écran enregistré s'il est là, sinon l'écran principal ; toujours dans l'écran.
pub fn rect_de(p: &Place, ecrans: &[Ecran]) -> Option<Rect> {
    let e = ecrans.iter().find(|e| e.nom == p.ecran).or_else(|| ecrans.iter().find(|e| e.primaire)).or(ecrans.first())?;
    let z = e.zone;
    let l = ((p.l * z.l as f32).round() as i32).clamp(120.min(z.l), z.l);
    let h = ((p.h * z.h as f32).round() as i32).clamp(80.min(z.h), z.h);
    let x = (z.x + (p.x * z.l as f32).round() as i32).clamp(z.x, z.x + z.l - l);
    let y = (z.y + (p.y * z.h as f32).round() as i32).clamp(z.y, z.y + z.h - h);
    Some(Rect { x, y, l, h })
}

/// Met à jour les places des fenêtres de l'espace qui sont ouvertes (à faire avant de fermer ou mettre en pause).
pub fn retenir_positions(e: &Espace, ws: &[Fenetre], ecrans: &[Ecran]) -> Espace {
    let mut n = e.clone();
    let mut pris = HashSet::new();
    for f in n.fenetres.iter_mut() {
        let Some(w) = ws.iter().filter(|w| !pris.contains(&w.h)).find(|w| membre(f, w)) else { continue };
        pris.insert(w.h);
        if w.etat != EtatFen::Min {
            f.place = place_de(w.rect, ecrans).or(f.place.take());
            f.etat = w.etat;
        }
    }
    n
}

/// Fenêtres ouvertes à enregistrer : une `Fen` par fenêtre cochée. `projet` : dossier du projet, dont le
/// nom devient la clé de reconnaissance quand le titre le contient.
pub fn fen_de(w: &Fenetre, projet: Option<&str>, ecrans: &[Ecran]) -> Fen {
    let cle = projet.map(dernier).filter(|n| !n.is_empty() && w.titre.to_lowercase().contains(&n.to_lowercase()));
    Fen {
        exe: w.exe.clone(),
        dossier: projet.map(String::from),
        titre: cle.is_none().then(|| w.titre.clone()),
        cle,
        place: place_de(w.rect, ecrans),
        etat: w.etat,
    }
}

// ---------------------------------------------------------------------------------------------
// Ouvrir, fermer, basculer
// ---------------------------------------------------------------------------------------------

const ATTENTE_MS: u64 = 8000;
const PAS_MS: u64 = 200;

fn placer(sys: &dyn Systeme, w: &Fenetre, f: &Fen, ecrans: &[Ecran]) -> Result<String, String> {
    let Some(p) = &f.place else { return Ok(tr!("ouverte").into()) };
    let r = rect_de(p, ecrans).ok_or_else(|| tr!("aucun écran"))?;
    if f.etat == EtatFen::Min {
        return Ok(tr!("ouverte").into());
    }
    sys.placer(w.h, r, f.etat)?;
    Ok(tr!("rangée").into())
}

fn nom_fen(f: &Fen) -> String {
    nom_exe(&f.exe).trim_end_matches(".exe").to_string()
}

/// Ouvre l'espace : réutilise ce qui tourne déjà, attend chaque fenêtre, la place. Une étape qui échoue
/// n'arrête pas les autres. `serveur_ok` : l'utilisateur a vu la commande du serveur et l'accepte.
pub fn ouvrir(e: &Espace, sys: &dyn Systeme, o: &Outils, serveur_ok: bool) -> Bilan {
    let mut b = Bilan::default();
    if let (Some(l), true, Some(d)) = (&o.lookout, o.pause, &e.projet) {
        match sys.cli(l, &["--reveil-projet", d]) {
            Ok((0, _)) => b.ok(tr!("réveil"), tr!("fait")),
            Ok((c, _)) => b.ko(tr!("réveil"), tr!("code {c}", c = c)),
            Err(m) => b.ko(tr!("réveil"), m),
        }
    }
    let ecrans = sys.ecrans();
    let mut pris: HashSet<isize> = HashSet::new();
    for f in &e.fenetres {
        let nom = nom_fen(f);
        let avant = sys.fenetres();
        if let Some(w) = trouver(f, &avant, &pris) {
            pris.insert(w.h);
            match placer(sys, w, f, &ecrans) {
                Ok(m) => b.ok(nom, m),
                Err(m) => b.ko(nom, m),
            }
            continue;
        }
        let dossier = f.dossier.as_deref().or(e.projet.as_deref());
        let args = dossier.map(|d| args_dossier(&f.exe, d)).unwrap_or_default();
        if let Err(m) = sys.lancer(&exe_a_lancer(&f.exe), &args, dossier) {
            b.ko(nom, m);
            continue;
        }
        let vues: HashSet<isize> = avant.iter().map(|w| w.h).collect();
        let mut trouvee = None;
        let mut ecoule = 0;
        while ecoule <= ATTENTE_MS && trouvee.is_none() {
            sys.attendre(PAS_MS);
            ecoule += PAS_MS;
            let ws = sys.fenetres();
            // Une fenêtre neuve du même programme (de préférence celle qui porte la clé).
            let neuves: Vec<&Fenetre> = ws.iter().filter(|w| !vues.contains(&w.h) && !pris.contains(&w.h) && nom_exe(&w.exe) == nom_exe(&f.exe)).collect();
            trouvee = neuves.iter().find(|w| membre(f, w)).or(neuves.first()).map(|w| (*w).clone());
        }
        match trouvee {
            Some(w) => {
                pris.insert(w.h);
                match placer(sys, &w, f, &ecrans) {
                    Ok(_) => b.ok(nom, tr!("lancée")),
                    Err(m) => b.ko(nom, m),
                }
            }
            None => b.ko(nom, tr!("pas de fenêtre au bout de {s} s", s = ATTENTE_MS / 1000)),
        }
    }
    for u in &e.urls {
        let court: String = u.trim_start_matches("https://").trim_start_matches("http://").chars().take(24).collect();
        if !url_valide(u) {
            b.ko(court, tr!("adresse refusée"));
        } else {
            match sys.url(u) {
                Ok(()) => b.ok(court, tr!("ouverte")),
                Err(m) => b.ko(court, m),
            }
        }
    }
    if let Some(s) = &e.serveur {
        let nom = tr!("serveur").to_string();
        if s.port.is_some_and(|p| sys.ecoute(p)) {
            b.ok(nom, tr!("déjà lancé"));
        } else if !serveur_ok {
            b.ko(nom, tr!("commande pas encore acceptée"));
        } else {
            let mots = decouper(&s.ligne);
            match mots.split_first() {
                Some((exe, args)) => match sys.lancer(exe, args, e.projet.as_deref()) {
                    Ok(()) => b.ok(nom, tr!("lancé")),
                    Err(m) => b.ko(nom, m),
                },
                None => b.ko(nom, tr!("commande vide")),
            }
        }
    }
    b
}

/// Met le projet en pause par Lookout (libère la RAM). Les positions sont retenues avant, par l'appelant.
pub fn pause(e: &Espace, sys: &dyn Systeme, o: &Outils) -> Bilan {
    let mut b = Bilan::default();
    let nom = tr!("pause").to_string();
    match (&o.lookout, o.pause, &e.projet) {
        (Some(l), true, Some(d)) => match sys.cli(l, &["--pause-projet", d]) {
            Ok((0, _)) => b.ok(nom, tr!("fait")),
            Ok((2, _)) => b.ko(nom, tr!("projet inconnu de Lookout")),
            Ok((c, _)) => b.ko(nom, tr!("code {c}", c = c)),
            Err(m) => b.ko(nom, m),
        },
        (_, _, None) => b.ko(nom, tr!("l'espace n'a pas de projet")),
        _ => b.ko(nom, tr!("Lookout ne sait pas mettre en pause")),
    }
    b
}

/// Ferme poliment les fenêtres de l'espace, et seulement elles : chaque appli peut demander d'enregistrer.
pub fn fermer(e: &Espace, sys: &dyn Systeme) -> Bilan {
    let mut b = Bilan::default();
    let ws = sys.fenetres();
    let mut pris = HashSet::new();
    for f in &e.fenetres {
        let nom = nom_fen(f);
        match ws.iter().filter(|w| !pris.contains(&w.h)).find(|w| membre(f, w)) {
            Some(w) => {
                pris.insert(w.h);
                match sys.fermer(w.h) {
                    Ok(()) => b.ok(nom, tr!("demandé")),
                    Err(m) => b.ko(nom, m),
                }
            }
            None => b.ok(nom, tr!("pas ouverte")),
        }
    }
    b
}

/// Étapes de la bascule vers le jeu, dans l'ordre ; `retour` les défait à l'envers.
pub const ETAPES_JEU: [&str; 4] = ["pause", "mode", "scene", "ultimate"];

/// Jeu : pause du projet, mode jeu de Lookout, scène de Control, puis Ultimate. S'arrête à la première
/// étape qui échoue ; `faites` dit ce qui est fait, pour pouvoir revenir.
pub fn jeu(e: Option<&Espace>, sys: &dyn Systeme, o: &Outils, faites: &mut Vec<String>) -> Bilan {
    let mut b = Bilan::default();
    for id in ETAPES_JEU {
        let r: Option<(String, Result<(), String>)> = match id {
            "pause" => match (&o.lookout, o.pause, e.and_then(|e| e.projet.as_ref())) {
                (Some(l), true, Some(d)) => Some((tr!("pause").into(), code(sys.cli(l, &["--pause-projet", d])))),
                _ => None,
            },
            "mode" => o.lookout.as_ref().map(|l| (tr!("mode jeu").into(), code(sys.cli(l, &["--avant-jeu"])))),
            "scene" => match (&o.control, o.scene) {
                (Some(c), true) => Some((tr!("scène").into(), code(sys.cli(c, &["--scene", "jeu"])))),
                _ => None,
            },
            _ => o.ultimate.as_ref().map(|u| ("Ultimate".to_string(), sys.lancer(u, &[], None))),
        };
        let Some((nom, res)) = r else { continue };
        match res {
            Ok(()) => {
                faites.push(id.into());
                b.ok(nom, tr!("fait"));
            }
            Err(m) => {
                b.ko(nom, m);
                break;
            }
        }
    }
    if b.etapes.is_empty() {
        b.ko(tr!("jeu"), tr!("rien à faire : Lookout, Control et Ultimate absents"));
    }
    b
}

/// Retour au travail : défait ce qui a été fait, à l'envers, puis range l'espace. Ne ferme ni le jeu ni Ultimate.
pub fn retour(e: Option<&Espace>, sys: &dyn Systeme, o: &Outils, faites: &mut Vec<String>, serveur_ok: bool) -> Bilan {
    let mut b = Bilan::default();
    while let Some(id) = faites.pop() {
        let r: Option<(String, Result<(), String>)> = match id.as_str() {
            "scene" => o.control.as_ref().map(|c| (tr!("scène").into(), code(sys.cli(c, &["--scene", "jeu"])))), // la même scène une 2e fois y met fin
            "mode" => o.lookout.as_ref().map(|l| (tr!("fin du mode jeu").into(), code(sys.cli(l, &["--apres-jeu"])))),
            _ => None, // « pause » : l'ouverture réveille ; Ultimate reste ouvert
        };
        if let Some((nom, res)) = r {
            match res {
                Ok(()) => b.ok(nom, tr!("fait")),
                Err(m) => {
                    b.ko(nom, m);
                    // on garde le reste à défaire : un nouvel essai le reprendra
                    faites.push(id);
                    return b;
                }
            }
        }
    }
    if let Some(e) = e {
        let o2 = ouvrir(e, sys, o, serveur_ok);
        b.etapes.extend(o2.etapes);
    }
    if b.etapes.is_empty() {
        b.ok(tr!("travail"), tr!("rien à rétablir"));
    }
    b
}

fn code(r: Result<(i32, String), String>) -> Result<(), String> {
    match r {
        Ok((0, _)) => Ok(()),
        Ok((c, _)) => Err(tr!("code {c}", c = c)),
        Err(m) => Err(m),
    }
}

/// Système des essais (mode test) : ne voit que les fenêtres de `LANCEUR_FENETRES` (JSON inventé) et ne
/// fait rien : aucune vraie fenêtre ouverte, déplacée ou fermée, aucun vrai processus lancé.
pub struct Muet;

impl Systeme for Muet {
    fn fenetres(&self) -> Vec<Fenetre> {
        #[derive(Deserialize)]
        struct F {
            exe: String,
            titre: String,
            #[serde(default)]
            rect: Rect,
        }
        let Some(f) = std::env::var_os("LANCEUR_FENETRES") else { return vec![] };
        let v: Vec<F> = std::fs::read(f).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        v.into_iter().enumerate().map(|(i, f)| Fenetre { h: 1 + i as isize, pid: 1000 + i as u32, exe: f.exe, titre: f.titre, rect: f.rect, etat: EtatFen::Normal }).collect()
    }
    fn ecrans(&self) -> Vec<Ecran> {
        vec![Ecran { nom: "TEST1".into(), zone: Rect { x: 0, y: 0, l: 1920, h: 1040 }, primaire: true }]
    }
    fn lancer(&self, _: &str, _: &[String], _: Option<&str>) -> Result<(), String> {
        Ok(())
    }
    fn url(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn placer(&self, _: isize, _: Rect, _: EtatFen) -> Result<(), String> {
        Ok(())
    }
    fn fermer(&self, _: isize) -> Result<(), String> {
        Ok(())
    }
    fn cli(&self, _: &str, _: &[&str]) -> Result<(i32, String), String> {
        Ok((0, String::new()))
    }
    fn ecoute(&self, _: u16) -> bool {
        false
    }
    fn attendre(&self, _: u64) {}
}

/// Ce qu'une commande d'espace change dans les réglages, et le message à montrer.
#[derive(Debug, Default)]
pub struct Resultat {
    pub message: String,
    pub erreur: bool,
    /// L'espace à remplacer dans les réglages (positions retenues, serveur accepté).
    pub espace: Option<Espace>,
    pub faites: Option<Vec<String>>,
    /// Dernier espace ouvert.
    pub actif: Option<String>,
}

/// Exécute une commande d'espace (sur un thread). `serveur_ok` : la commande du serveur a été montrée et acceptée.
pub fn executer(cmd: &crate::moteur::CmdEspace, e: Option<Espace>, o: &Outils, mut faites: Vec<String>, serveur_ok: bool, sys: &dyn Systeme) -> Resultat {
    use crate::moteur::CmdEspace as C;
    let nom = e.as_ref().map(|e| e.nom.clone()).unwrap_or_default();
    let fin = |titre: &str, b: Bilan| Resultat { message: b.resume(titre), erreur: b.echecs() > 0, ..Default::default() };
    match (cmd, e) {
        (C::Ouvrir(_), Some(mut e)) => {
            let ok = serveur_ok || e.serveur.as_ref().is_none_or(|s| s.approuve);
            let b = ouvrir(&e, sys, o, ok);
            if let Some(s) = e.serveur.as_mut() {
                s.approuve |= serveur_ok;
            }
            Resultat { actif: Some(nom.clone()), espace: Some(e), ..fin(&nom, b) }
        }
        (C::Pause(_), Some(e)) => {
            let e2 = retenir_positions(&e, &sys.fenetres(), &sys.ecrans());
            Resultat { espace: Some(e2.clone()), ..fin(&nom, pause(&e2, sys, o)) }
        }
        (C::Fermer(_), Some(e)) => {
            let e2 = retenir_positions(&e, &sys.fenetres(), &sys.ecrans());
            Resultat { espace: Some(e2.clone()), ..fin(&nom, fermer(&e2, sys)) }
        }
        (C::Jeu(_), e) => {
            let b = jeu(e.as_ref(), sys, o, &mut faites);
            let mut r = fin(&tr!("Jeu"), b);
            if r.erreur {
                r.message += &format!(" · {}", tr!("« espace travail » pour revenir"));
            }
            Resultat { faites: Some(faites), ..r }
        }
        (C::Travail(_), e) => {
            let b = retour(e.as_ref(), sys, o, &mut faites, e.as_ref().and_then(|e| e.serveur.as_ref()).is_some_and(|s| s.approuve));
            Resultat { faites: Some(faites), actif: e.map(|e| e.nom), ..fin(&tr!("Travail"), b) }
        }
        _ => Resultat { message: tr!("Espace introuvable").into(), erreur: true, ..Default::default() },
    }
}

// ---------------------------------------------------------------------------------------------
// Importer
// ---------------------------------------------------------------------------------------------

/// Un fichier d'espace reçu d'ailleurs : rien n'est exécuté sans accord, la commande du serveur redevient « à accepter ».
pub fn importer(json: &str) -> Result<Vec<Espace>, String> {
    let mut v: Vec<Espace> = match serde_json::from_str::<Vec<Espace>>(json) {
        Ok(v) => v,
        Err(_) => vec![serde_json::from_str::<Espace>(json).map_err(|e| e.to_string())?],
    };
    for e in v.iter_mut() {
        if let Some(s) = e.serveur.as_mut() {
            s.approuve = false;
        }
        e.urls.retain(|u| url_valide(u));
    }
    v.retain(|e| !e.nom.trim().is_empty());
    Ok(v)
}

// ---------------------------------------------------------------------------------------------
// Assistant « Enregistrer ce qui est ouvert »
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EtapeAssistant {
    Fenetres,
    Adresses,
    Serveur,
    Nom,
}

#[derive(Debug)]
pub enum Suite {
    Rien,
    /// Message d'erreur à montrer.
    Refus(String),
    Fini(Espace),
}

#[derive(Clone, Debug)]
pub struct Assistant {
    pub projet: Option<String>,
    pub etape: EtapeAssistant,
    pub fenetres: Vec<(Fenetre, bool)>,
    pub ecrans: Vec<Ecran>,
    pub urls: Vec<String>,
    pub serveur: Option<Serveur>,
}

impl Assistant {
    /// Fenêtres ouvertes (hors Launcher), celles du projet déjà cochées.
    pub fn nouveau(mut ws: Vec<Fenetre>, ecrans: Vec<Ecran>, projet: Option<String>, moi: u32) -> Assistant {
        ws.retain(|w| w.pid != moi && !w.titre.trim().is_empty());
        let cle = projet.as_deref().map(|p| dernier(p).to_lowercase());
        let coche = |w: &Fenetre| cle.as_ref().is_some_and(|c| !c.is_empty() && w.titre.to_lowercase().contains(c));
        ws.sort_by_key(|w| !coche(w));
        let fenetres = ws.into_iter().map(|w| { let c = coche(&w); (w, c) }).collect();
        Assistant { projet, etape: EtapeAssistant::Fenetres, fenetres, ecrans, urls: vec![], serveur: None }
    }

    /// Phrase d'invite du champ pour l'étape.
    pub fn invite(&self) -> String {
        match self.etape {
            EtapeAssistant::Fenetres => tr!("Coche les fenêtres (Entrée)").into(),
            EtapeAssistant::Adresses => tr!("Adresses web, séparées par un espace").into(),
            EtapeAssistant::Serveur => tr!("Serveur de dev : commande :port").into(),
            EtapeAssistant::Nom => tr!("Nom de l'espace").into(),
        }
    }

    /// Lignes de la liste : (titre, sous-titre, coché si c'est une case).
    pub fn lignes(&self, q: &str) -> Vec<(String, String, Option<bool>)> {
        match self.etape {
            EtapeAssistant::Fenetres => {
                let mut v: Vec<_> = self.fenetres.iter().map(|(w, c)| (w.titre.chars().take(70).collect::<String>(), nom_exe(&w.exe).trim_end_matches(".exe").to_string(), Some(*c))).collect();
                v.push((tr!("Suivant").into(), tr!("{n} fenêtre(s) gardée(s)", n = self.fenetres.iter().filter(|x| x.1).count()), None));
                v
            }
            EtapeAssistant::Adresses => {
                let n = q.split_whitespace().filter(|u| url_valide(u)).count();
                vec![(tr!("Suivant").into(), tr!("{n} adresse(s) · colle-les : les onglets du navigateur ne sont pas lisibles", n = n), None)]
            }
            EtapeAssistant::Serveur => {
                let (ligne, port) = decouper_port(q);
                let sous = if ligne.is_empty() { tr!("aucun serveur").to_string() } else { tr!("sera montré en clair avant la première exécution : {c}", c = ligne) };
                let _ = port;
                vec![(tr!("Suivant").into(), sous, None)]
            }
            EtapeAssistant::Nom => {
                let nom = self.nom_propose(q);
                vec![(tr!("Enregistrer « {n} »", n = nom), tr!("{n} fenêtre(s) · {u} adresse(s)", n = self.fenetres.iter().filter(|x| x.1).count(), u = self.urls.len()), None)]
            }
        }
    }

    fn nom_propose(&self, q: &str) -> String {
        let q = q.trim();
        if !q.is_empty() { q.to_string() } else { self.projet.as_deref().map(dernier).unwrap_or_else(|| tr!("Mon espace").to_string()) }
    }

    /// Entrée sur la ligne `i` (le texte du champ est `q`).
    pub fn entrer(&mut self, i: usize, q: &str) -> Suite {
        match self.etape {
            EtapeAssistant::Fenetres => {
                if let Some(c) = self.fenetres.get_mut(i) {
                    c.1 = !c.1;
                } else {
                    self.etape = EtapeAssistant::Adresses;
                }
                Suite::Rien
            }
            EtapeAssistant::Adresses => {
                let tous: Vec<&str> = q.split_whitespace().collect();
                if let Some(mauvaise) = tous.iter().find(|u| !url_valide(u)) {
                    return Suite::Refus(tr!("Adresse refusée (http ou https seulement) : {u}", u = *mauvaise));
                }
                self.urls = tous.into_iter().map(String::from).collect();
                self.etape = EtapeAssistant::Serveur;
                Suite::Rien
            }
            EtapeAssistant::Serveur => {
                let (ligne, port) = decouper_port(q);
                self.serveur = (!ligne.is_empty()).then(|| Serveur { ligne, port, approuve: false });
                self.etape = EtapeAssistant::Nom;
                Suite::Rien
            }
            EtapeAssistant::Nom => {
                let nom = self.nom_propose(q);
                let fenetres = self.fenetres.iter().filter(|x| x.1).map(|(w, _)| fen_de(w, self.projet.as_deref(), &self.ecrans)).collect();
                Suite::Fini(Espace { nom, projet: self.projet.clone(), fenetres, urls: self.urls.clone(), serveur: self.serveur.clone() })
            }
        }
    }
}

/// « npm run dev :3000 » → ligne et port.
pub fn decouper_port(q: &str) -> (String, Option<u16>) {
    let q = q.trim();
    if let Some((avant, p)) = q.rsplit_once(" :")
        && let Ok(p) = p.trim().parse::<u16>()
    {
        return (avant.trim().to_string(), Some(p));
    }
    (q.to_string(), None)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::cell::RefCell;

    pub fn ecran(nom: &str, x: i32, l: i32, primaire: bool) -> Ecran {
        Ecran { nom: nom.into(), zone: Rect { x, y: 0, l, h: 1080 }, primaire }
    }

    pub fn fen(h: isize, exe: &str, titre: &str, r: Rect) -> Fenetre {
        Fenetre { h, pid: 100 + h as u32, exe: exe.into(), titre: titre.into(), rect: r, etat: EtatFen::Normal }
    }

    /// Faux système : fenêtres en mémoire, journal de tout ce qui serait fait (rien n'est ouvert pour de vrai).
    #[derive(Default)]
    pub struct Faux {
        pub ws: RefCell<Vec<Fenetre>>,
        pub ecrans: Vec<Ecran>,
        /// Fenêtre qui apparaît quand ce programme est lancé : (exe, titre).
        pub apparait: RefCell<Vec<(String, String)>>,
        pub journal: RefCell<Vec<String>>,
        pub ecoutes: Vec<u16>,
        pub refuse: Vec<String>,
        pub suivant: RefCell<isize>,
        pub code_cli: i32,
    }

    impl Systeme for Faux {
        fn fenetres(&self) -> Vec<Fenetre> {
            self.ws.borrow().clone()
        }
        fn ecrans(&self) -> Vec<Ecran> {
            self.ecrans.clone()
        }
        fn lancer(&self, exe: &str, args: &[String], dossier: Option<&str>) -> Result<(), String> {
            self.journal.borrow_mut().push(format!("lancer {exe} {args:?} dans {dossier:?}"));
            if self.refuse.iter().any(|r| exe.contains(r.as_str())) {
                return Err("refusé".into());
            }
            let mut ap = self.apparait.borrow_mut();
            // `wt.exe` ouvre une fenêtre de WindowsTerminal.exe.
            let vu = if exe.to_lowercase().ends_with("wt.exe") { "windowsterminal.exe".to_string() } else { exe.to_lowercase() };
            if let Some(i) = ap.iter().position(|(e, _)| vu.ends_with(&e.to_lowercase())) {
                let (e, t) = ap.remove(i);
                let mut n = self.suivant.borrow_mut();
                *n += 1;
                self.ws.borrow_mut().push(fen(1000 + *n, &e, &t, Rect { x: 10, y: 10, l: 400, h: 300 }));
            }
            Ok(())
        }
        fn url(&self, url: &str) -> Result<(), String> {
            self.journal.borrow_mut().push(format!("url {url}"));
            Ok(())
        }
        fn placer(&self, h: isize, r: Rect, etat: EtatFen) -> Result<(), String> {
            self.journal.borrow_mut().push(format!("placer {h} {r:?} {etat:?}"));
            if let Some(w) = self.ws.borrow_mut().iter_mut().find(|w| w.h == h) {
                w.rect = r;
                w.etat = etat;
            }
            Ok(())
        }
        fn fermer(&self, h: isize) -> Result<(), String> {
            self.journal.borrow_mut().push(format!("fermer {h}"));
            Ok(())
        }
        fn cli(&self, exe: &str, args: &[&str]) -> Result<(i32, String), String> {
            self.journal.borrow_mut().push(format!("cli {exe} {args:?}"));
            Ok((self.code_cli, String::new()))
        }
        fn ecoute(&self, port: u16) -> bool {
            self.ecoutes.contains(&port)
        }
        fn attendre(&self, _ms: u64) {}
    }

    fn faux() -> Faux {
        Faux { ecrans: vec![ecran("A", 0, 1920, true), ecran("B", 1920, 2560, false)], ..Default::default() }
    }

    fn espace() -> Espace {
        let p = Place { ecran: "A".into(), x: 0.0, y: 0.0, l: 0.5, h: 1.0 };
        let q = Place { ecran: "B".into(), x: 0.5, y: 0.0, l: 0.5, h: 0.5 };
        Espace {
            nom: "atelier".into(),
            projet: Some("C:\\Demo\\atelier".into()),
            fenetres: vec![
                Fen { exe: "C:\\x\\Code.exe".into(), dossier: Some("C:\\Demo\\atelier".into()), cle: Some("atelier".into()), place: Some(p), ..Default::default() },
                Fen { exe: "C:\\w\\WindowsTerminal.exe".into(), dossier: Some("C:\\Demo\\atelier".into()), cle: Some("atelier".into()), place: Some(q), etat: EtatFen::Normal, ..Default::default() },
            ],
            urls: vec!["https://exemple.org/doc".into(), "file:///C:/secret".into()],
            serveur: Some(Serveur { ligne: "npm run dev".into(), port: Some(3000), approuve: false }),
        }
    }

    fn outils() -> Outils {
        Outils { lookout: Some("L.exe".into()), pause: true, control: Some("C.exe".into()), scene: true, ultimate: Some("U.exe".into()) }
    }

    #[test]
    fn place_fractions_et_ecran_debranche() {
        let ecrans = vec![ecran("A", 0, 1920, true), ecran("B", 1920, 2560, false)];
        let p = place_de(Rect { x: 1920 + 1280, y: 0, l: 1280, h: 540 }, &ecrans).unwrap();
        assert_eq!((p.ecran.as_str(), p.x, p.y, p.l, p.h), ("B", 0.5, 0.0, 0.5, 0.5));
        assert_eq!(rect_de(&p, &ecrans), Some(Rect { x: 3200, y: 0, l: 1280, h: 540 }));
        // Écran B débranché : écran principal, à l'échelle de celui-ci, jamais hors écran.
        let seul = vec![ecran("A", 0, 1920, true)];
        let r = rect_de(&p, &seul).unwrap();
        assert_eq!(r, Rect { x: 960, y: 0, l: 960, h: 540 });
        let loin = Place { ecran: "Z".into(), x: 0.95, y: 0.95, l: 0.5, h: 0.5 };
        let r = rect_de(&loin, &seul).unwrap();
        assert!(r.x + r.l <= 1920 && r.y + r.h <= 1080);
    }

    #[test]
    fn ouvrir_lance_attend_place_et_reutilise() {
        let f = faux();
        // Code déjà ouvert sur le projet : réutilisé, pas relancé. Le terminal est à lancer.
        f.ws.borrow_mut().push(fen(1, "C:\\x\\Code.exe", "main.rs - atelier - Visual Studio Code", Rect { x: 5, y: 5, l: 300, h: 200 }));
        f.ws.borrow_mut().push(fen(2, "C:\\x\\Code.exe", "autre - Visual Studio Code", Rect::default()));
        f.apparait.borrow_mut().push(("WindowsTerminal.exe".into(), "PowerShell - atelier".into()));
        let e = Espace { serveur: None, ..espace() };
        let b = ouvrir(&e, &f, &outils(), false);
        let j = f.journal.borrow().join("\n");
        assert!(j.contains("cli L.exe [\"--reveil-projet\", \"C:\\\\Demo\\\\atelier\"]"), "{j}");
        assert!(!j.contains("lancer C:\\x\\Code.exe"), "Code déjà ouvert : pas de doublon\n{j}");
        assert!(j.contains("placer 1 Rect { x: 0, y: 0, l: 960, h: 1080 }"), "{j}");
        assert!(j.contains("lancer wt.exe [\"-d\", \"C:\\\\Demo\\\\atelier\"]"), "{j}");
        assert!(j.contains("placer 1001 Rect { x: 3200, y: 0, l: 1280, h: 540 }"), "{j}");
        // L'adresse file:// est refusée, l'autre ouverte ; l'autre fenêtre Code n'est pas touchée.
        assert!(j.contains("url https://exemple.org/doc") && !j.contains("file:"));
        assert!(!j.contains("placer 2 "));
        assert_eq!(b.echecs(), 1, "{b:?}");
    }

    #[test]
    fn une_etape_qui_echoue_n_arrete_pas_les_autres() {
        let mut f = faux();
        f.refuse = vec!["wt.exe".into()];
        let e = Espace { serveur: Some(Serveur { ligne: "npm run dev".into(), port: Some(3000), approuve: true }), ..espace() };
        f.apparait.borrow_mut().push(("Code.exe".into(), "atelier".into()));
        let b = ouvrir(&e, &f, &outils(), true);
        let j = f.journal.borrow().join("\n");
        assert!(j.contains("lancer npm [\"run\", \"dev\"] dans Some(\"C:\\\\Demo\\\\atelier\")"), "serveur lancé malgré le terminal : {j}");
        assert_eq!(b.echecs(), 2, "terminal + adresse refusée : {b:?}");
        assert!(b.resume("atelier").starts_with("atelier · 4/6"));
    }

    #[test]
    fn serveur_accepte_avant_de_lancer_et_pas_en_double() {
        let f = faux();
        f.apparait.borrow_mut().push(("Code.exe".into(), "atelier".into()));
        f.apparait.borrow_mut().push(("WindowsTerminal.exe".into(), "atelier".into()));
        let b = ouvrir(&espace(), &f, &outils(), false);
        assert!(!f.journal.borrow().join("\n").contains("npm"), "commande non acceptée : rien ne part");
        assert!(b.etapes.iter().any(|e| e.nom == "serveur" && e.res.is_err()));
        // Déjà à l'écoute sur son port : pas relancé.
        let mut g = faux();
        g.ecoutes = vec![3000];
        g.apparait.borrow_mut().push(("Code.exe".into(), "atelier".into()));
        g.apparait.borrow_mut().push(("WindowsTerminal.exe".into(), "atelier".into()));
        ouvrir(&espace(), &g, &outils(), true);
        assert!(!g.journal.borrow().join("\n").contains("npm"));
    }

    #[test]
    fn fenetre_qui_n_apparait_pas_est_signalee() {
        let f = faux();
        let e = Espace { urls: vec![], serveur: None, ..espace() };
        let b = ouvrir(&e, &f, &Outils::default(), false);
        assert_eq!(b.echecs(), 2);
        assert!(b.etapes[0].res.clone().unwrap_err().contains("8 s"));
    }

    #[test]
    fn fermer_ne_touche_que_l_espace_et_poliment() {
        let f = faux();
        f.ws.borrow_mut().push(fen(1, "C:\\x\\Code.exe", "main.rs - atelier - Visual Studio Code", Rect::default()));
        f.ws.borrow_mut().push(fen(2, "C:\\x\\Code.exe", "autre projet - Visual Studio Code", Rect::default()));
        f.ws.borrow_mut().push(fen(3, "C:\\w\\WindowsTerminal.exe", "PowerShell", Rect::default()));
        let b = fermer(&espace(), &f);
        assert_eq!(f.journal.borrow().as_slice(), ["fermer 1"], "ni l'autre Code ni le terminal sans clé ne sont touchés");
        assert_eq!(b.echecs(), 0);
        // Sans clé ni titre enregistré : jamais fermée.
        let sans = Fen { exe: "C:\\x\\Code.exe".into(), ..Default::default() };
        assert!(!membre(&sans, &fen(9, "C:\\x\\Code.exe", "n'importe", Rect::default())));
    }

    #[test]
    fn positions_retenues_avant_de_fermer() {
        let f = faux();
        f.ws.borrow_mut().push(fen(1, "C:\\x\\Code.exe", "atelier - Code", Rect { x: 1920, y: 0, l: 1280, h: 1080 }));
        let e = retenir_positions(&espace(), &f.fenetres(), &f.ecrans);
        let p = e.fenetres[0].place.clone().unwrap();
        assert_eq!((p.ecran.as_str(), p.x, p.l), ("B", 0.0, 0.5));
        assert_eq!(e.fenetres[1].place, espace().fenetres[1].place, "fenêtre fermée : place gardée");
    }

    #[test]
    fn pause_par_lookout_ou_refus_clair() {
        let f = faux();
        assert_eq!(pause(&espace(), &f, &outils()).echecs(), 0);
        assert_eq!(f.journal.borrow().as_slice(), ["cli L.exe [\"--pause-projet\", \"C:\\\\Demo\\\\atelier\"]"]);
        let vieux = Outils { pause: false, ..outils() };
        assert!(pause(&espace(), &f, &vieux).etapes[0].res.clone().unwrap_err().contains("Lookout"));
        let g = Faux { code_cli: 2, ..faux() };
        assert!(pause(&espace(), &g, &outils()).etapes[0].res.clone().unwrap_err().contains("inconnu"));
    }

    #[test]
    fn jeu_puis_retour_dans_l_ordre_et_reprise_apres_echec() {
        let f = faux();
        let mut faites = vec![];
        let b = jeu(Some(&espace()), &f, &outils(), &mut faites);
        assert_eq!(b.echecs(), 0);
        assert_eq!(faites, ["pause", "mode", "scene", "ultimate"]);
        let j = f.journal.borrow().clone();
        assert_eq!(j[1], "cli L.exe [\"--avant-jeu\"]");
        assert_eq!(j[2], "cli C.exe [\"--scene\", \"jeu\"]");
        assert!(j[3].starts_with("lancer U.exe"));
        f.journal.borrow_mut().clear();
        // Retour : à l'envers (scène, fin du mode jeu), puis l'espace est rouvert (réveil compris).
        let b = retour(Some(&Espace { fenetres: vec![], urls: vec![], serveur: None, ..espace() }), &f, &outils(), &mut faites, false);
        assert!(faites.is_empty() && b.echecs() == 0, "{b:?}");
        let j = f.journal.borrow().clone();
        assert_eq!(j[0], "cli C.exe [\"--scene\", \"jeu\"]");
        assert_eq!(j[1], "cli L.exe [\"--apres-jeu\"]");
        assert!(j[2].contains("--reveil-projet"));
        // Une étape échoue : on s'arrête, ce qui est fait reste à défaire.
        let g = Faux { refuse: vec!["U.exe".into()], ..faux() };
        let mut faites = vec![];
        let b = jeu(Some(&espace()), &g, &outils(), &mut faites);
        assert_eq!((b.echecs(), faites.as_slice()), (1, ["pause", "mode", "scene"].map(String::from).as_slice()));
        g.journal.borrow_mut().clear();
        retour(None, &g, &outils(), &mut faites, false);
        assert!(faites.is_empty());
        assert_eq!(g.journal.borrow().len(), 2, "scène et fin du mode jeu");
    }

    #[test]
    fn import_n_execute_rien_sans_accord() {
        let mut e = espace();
        e.serveur.as_mut().unwrap().approuve = true;
        let json = serde_json::to_string(&vec![e]).unwrap();
        let v = importer(&json).unwrap();
        assert!(!v[0].serveur.as_ref().unwrap().approuve);
        assert_eq!(v[0].urls, ["https://exemple.org/doc"], "adresses non web retirées");
        assert!(importer("pas du json").is_err());
    }

    #[test]
    fn commande_complete_retient_les_positions_et_le_serveur_accepte() {
        use crate::moteur::CmdEspace as C;
        let f = faux();
        f.ws.borrow_mut().push(fen(1, "C:\\x\\Code.exe", "atelier - Code", Rect { x: 1920, y: 0, l: 1280, h: 1080 }));
        f.apparait.borrow_mut().push(("WindowsTerminal.exe".into(), "atelier".into()));
        let r = executer(&C::Pause("atelier".into()), Some(espace()), &outils(), vec![], false, &f);
        let e = r.espace.unwrap();
        assert_eq!(e.fenetres[0].place.as_ref().unwrap().ecran, "B", "position retenue avant la pause");
        let r = executer(&C::Ouvrir("atelier".into()), Some(espace()), &outils(), vec![], true, &f);
        assert!(r.message.starts_with("atelier · "), "{}", r.message);
        assert!(r.espace.unwrap().serveur.unwrap().approuve, "accepté une fois : plus de question");
        assert_eq!(r.actif.as_deref(), Some("atelier"));
        let r = executer(&C::Jeu(None), None, &outils(), vec![], false, &f);
        assert_eq!(r.faites.unwrap(), ["mode", "scene", "ultimate"]);
        let r = executer(&C::Ouvrir("x".into()), None, &outils(), vec![], false, &f);
        assert!(r.erreur);
    }

    #[test]
    fn decoupe_de_commande_sans_shell() {
        assert_eq!(decouper(r#"npm run dev"#), ["npm", "run", "dev"]);
        assert_eq!(decouper(r#""C:\Program Files\x\y.exe" --a "b c""#), [r"C:\Program Files\x\y.exe", "--a", "b c"]);
        assert_eq!(decouper_port("npm run dev :3000"), ("npm run dev".into(), Some(3000)));
        assert_eq!(decouper_port("npm run dev"), ("npm run dev".into(), None));
        assert!(url_valide("https://a.b/c") && !url_valide("javascript:alert(1)") && !url_valide("C:\\x.exe") && !url_valide("https://a b"));
    }

    #[test]
    fn assistant_coche_adresses_serveur_nom() {
        let ecrans = vec![ecran("A", 0, 1920, true)];
        let ws = vec![fen(1, "C:\\w\\Autre.exe", "musique", Rect::default()), fen(2, "C:\\x\\Code.exe", "main.rs - atelier - Code", Rect { x: 0, y: 0, l: 960, h: 1080 }), fen(3, "C:\\x\\Launcher.exe", "Launcher", Rect::default())];
        let mut a = Assistant::nouveau(ws, ecrans, Some("C:\\Demo\\atelier".into()), 103);
        assert_eq!(a.fenetres.len(), 2, "Launcher lui-même n'est pas proposé");
        assert!(a.fenetres[0].1 && !a.fenetres[1].1, "celle du projet d'abord, déjà cochée");
        a.entrer(1, ""); // coche aussi « musique »
        assert!(a.fenetres[1].1);
        a.entrer(2, ""); // Suivant
        assert_eq!(a.etape, EtapeAssistant::Adresses);
        assert!(matches!(a.entrer(0, "ftp://x"), Suite::Refus(_)));
        a.entrer(0, "https://a.org https://b.org");
        a.entrer(0, "npm run dev :3000");
        let Suite::Fini(e) = a.entrer(0, "") else { panic!() };
        assert_eq!((e.nom.as_str(), e.fenetres.len(), e.urls.len()), ("atelier", 2, 2));
        assert_eq!(e.fenetres[0].cle.as_deref(), Some("atelier"));
        assert_eq!(e.fenetres[1].titre.as_deref(), Some("musique"));
        let s = e.serveur.unwrap();
        assert_eq!((s.ligne.as_str(), s.port, s.approuve), ("npm run dev", Some(3000), false));
    }
}
