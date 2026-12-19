//! Les apps autour : détection (règle 4 : absente ou trop ancienne = entrée masquée), travaux lents
//! demandés par le moteur (`Req`) et exécution des actions. Tout tourne sur des threads de fond.
use crate::moteur::{Action, Apps, Ico, Req, Res, Sys};
use crate::sysw;
use socle::tr;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn env(k: &str) -> Option<PathBuf> {
    std::env::var_os(k).map(PathBuf::from)
}

fn existe(p: PathBuf) -> Option<PathBuf> {
    p.is_file().then_some(p)
}

/// Valeur d'une chaîne de la ressource de version (`VigieCli`, `MemoireCli`…), lue dans les octets
/// de l'exe : clé UTF-16 + NUL, bourrage, puis la valeur UTF-16 jusqu'au NUL.
pub fn marqueur(exe: &Path, cle: &str) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let k: Vec<u8> = cle.encode_utf16().chain(Some(0)).flat_map(|u| u.to_le_bytes()).collect();
    // La ressource de version est à la fin de l'exe : on lit d'abord les 4 derniers Mo, tout le fichier seulement ensuite.
    let mut fichier = std::fs::File::open(exe).ok()?;
    let taille = fichier.metadata().ok()?.len();
    let mut b = Vec::new();
    let mut pos = None;
    if taille > 4 << 20 && fichier.seek(SeekFrom::End(-(4 << 20))).is_ok() && fichier.read_to_end(&mut b).is_ok() {
        pos = memfind(&b, &k);
    }
    if pos.is_none() {
        b.clear();
        fichier.seek(SeekFrom::Start(0)).ok()?;
        fichier.read_to_end(&mut b).ok()?;
        pos = memfind(&b, &k);
    }
    let pos = pos? + k.len();
    let mut i = pos;
    while b.get(i..i + 2) == Some(&[0, 0]) {
        i += 2;
    }
    let mut u = vec![];
    while let Some(c) = b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]])) {
        if c == 0 || u.len() > 512 {
            break;
        }
        u.push(c);
        i += 2;
    }
    Some(String::from_utf16_lossy(&u))
}

fn memfind(h: &[u8], n: &[u8]) -> Option<usize> {
    let (premier, suite) = n.split_first()?;
    let mut i = 0;
    while let Some(p) = h.get(i..)?.iter().position(|b| b == premier) {
        let s = i + p;
        if h.get(s + 1..)?.starts_with(suite) {
            return Some(s);
        }
        i = s + 1;
    }
    None
}

fn sur_path(nom: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(nom)).find(|p| p.is_file())
}

/// Le `claude.exe` le plus récent (PATH, sinon dossier versionné de l'app Claude).
fn claude() -> Option<PathBuf> {
    if let Some(p) = sur_path("claude.exe") {
        return Some(p);
    }
    let base = env("APPDATA")?.join("Claude\\claude-code");
    // claude-code\<version>\[<empreinte>\]claude.exe
    let mut v: Vec<PathBuf> = vec![];
    for e in std::fs::read_dir(base).ok()?.flatten() {
        v.push(e.path().join("claude.exe"));
        v.extend(std::fs::read_dir(e.path()).into_iter().flatten().flatten().map(|f| f.path().join("claude.exe")));
    }
    v.retain(|p| p.is_file());
    v.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    v.pop()
}

