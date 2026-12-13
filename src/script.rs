//! Bande-annonce (`--features capture`, mode test seulement) : `LANCEUR_SCRIPT` rejoue une suite
//! d'états dans un seul processus et écrit une image par état dans `LANCEUR_IMAGES`.
//! Pas séparés par `|` : `q=<requête>` (tapée d'un coup), `k=<touche egui>` (Enter, ArrowDown…),
//! `i=<nom>` (capture `<nom>.png` une fois l'interface posée), `o` (rouvre la barre fermée).
//! Aucune entrée n'est simulée sur le bureau : les touches sont ajoutées à l'entrée d'egui.
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

pub enum Pas {
    Attendre,
    Requete(String),
    Image(PathBuf),
    Fin,
}

struct Etat {
    pas: VecDeque<String>,
    depuis: Instant,
    images: u32,
    touches: Vec<egui::Key>,
    premiere: bool,
}

static ETAT: Mutex<Option<Etat>> = Mutex::new(None);

fn ms(var: &str, defaut: u128) -> u128 {
    std::env::var(var).ok().and_then(|v| v.parse().ok()).unwrap_or(defaut)
}

pub fn actif() -> bool {
    let Ok(s) = std::env::var("LANCEUR_SCRIPT") else { return false };
    let mut e = ETAT.lock().unwrap();
    if e.is_none() {
        *e = Some(Etat { pas: s.split('|').map(str::to_string).collect(), depuis: Instant::now(), images: 0, touches: vec![], premiere: true });
    }
    true
}

/// Fausse capture du bureau à écrire une fois (`LANCEUR_BUREAU=<png>`).
pub fn bureau() -> Option<PathBuf> {
    let premiere = ETAT.lock().unwrap().as_ref().is_some_and(|e| e.premiere && e.images == 0);
    std::env::var_os("LANCEUR_BUREAU").filter(|_| premiere).map(PathBuf::from)
}

/// Touches en attente, ajoutées à l'entrée de l'image qui vient.
pub fn touches(raw: &mut egui::RawInput) {
    if let Some(e) = ETAT.lock().unwrap().as_mut() {
        for key in e.touches.drain(..) {
            for pressed in [true, false] {
                raw.events.push(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE });
            }
        }
    }
}

/// Pas suivant, appelé après chaque image peinte (barre visible).
pub fn suivant() -> Pas {
    let mut g = ETAT.lock().unwrap();
    let Some(e) = g.as_mut() else { return Pas::Fin };
    e.images += 1;
    let Some(p) = e.pas.front().cloned() else { return Pas::Fin };
    if let Some(nom) = p.strip_prefix("i=") {
        let pose = if e.premiere { crate::T0.get().is_some_and(|t| t.elapsed().as_millis() >= ms("LANCEUR_ATTENTE", 2500)) } else { e.depuis.elapsed().as_millis() >= ms("LANCEUR_PAS", 350) };
        if e.images < 8 || !pose {
            return Pas::Attendre;
        }
        e.pas.pop_front();
        e.premiere = false;
        return Pas::Image(PathBuf::from(std::env::var_os("LANCEUR_IMAGES").unwrap_or_default()).join(format!("{nom}.png")));
    }
    if p == "o" {
        return Pas::Attendre; // la barre n'est pas (encore) fermée
    }
    e.pas.pop_front();
    e.depuis = Instant::now();
    e.images = 0;
    if let Some(q) = p.strip_prefix("q=") {
        return Pas::Requete(q.to_string());
    }
    if let Some(k) = p.strip_prefix("k=").and_then(egui::Key::from_name) {
        e.touches.push(k);
    }
    Pas::Attendre
}

/// La barre vient de se fermer : `true` si le script la rouvre (pas `o`), sinon c'est fini.
pub fn rouvrir() -> bool {
    let mut g = ETAT.lock().unwrap();
    let Some(e) = g.as_mut() else { return false };
    eprintln!("script : barre fermée");
    if e.pas.front().map(String::as_str) != Some("o") {
        return false;
    }
    e.pas.pop_front();
    e.depuis = Instant::now();
    e.images = 0;
    true
}