pub fn detecter() -> Apps {
    let dev = crate::sources::racine_dev();
    let tube = existe(dev.join("tube\\dist\\Tube.exe"));
    // applis renommées : nouvel exe d'abord, puis l'ancien nom
    let un_de = |dossier: &str, noms: [&str; 2]| noms.iter().find_map(|n| existe(dev.join(dossier).join("dist").join(n))).or_else(|| socle::voisines::trouver(&[dossier], &noms));
    let vigie = un_de("vigie", ["Lookout.exe", "Vigie.exe"]);
    let memoire = un_de("memoire", ["Clip.exe", "Memoire.exe"]);
    let bilan = un_de("bilan", ["Recap.exe", "Bilan.exe"]);
    let taches = un_de("taches", ["Tasks.exe", "Taches.exe"]);
    let a_mot = |exe: &Option<PathBuf>, cle: &str, mot: &str| exe.as_deref().and_then(|e| marqueur(e, cle)).is_some_and(|m| m.split_whitespace().any(|x| x == mot));
    let local = env("LOCALAPPDATA").unwrap_or_default();
    // Mots de la ressource de version d'une appli, sous son nouveau nom de marqueur ou l'ancien.
    let mots = |exe: &Option<PathBuf>, cles: &[&str]| -> Vec<String> {
        exe.as_deref().and_then(|e| cles.iter().find_map(|c| marqueur(e, c))).map(|m| m.split_whitespace().map(String::from).collect()).unwrap_or_default()
    };
    let un_de2 = |dossiers: &[&str], noms: &[&str]| dossiers.iter().find_map(|d| noms.iter().find_map(|n| existe(dev.join(d).join("dist").join(n)))).or_else(|| socle::voisines::trouver(dossiers, noms));
    // Control a remplacé le relais Pénombre : écran, son, micro, scènes.
    let control = un_de2(&["control", "centre"], &["Control.exe"]);
    let cm = mots(&control, &["ControlCli", "CentreCli"]);
    let a = |m: &[String], x: &str| m.iter().any(|y| y == x);
    let control_ecran = ["niveau", "urgence", "etat"].iter().all(|x| a(&cm, x));
    let (penombre, penombre_cli) = if control_ecran {
        (control.clone(), true)
    } else {
        let p = existe(dev.join("penombre\\dist\\Penombre.exe"));
        let ok = ["niveau", "urgence", "etat"].iter().all(|m| a_mot(&p, "PenombreCli", m));
        (p, ok)
    };
    // Ultimate : celui qui sait lancer un jeu (`play`) d'abord, sinon le premier trouvé.
    let candidats = [dev.join("Launcher\\src-tauri\\target\\release\\Ultimate.exe"), local.join("Ultimate\\Ultimate.exe")];
    let ultimate_ok = candidats.iter().filter(|p| p.is_file()).find(|p| a(&mots(&Some((*p).clone()), &["UltimateCli"]), "play")).cloned();
    let ultimate = ultimate_ok.clone().or_else(|| candidats.iter().find(|p| p.is_file()).cloned());
    let um = mots(&ultimate_ok, &["UltimateCli"]);
    let viewer = un_de2(&["viewer", "lecteur-universel"], &["Viewer.exe", "lecteur-universel.exe"]);
    let vm = mots(&viewer, &["ViewerCli", "LecteurCli"]);
    Apps {
        control_scene: a(&cm, "scene"),
        control_micro: a(&cm, "micro"),
        control_son: a(&cm, "volume") && a(&cm, "sortie"),
        control,
        ultimate_play: a(&um, "play"),
        ultimate_pick: a(&um, "play") && a(&um, "pick"),
        ultimate,
        viewer_convert: a(&vm, "convert") && a(&vm, "formats"),
        viewer,
        files: un_de2(&["files", "explorateur"], &["Files.exe", "Explorateur.exe"]),
        vigie_dev: a_mot(&vigie, "VigieCli", "etat-dev") && a_mot(&vigie, "VigieCli", "couper-dev"),
        vigie_pause: ["pause-projet", "reveil-projet"].iter().all(|m| a_mot(&vigie, "VigieCli", m) || a_mot(&vigie, "LookoutCli", m)),
        memoire_cherche: a_mot(&memoire, "MemoireCli", "chercher"),
        memoire_snippets: ["snippets", "snippet"].iter().all(|m| a_mot(&memoire, "MemoireCli", m) || a_mot(&memoire, "ClipCli", m)),
        bilan_resume: a_mot(&bilan, "BilanCli", "resume"),
        bilan_chiffres: a_mot(&bilan, "BilanCli", "chiffres"),
        taches_cli: ["ajouter", "comprendre", "lister", "cocher"].iter().all(|m| a_mot(&taches, "TachesCli", m)),
        taches,
        penombre_cli,
        penombre,
        tube,
        vigie,
        memoire,
        bilan,
        code: existe(local.join("Programs\\Microsoft VS Code\\Code.exe"))
            .or_else(|| env("ProgramFiles").and_then(|p| existe(p.join("Microsoft VS Code\\Code.exe"))))
            .or_else(|| sur_path("code.cmd")),
        wt: existe(local.join("Microsoft\\WindowsApps\\wt.exe")),
        claude: claude(),
    }
}

// ---------------------------------------------------------------------------------------------
// Travaux lents
// ---------------------------------------------------------------------------------------------

fn ligne(s: &str) -> String {
    s.lines().map(str::trim).filter(|l| !l.is_empty()).last().unwrap_or("").to_string()
}

fn mo(v: f64) -> String {
    if v >= 1024.0 { tr!("{v} Go", v = crate::calc::decimale(v / 1024.0)) } else { tr!("{v} Mo", v = format!("{v:.0}")) }
}

pub fn faire(r: &Req, apps: &Apps) -> Vec<Res> {
    match r {
        Req::Fichiers(_) => vec![], // fait par App avec l'index des fichiers
        Req::Memoire(q) => memoire(q, apps),
        Req::VigieDev => vigie_dev(apps).unwrap_or_default(),
        Req::Ram => ram(apps),
        Req::Bilan => bilan(apps),
        Req::Claude => sessions_claude(apps),
        Req::Sorties => sorties(apps),
        Req::Formats(ext) => formats(ext, apps),
        Req::PressePapiers => presse_papiers(),
        Req::TachesComprendre(t) => taches_comprendre(t, apps),
        Req::TachesLister(q) => taches_lister(q.as_deref(), apps),
        Req::PenombreEtat => penombre_etat(apps),
    }
}

fn memoire(q: &str, apps: &Apps) -> Vec<Res> {
    let Some(exe) = &apps.memoire else { return vec![] };
    let Ok((0, out)) = sysw::run_capture(exe, &["--chercher", q, "--json", "--max", "20"], Duration::from_millis(1500)) else {
        return vec![Res::new(Ico::Memoire, tr!("Clip ne répond pas"), "", Action::Rien)];
    };
    let Ok(j) = serde_json::from_str::<serde_json::Value>(ligne(&out).as_str()) else { return vec![] };
    let mut v: Vec<Res> = j
        .get("resultats")
        .and_then(|r| r.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    let id = x.get("id")?.as_str()?.to_string();
                    let apercu = x.get("apercu").and_then(|s| s.as_str()).unwrap_or("").to_string();
                    let image = x.get("type").and_then(|s| s.as_str()) == Some("image");
                    let quand = x.get("quand").and_then(|s| s.as_u64()).unwrap_or(0);
                    let age = crate::moteur::maintenant().saturating_sub(quand) as f32;
                    let sous = tr!("{genre} · {age} · Entrée recopie", genre = if image { tr!("Capture") } else { tr!("Copie") }, age = socle::ui::ago(age));
                    Some(Res::new(Ico::Memoire, apercu, sous, Action::Sortie { exe: exe.to_string_lossy().into_owned(), args: vec!["--copier".into(), id] }))
                })
                .collect()
        })
        .unwrap_or_default();
    if v.is_empty() {
        v.push(Res::new(Ico::Memoire, tr!("Clip : rien pour « {q} »", q = q), "", Action::Rien));
    }
    v
}

fn vigie_dev(apps: &Apps) -> Option<Vec<Res>> {
    let exe = apps.vigie.as_ref()?;
    let (_, out) = sysw::run_capture(exe, &["--etat-dev"], Duration::from_secs(3)).ok()?;
    let j: serde_json::Value = serde_json::from_str(&ligne(&out)).ok()?;
    let e = exe.to_string_lossy().into_owned();
    let items = j.get("items")?.as_array()?;
    Some(
        items
            .iter()
            .filter_map(|it| {
                let s = |k: &str| it.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                let cle = s("cle");
                if cle.is_empty() {
                    return None;
                }
                let ports: Vec<String> = it.get("ports").and_then(|p| p.as_array()).map(|a| a.iter().filter_map(|p| p.as_u64()).map(|p| format!(":{p}")).collect()).unwrap_or_default();
                let ram = it.get("ram_mo").and_then(|x| x.as_f64()).unwrap_or(0.0);
                let mut sous = format!("{} · {}", s("kind"), mo(ram));
                if !ports.is_empty() {
                    sous += &format!(" · {}", ports.join(" "));
                }
                if !s("projet").is_empty() {
                    sous += &format!(" · {}", s("projet"));
                }
                let titre = tr!("Couper {nom}", nom = s("label"));
                Some(Res::new(Ico::Tuer, titre, sous, Action::Sortie { exe: e.clone(), args: vec!["--couper-dev".into(), "--seulement".into(), cle] }).confirmer())
            })
            .collect(),
    )
}

fn ram(apps: &Apps) -> Vec<Res> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut v = vec![];
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 {
        let go = |b: u64| crate::calc::decimale(b as f64 / 1_073_741_824.0);
        let used = m.ullTotalPhys - m.ullAvailPhys;
        let titre = tr!("RAM : {u} / {t} Go ({p} %)", u = go(used), t = go(m.ullTotalPhys), p = m.dwMemoryLoad);
        v.push(Res::new(Ico::Jauge, titre.clone(), tr!("{v} Go libres · Entrée copie", v = go(m.ullAvailPhys)), Action::Copier(titre)));
    }
    if apps.vigie_dev && let Some(dev) = vigie_dev(apps) {
        if !dev.is_empty() {
            v.push(Res::new(Ico::Tuer, tr!("{n} serveur de dev ouvert|{n} serveurs de dev ouverts", n = dev.len()), tr!("Entrée : les voir (k)"), Action::Remplir("k ".into())));
        }
    }
    if let Some(vg) = &apps.vigie {
        v.push(Res::new(Ico::Jauge, tr!("Ouvrir Lookout"), tr!("Gestionnaire de tâches"), Action::Ouvrir { cible: vg.to_string_lossy().into_owned(), args: None, dossier: None }));
    }
    v
}

/// Ligne d'état de Pénombre (silencieuse si absent ou muet).
fn penombre_etat(apps: &Apps) -> Vec<Res> {
    let Some(exe) = &apps.penombre else { return vec![] };
    let Ok((0, out)) = sysw::run_capture(exe, &["--etat", "--json"], Duration::from_millis(800)) else { return vec![] };
    let Ok(j) = serde_json::from_str::<serde_json::Value>(&ligne(&out)) else { return vec![] };
    // Control range l'écran sous « ecran » ; l'ancien Pénombre le donnait à plat.
    let j = j.get("ecran").cloned().unwrap_or(j);
    if j.get("lance").and_then(|x| x.as_bool()) == Some(false) {
        return vec![];
    }
    let niveau = tr!(j.get("niveau").and_then(|x| x.as_str()).unwrap_or(tr!("Réglage perso")));
    let mut sous = vec![];
    if let Some(l) = j.get("luminosite").and_then(|x| x.as_f64()) {
        sous.push(tr!("luminosité {n} %", n = format!("{l:.0}")));
    }
    if let Some(t) = j.get("teinte").and_then(|x| x.as_str()) {
        sous.push(t.to_lowercase());
    }
    if let Some(p) = j.get("prochaine").and_then(|x| x.as_str()) {
        sous.push(tr!("prochaine bascule {h}", h = p));
    }
    let mut r = Res::new(Ico::Jauge, tr!("Control : {n}", n = niveau), sous.join(" · "), Action::Ouvrir { cible: exe.to_string_lossy().into_owned(), args: None, dossier: None });
    r.section = Some("Control".into());
    vec![r]
}

/// `Bilan --chiffres` : minutes d'écran et de jeu d'aujourd'hui, commits de la semaine ; `None` = inconnu.
pub fn bilan_chiffres(apps: &Apps) -> Option<[Option<u32>; 3]> {
    let exe = apps.bilan.as_ref().filter(|_| apps.bilan_chiffres)?;
    match sysw::run_capture(exe, &["--chiffres"], Duration::from_millis(1500)) {
        Ok((0, out)) => Some(lire_chiffres(&out)).filter(|c| c.iter().any(Option::is_some)),
        _ => None,
    }
}

/// Lignes `clé<TAB>valeur` (`ecran`, `jeu` en minutes, `commits`) ; accepte aussi `clé=valeur;…`.
pub fn lire_chiffres(s: &str) -> [Option<u32>; 3] {
    let mut c = [None; 3];
    for l in s.split(['\n', ';']) {
        let Some((k, v)) = l.trim().split_once(['\t', '=', ' ']) else { continue };
        let i = match k.trim() {
            "ecran" => 0,
            "jeu" => 1,
            "commits" => 2,
            _ => continue,
        };
        c[i] = v.trim().parse().ok();
    }
    c
}

fn bilan(apps: &Apps) -> Vec<Res> {
    let Some(exe) = &apps.bilan else { return vec![] };
    let l = match sysw::run_capture(exe, &["--resume"], Duration::from_millis(1500)) {
        Ok((0, out)) => ligne(&out),
        _ => String::new(),
    };
    let mut v = vec![];
    if !l.is_empty() {
        v.push(Res::new(Ico::Jauge, l.clone(), tr!("Recap · Entrée copie"), Action::Copier(l)));
    }
    v.push(Res::new(Ico::Jauge, tr!("Ouvrir Recap"), tr!("La semaine en détail"), Action::Ouvrir { cible: exe.to_string_lossy().into_owned(), args: None, dossier: None }));
    v
}

/// « liste · échéance · ★ · ×n » d'une tâche ou d'un aperçu JSON de Tâches.
fn infos_tache(j: &serde_json::Value) -> String {
    let mut v: Vec<String> = vec![];
    if let Some(l) = j.get("liste").and_then(|x| x.as_str()).filter(|l| !l.is_empty()) {
        v.push(l.to_string());
    }
    if let Some(e) = j.get("echeance").and_then(|x| x.as_str()) {
        v.push(e.to_string());
    }
    if j.get("important").and_then(|x| x.as_bool()) == Some(true) {
        v.push(tr!("★ important").into());
    }
    if let Some(n) = j.get("compteur").and_then(|x| x.as_u64()) {
        v.push(format!("×{n}"));
    }
    v.join(" · ")
}

fn taches_comprendre(t: &str, apps: &Apps) -> Vec<Res> {
    let Some(exe) = &apps.taches else { return vec![] };
    let Ok((0, out)) = sysw::run_capture(exe, &["--comprendre", t, "--json"], Duration::from_millis(800)) else { return vec![] };
    let Ok(j) = serde_json::from_str::<serde_json::Value>(&ligne(&out)) else { return vec![] };
    let titre = j.get("titre").and_then(|x| x.as_str()).unwrap_or(t).to_string();
    let infos = infos_tache(&j);
    vec![Res::new(Ico::Tache, titre, if infos.is_empty() { tr!("Ma journée").into() } else { infos }, Action::Rien)]
}

fn taches_lister(q: Option<&str>, apps: &Apps) -> Vec<Res> {
    let Some(exe) = &apps.taches else { return vec![] };
    let mut a = vec!["--lister", if q.is_some() { "tout" } else { "ma-journee" }, "--json", "--max", "20"];
    if let Some(q) = q {
        a.extend(["--chercher", q]);
    }
    let Ok((0, out)) = sysw::run_capture(exe, &a, Duration::from_millis(1500)) else { return vec![] };
    let Ok(j) = serde_json::from_str::<serde_json::Value>(&ligne(&out)) else { return vec![] };
    let e = exe.to_string_lossy().into_owned();
    j.get("taches")
        .and_then(|t| t.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|t| {
                    let id = match t.get("id")? {
                        serde_json::Value::String(s) => s.clone(),
                        x => x.to_string(),
                    };
                    let titre = t.get("titre")?.as_str()?.to_string();
                    let infos = infos_tache(t);
                    let mut r = Res::new(Ico::Tache, titre, if infos.is_empty() { tr!("Entrée coche").to_string() } else { tr!("{infos} · Entrée coche", infos = infos) }, Action::Sortie { exe: e.clone(), args: vec!["--cocher".into(), id] });
                    r.alt = Some(Action::Ouvrir { cible: e.clone(), args: None, dossier: None });
                    r.section = Some(if q.is_some() { tr!("Tâches trouvées") } else { tr!("Ma journée") }.into());
                    Some(r)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Liste lue en direct (rien à lancer pendant la frappe) ; le choix passe par Control s'il est là.
fn sorties(apps: &Apps) -> Vec<Res> {
    match crate::audio::outputs() {
        Ok(d) => d
            .into_iter()
            .map(|d| {
                let sous = if d.default { tr!("Sortie actuelle") } else { tr!("Entrée : en faire la sortie par défaut") };
                let action = match &apps.control {
                    _ if d.default => Action::Rien,
                    Some(c) if apps.control_son => Action::Sortie { exe: c.to_string_lossy().into_owned(), args: vec!["--sortie".into(), d.name.clone()] },
                    _ => Action::Sys(Sys::Sortie(d.id)),
                };
                Res::new(Ico::Son, d.name, sous, action)
            })
            .collect(),
        Err(e) => vec![Res::new(Ico::Son, tr!("Sorties audio illisibles"), e, Action::Rien)],
    }
}

/// `Viewer --formats <ext>` : une ligne par conversion possible (`cle` = extension d'arrivée).
fn formats(ext: &str, apps: &Apps) -> Vec<Res> {
    let Some(exe) = &apps.viewer else { return vec![] };
    let Ok((0, out)) = sysw::run_capture(exe, &["--formats", ext], Duration::from_millis(1500)) else { return vec![] };
    let Ok(j) = serde_json::from_str::<serde_json::Value>(&ligne(&out)) else { return vec![] };
    j.get("targets")
        .and_then(|t| t.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|t| {
                    let e = t.get("ext")?.as_str()?.to_lowercase();
                    let label = t.get("label").and_then(|x| x.as_str()).unwrap_or(&e).to_string();
                    let detail = t.get("detail").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    Some(Res::new(Ico::Fichier, label, detail, Action::Rien).cle(e))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `Clip --snippets --json` : noms et champs seulement (jamais le texte). Appelé à l'ouverture, pas pendant la frappe.
pub fn snippets_clip(apps: &Apps) -> Vec<crate::moteur::SnippetClip> {
    let Some(exe) = apps.memoire.as_ref().filter(|_| apps.memoire_snippets) else { return vec![] };
    let Ok((0, out)) = sysw::run_capture(exe, &["--snippets", "--json"], Duration::from_millis(1500)) else { return vec![] };
    let Ok(j) = serde_json::from_str::<serde_json::Value>(&ligne(&out)) else { return vec![] };
    j.get("snippets")
        .and_then(|s| s.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|s| {
                    let nom = s.get("nom")?.as_str()?.to_string();
                    let champs = s.get("champs").and_then(|c| c.as_array()).map(|c| c.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                    Some(crate::moteur::SnippetClip { nom, champs })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Fichiers copiés dans l'Explorateur ; `cle` = chemin (jamais affiché en entier, jamais journalisé).
fn presse_papiers() -> Vec<Res> {
    sysw::clipboard_files()
        .into_iter()
        .filter(|p| p.is_file())
        .map(|p| {
            let nom = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            Res::new(Ico::Fichier, nom, "", Action::Rien).cle(p.to_string_lossy().into_owned())
        })
        .collect()
}

/// Sessions Claude Code récentes (`~\.claude\projects\<dossier>\<id>.jsonl`), reprises dans un terminal.
fn sessions_claude(apps: &Apps) -> Vec<Res> {
    let Some(claude) = &apps.claude else { return vec![] };
    let Some(base) = env("USERPROFILE").map(|u| u.join(".claude\\projects")) else { return vec![] };
    let mut f: Vec<(std::time::SystemTime, PathBuf)> = vec![];
    for d in std::fs::read_dir(base).into_iter().flatten().flatten() {
        for e in std::fs::read_dir(d.path()).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "jsonl") && let Ok(t) = e.metadata().and_then(|m| m.modified()) {
                f.push((t, p));
            }
        }
    }
    f.sort_by(|a, b| b.0.cmp(&a.0));
    f.into_iter()
        .take(40)
        .filter_map(|(t, p)| {
            let id = p.file_stem()?.to_string_lossy().into_owned();
            let (cwd, premier) = entete_session(&p);
            let cwd = cwd?;
            let age = t.elapsed().map_or(0.0, |d| d.as_secs_f32());
            let projet = Path::new(&cwd).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(cwd.clone());
            let titre = match premier {
                Some(m) => format!("{projet} · {m}"),
                None => projet,
            };
            let sous = format!("{} · {cwd}", socle::ui::ago(age));
            let cl = claude.to_string_lossy();
            let (cible, args) = match &apps.wt {
                Some(wt) => (wt.to_string_lossy().into_owned(), format!("-d \"{cwd}\" \"{cl}\" --resume {id}")),
                None => ("cmd.exe".to_string(), format!("/k \"\"{cl}\" --resume {id}\"")),
            };
            Some(Res::new(Ico::Claude, titre, sous, Action::Ouvrir { cible, args: Some(args), dossier: Some(cwd) }))
        })
        .take(25)
        .collect()
}

/// Dossier de travail et début du premier message, lus dans les 64 premières lignes.
fn entete_session(p: &Path) -> (Option<String>, Option<String>) {
    use std::io::BufRead;
    let Ok(f) = std::fs::File::open(p) else { return (None, None) };
    let (mut cwd, mut premier) = (None, None);
    for l in std::io::BufReader::new(f).lines().take(64).map_while(Result::ok) {
        let Ok(j) = serde_json::from_str::<serde_json::Value>(&l) else { continue };
        if cwd.is_none() {
            cwd = j.get("cwd").and_then(|c| c.as_str()).map(String::from);
        }
        if premier.is_none() && j.get("type").and_then(|t| t.as_str()) == Some("user") {
            let c = j.pointer("/message/content");
            let txt = c.and_then(|c| c.as_str()).map(String::from).or_else(|| c.and_then(|c| c.as_array()).and_then(|a| a.iter().find_map(|x| x.get("text").and_then(|t| t.as_str()).map(String::from))));
            if let Some(t) = txt.map(|t| t.trim().to_string()).filter(|t| !t.is_empty() && !t.starts_with('<')) {
                premier = Some(t.chars().take(70).collect::<String>().replace(['\n', '\r'], " "));
            }
        }
        if cwd.is_some() && premier.is_some() {
            break;
        }
    }
    (cwd, premier)
}

// ---------------------------------------------------------------------------------------------
// Exécution
// ---------------------------------------------------------------------------------------------

/// Exécute une action (thread de fond). Renvoie un message à afficher, le cas échéant.
pub fn executer(a: &Action) -> Result<Option<String>, String> {
    match a {
        Action::Ouvrir { cible, args, dossier } => sysw::open(cible, args.as_deref(), dossier.as_deref().map(Path::new)).map(|_| None),
        Action::Reveler(p) => sysw::reveal(Path::new(p)).map(|_| None),
        Action::Copier(t) => sysw::set_clipboard(t).map(|_| Some(tr!("Copié dans le presse-papiers").into())),
        Action::Espace(_) => Err(tr!("Les espaces s'utilisent depuis la barre").into()),
        Action::Lancer { exe, args } => sysw::lancer(Path::new(exe), args).map(|_| None),
        Action::Sortie { exe, args } => {
            let a: Vec<&str> = args.iter().map(String::as_str).collect();
            // Une conversion de vidéo peut durer ; tout le reste répond tout de suite.
            let delai = if args.first().map(String::as_str) == Some("--convert") { Duration::from_secs(1800) } else { Duration::from_secs(15) };
            let (code, out) = sysw::run_capture(Path::new(exe), &a, delai)?;
            let l = ligne(&out);
            if code != 0 && args.first().map(String::as_str) == Some("--copier") {
                return Err(tr!("Clip n'a pas copié cet élément (protégé ou disparu)").into());
            }
            if code != 0 {
                return Err(if l.is_empty() { tr!("échec (code {code})", code = code) } else { l });
            }
            match args.first().map(String::as_str) {
                Some("--snippet") => return Ok(Some(tr!("Copié dans le presse-papiers").into())),
                Some("--ajouter") => return Ok(Some(tr!("Tâche ajoutée").into())),
                Some("--cocher") => return Ok(Some(tr!("Tâche cochée").into())),
                _ => {}
            }
            Ok(Some(if l.is_empty() { tr!("Fait").into() } else { l }))
        }
        Action::Tuer { pid, exe } => sysw::kill(*pid, Path::new(exe)).map(|_| Some(tr!("Processus {pid} arrêté", pid = pid))),
        Action::Sys(s) => match s {
            Sys::Verrouiller => sysw::lock().map(|_| None),
            Sys::Veille => sysw::sleep().map(|_| None),
            Sys::ViderCorbeille => sysw::empty_recycle_bin().map(|_| None),
            Sys::Volume(v) => crate::audio::set_volume(*v).map(|_| Some(tr!("Volume à {n} %", n = format!("{:.0}", v * 100.0)))),
            Sys::Muet => crate::audio::toggle_mute().map(|m| Some(if m { tr!("Son coupé").into() } else { tr!("Son remis").into() })),
            Sys::Sortie(id) => crate::audio::set_default_output(id).map(|_| Some(tr!("Sortie audio changée").into())),
            Sys::Recharger | Sys::Reglages | Sys::Quitter | Sys::Langue(_) | Sys::Accueil | Sys::Apparence(_) => Ok(None), // faits par l'app
        },
        Action::Remplir(_) | Action::Rien => Ok(None),
    }
}

/// Taux de change BCE : lus dans le cache, rafraîchis une fois par jour par curl.exe (fourni avec Windows).
pub fn taux(rafraichir: bool) -> crate::calc::Rates {
    let f = socle::paths::cache_dir(crate::app::app()).join("taux-bce.xml");
    let vieux = std::fs::metadata(&f).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|d| d > Duration::from_secs(86_400));
    if rafraichir && vieux {
        let curl = env("SystemRoot").unwrap_or_else(|| PathBuf::from("C:\\Windows")).join("System32\\curl.exe");
        if let Ok((0, xml)) = sysw::run_capture(&curl, &["-sSfL", "--max-time", "8", "--proto", "=https", "--", "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml"], Duration::from_secs(10)) {
            if crate::calc::parse_ecb(&xml).is_some() {
                let _ = std::fs::create_dir_all(f.parent().unwrap_or(Path::new(".")));
                let _ = socle::paths::write_atomic(&f, xml.as_bytes());
            }
        }
    }
    std::fs::read_to_string(&f).ok().and_then(|x| crate::calc::parse_ecb(&x)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marqueur_lu_dans_un_faux_exe() {
        let d = std::env::temp_dir().join(format!("lanceur-test-marq-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let f = d.join("Faux.exe");
        let mut b = b"MZ....".to_vec();
        let u = |s: &str| s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>();
        b.extend(u("VigieCli\0"));
        b.extend([0, 0]);
        b.extend(u("avant-jeu etat-dev couper-dev\0"));
        std::fs::write(&f, b).unwrap();
        assert_eq!(marqueur(&f, "VigieCli").as_deref(), Some("avant-jeu etat-dev couper-dev"));
        assert_eq!(marqueur(&f, "MemoireCli"), None);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn ajout_rate_annonce_comme_rate() {
        let f = std::env::temp_dir().join(format!("lanceur-test-rate-{}.bat", std::process::id()));
        std::fs::write(&f, "@echo base verrouillee\r\n@exit /b 1\r\n").unwrap();
        let a = Action::Sortie { exe: f.to_string_lossy().into_owned(), args: vec!["--ajouter".into(), "x".into()] };
        assert_eq!(executer(&a), Err("base verrouillee".into()));
        let _ = std::fs::remove_file(f);
    }

    #[test]
    fn derniere_ligne() {
        assert_eq!(ligne("a\n\n b \n\n"), "b");
    }

    /// Faux Viewer : un script qui répond comme lui (aucune vraie conversion).
    fn faux_viewer(nom: &str, corps: &str) -> PathBuf {
        let f = std::env::temp_dir().join(format!("launcher-test-{nom}-{}.bat", std::process::id()));
        std::fs::write(&f, format!("@echo off\r\n{corps}\r\n")).unwrap();
        f
    }

    #[test]
    fn formats_lus_dans_la_reponse_de_viewer() {
        let f = faux_viewer("formats", r#"echo {"ext":"mov","targets":[{"ext":"mp4","label":"MP4","detail":"vidéo"},{"ext":"GIF","label":"GIF"}]}"#);
        let apps = Apps { viewer: Some(f.clone()), viewer_convert: true, ..Apps::default() };
        let v = faire(&Req::Formats("mov".into()), &apps);
        assert_eq!(v.iter().map(|r| r.cle.clone().unwrap()).collect::<Vec<_>>(), ["mp4", "gif"]);
        assert_eq!(v[0].titre, "MP4");
        // Viewer muet ou absent : rien, sans erreur.
        assert!(faire(&Req::Formats("mov".into()), &Apps::default()).is_empty());
        let _ = std::fs::remove_file(f);
    }

    #[test]
    fn conversion_rend_le_chemin_cree_et_les_erreurs() {
        let ok = faux_viewer("conv-ok", r"echo C:\demo\video.mp4");
        let a = Action::Sortie { exe: ok.to_string_lossy().into_owned(), args: vec!["--convert".into(), "mp4".into(), r"C:\demo\video.mov".into()] };
        assert_eq!(executer(&a), Ok(Some(r"C:\demo\video.mp4".into())));
        let ko = faux_viewer("conv-ko", "echo pas de conversion vers xyz\r\nexit /b 1");
        let a = Action::Sortie { exe: ko.to_string_lossy().into_owned(), args: vec!["--convert".into(), "xyz".into(), r"C:\demo\video.mov".into()] };
        assert_eq!(executer(&a), Err("pas de conversion vers xyz".into()));
        let _ = (std::fs::remove_file(ok), std::fs::remove_file(ko));
    }

    #[test]
    fn snippets_de_clip_noms_et_champs_seulement() {
        let f = faux_viewer("snips", r#"echo {"v":1,"snippets":[{"nom":"signature","champs":["Nom","Lieu"]},{"nom":"mail","champs":[]},{"x":1}]}"#);
        let apps = Apps { memoire: Some(f.clone()), memoire_snippets: true, ..Apps::default() };
        let v = snippets_clip(&apps);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].nom.as_str(), v[0].champs.len(), v[1].champs.len()), ("signature", 2, 0));
        assert!(snippets_clip(&Apps::default()).is_empty());
        let _ = std::fs::remove_file(f);
    }

    #[test]
    fn lancer_ne_bloque_pas_et_signale_un_exe_absent() {
        assert!(executer(&Action::Lancer { exe: r"C:\absent\Ultimate.exe".into(), args: vec!["--play".into(), "1".into()] }).is_err());
    }

    #[test]
    fn etat_ecran_de_control_range_sous_ecran() {
        let f = faux_viewer("etat", r#"echo {"centre":{},"ecran":{"niveau":"Nuit","luminosite":20},"son":null}"#);
        let apps = Apps { penombre: Some(f.clone()), penombre_cli: true, ..Apps::default() };
        // un .bat lancé sur une machine chargée peut dépasser les 800 ms : on réessaie
        let v = (0..4).map(|_| faire(&Req::PenombreEtat, &apps)).find(|v| !v.is_empty()).unwrap_or_default();
        assert_eq!(v.len(), 1);
        assert!(v[0].sous.contains("20"), "{}", v[0].sous);
        let _ = std::fs::remove_file(f);
    }

    #[test]
    fn detection_des_apps_est_rapide() {
        // Lecture seule : les marqueurs de Control, Viewer et Ultimate sont lus dans leurs exe.
        let t = std::time::Instant::now();
        let a = detecter();
        eprintln!("detecter : {:?} (control {}, viewer {}, ultimate {})", t.elapsed(), a.control.is_some(), a.viewer.is_some(), a.ultimate.is_some());
        assert!(t.elapsed() < Duration::from_secs(3));
    }
}
