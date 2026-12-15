//! Vie en arrière-plan : raccourcis globaux (barre, accueil), icône de la zone de notification,
//! démarrage avec Windows (clé Run de l'utilisateur). Un thread à part avec sa boucle de messages :
//! aucun sondage, CPU nul au repos.
use socle::tr;
use std::ffi::c_void;
use std::sync::OnceLock;
use std::time::Duration;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Ce que le fond demande à la boucle principale.
pub enum Fond {
    /// Raccourci ou clic sur l'icône, avec le texte sélectionné dans l'app au premier plan, et
    /// l'accueil demandé directement (2e raccourci).
    /// `capture` : bureau derrière la future fenêtre de la barre, lu pendant l'attente de la
    /// sélection (fenêtre encore cachée).
    Afficher { sel: Option<String>, accueil: bool, capture: Option<crate::capture::Capture> },
    /// Écran entier capturé au raccourci de l'accueil, avant que sa fenêtre ne le couvre.
    Ecran(crate::capture::Capture),
    /// Résultat d'un changement de raccourci.
    Raccourci(Cible, Result<(), String>),
    /// La sélection est arrivée après l'ouverture de la barre.
    Selection(String),
    /// Case « Démarrer avec Windows » basculée dans le menu.
    Demarrage(bool),
    /// « Mettre à jour » dans le menu de l'icône.
    MiseAJour,
    Quitter,
}

type Sink = Box<dyn Fn(Fond) + Send + Sync>;
static SINK: OnceLock<Sink> = OnceLock::new();
static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();
/// Notre propre fenêtre (la barre) : le raccourci pressé depuis elle ne lit pas de sélection.
pub static BARRE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// Fenêtre du fond (messages : changement du raccourci de l'accueil).
static FOND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

const WM_TRAY: u32 = WM_APP + 1;
const WM_RACCOURCI: u32 = WM_APP + 2;
const WM_SUSPENDRE: u32 = WM_APP + 3;
const ID_HOTKEY: i32 = 1;
const ID_ACCUEIL: i32 = 2;
const CMD_OUVRIR: usize = 1;
const CMD_DEMARRAGE: usize = 2;
const CMD_QUITTER: usize = 3;
const CMD_ACCUEIL: usize = 4;
const CMD_MAJ: usize = 5;

/// Version prête à installer (« v1.2.3 »), pour le menu de l'icône ; posée par l'interface.
static DISPO: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn version_dispo(v: Option<String>) {
    if let Ok(mut d) = DISPO.lock() {
        *d = v;
    }
}

/// Raccourci global réglable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cible {
    Barre,
    Accueil,
}

impl Cible {
    fn id(self) -> i32 {
        match self {
            Cible::Barre => ID_HOTKEY,
            Cible::Accueil => ID_ACCUEIL,
        }
    }
}

/// Raccourcis tenus par le thread du fond (repris après une suspension).
static TENUS: std::sync::Mutex<[usize; 2]> = std::sync::Mutex::new([0; 2]);
/// Textes des raccourcis choisis (barre, accueil), affichés par l'icône de notification.
static TEXTES: std::sync::Mutex<[String; 2]> = std::sync::Mutex::new([String::new(), String::new()]);

fn retenir(cible: Cible, s: &str) {
    if let Ok(mut t) = TEXTES.lock() {
        t[(cible == Cible::Accueil) as usize] = s.trim().to_string();
    }
}

fn textes() -> [String; 2] {
    TEXTES.lock().map(|t| t.clone()).unwrap_or_default()
}

/// Infobulle de l'icône : « Lanceur (Alt+Espace) » et, sur une 2e ligne, le raccourci de l'accueil.
pub fn infobulle(barre: &str, accueil: &str) -> String {
    let mut s = if barre.is_empty() { tr!("Launcher").to_string() } else { tr!("Launcher ({r})", r = socle::i18n::keys(barre)) };
    if !accueil.is_empty() {
        s += "\n";
        s += &tr!("Accueil ({r})", r = socle::i18n::keys(accueil));
    }
    s
}

/// Libellé d'une entrée du menu, suivi de son raccourci s'il y en a un.
fn libelle(nom: &str, r: &str) -> String {
    if r.is_empty() { nom.to_string() } else { format!("{nom} ({})", socle::i18n::keys(r)) }
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Lance le thread du fond. Renvoie une erreur lisible si le raccourci de la barre (ou celui
/// de l'accueil) est déjà pris.
pub fn start(sink: impl Fn(Fond) + Send + Sync + 'static, barre: String, accueil: String) -> std::sync::mpsc::Receiver<Result<(), String>> {
    let _ = SINK.set(Box::new(sink));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("fond".into())
        .spawn(move || unsafe { run(tx, &barre, &accueil) })
        .ok();
    rx
}

/// Texte d'un raccourci → valeur passée au thread : modificateurs << 16 | touche, 0 = aucun,
/// `usize::MAX` = illisible.
fn valeur(s: &str) -> usize {
    if s.trim().is_empty() { 0 } else { analyser(s).map_or(usize::MAX, |(m, k)| (m as usize) << 16 | k as usize) }
}

/// « Alt+Maj+Espace » → (modificateurs, touche virtuelle). Noms français ou anglais ; vide = aucun.
pub fn analyser(s: &str) -> Option<(u32, u32)> {
    let mut mods = 0;
    let mut vk = None;
    for t in s.split('+').map(|t| t.trim().to_lowercase()) {
        match t.as_str() {
            "alt" => mods |= MOD_ALT,
            "ctrl" => mods |= MOD_CONTROL,
            "maj" | "shift" => mods |= MOD_SHIFT,
            "win" => mods |= MOD_WIN,
            "espace" | "space" => vk = Some(VK_SPACE as u32),
            t if t.len() == 1 && t.chars().all(|c| c.is_ascii_alphanumeric()) => vk = Some(t.to_ascii_uppercase().as_bytes()[0] as u32),
            t if t.starts_with('f') && t[1..].parse::<u32>().is_ok_and(|n| (1..=12).contains(&n)) => vk = Some(VK_F1 as u32 + t[1..].parse::<u32>().unwrap_or(1) - 1),
            _ => return None,
        }
    }
    vk.filter(|_| mods != 0).map(|v| (mods, v))
}

/// Demande au thread du fond de prendre ce raccourci (réponse : `Fond::Raccourci`).
pub fn changer_raccourci(cible: Cible, s: &str) {
    retenir(cible, s);
    let h = FOND.load(std::sync::atomic::Ordering::Relaxed);
    if h != 0 {
        unsafe { PostMessageW(h as HWND, WM_RACCOURCI, valeur(s), cible.id() as isize) };
    }
}

/// Suspend (pendant la saisie d'un raccourci dans les réglages) ou reprend les raccourcis globaux.
pub fn suspendre(oui: bool) {
    let h = FOND.load(std::sync::atomic::Ordering::Relaxed);
    if h != 0 {
        unsafe { PostMessageW(h as HWND, WM_SUSPENDRE, oui as usize, 0) };
    }
}

/// (Re)prend un raccourci : `v` = modificateurs << 16 | touche, 0 = aucun.
unsafe fn prendre(hwnd: HWND, id: i32, v: usize) -> Result<(), String> {
    unsafe {
        UnregisterHotKey(hwnd, id);
        if let Ok(mut t) = TENUS.lock() {
            t[(id == ID_ACCUEIL) as usize] = if v == usize::MAX { 0 } else { v };
        }
        if v == 0 {
            return Ok(());
        }
        if v == usize::MAX {
            return Err(tr!("raccourci illisible").into());
        }
        if RegisterHotKey(hwnd, id, (v >> 16) as u32 | MOD_NOREPEAT, (v & 0xFFFF) as u32) != 0 { Ok(()) } else { Err(tr!("raccourci déjà pris par une autre app").into()) }
    }
}

fn send(f: Fond) {
    if let Some(s) = SINK.get() {
        s(f);
    }
}

unsafe fn run(tx: std::sync::mpsc::Sender<Result<(), String>>, barre: &str, accueil: &str) {
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let class = w("LanceurFond");
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
        if hwnd.is_null() {
            let _ = tx.send(Err(tr!("fenêtre de fond impossible").into()));
            return;
        }
        let _ = TASKBAR_CREATED.set(RegisterWindowMessageW(w("TaskbarCreated").as_ptr()));
        retenir(Cible::Barre, barre);
        retenir(Cible::Accueil, accueil);
        tray(hwnd, NIM_ADD);
        FOND.store(hwnd as isize, std::sync::atomic::Ordering::Relaxed);
        let b = prendre(hwnd, ID_HOTKEY, valeur(barre)).map_err(|e| format!("{barre} : {e}"));
        let acc = prendre(hwnd, ID_ACCUEIL, valeur(accueil)).map_err(|e| format!("{accueil} : {e}"));
        let _ = tx.send(b.and(acc));
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe fn tray(hwnd: HWND, op: u32) {
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        // Icône n° 1 de l'exe (posée par winresource), à la petite taille de la zone de notification
        // (16, 20 ou 24 px selon l'échelle : chaque taille est dessinée dans l'ico), sinon l'icône générique.
        let t = GetSystemMetrics(SM_CXSMICON);
        nid.hIcon = LoadImageW(GetModuleHandleW(std::ptr::null()), 1 as _, IMAGE_ICON, t, t, LR_SHARED) as HICON;
        if nid.hIcon.is_null() {
            nid.hIcon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
        }
        let [b, a] = textes();
        let n = nid.szTip.len() - 1; // garde le zéro final
        for (d, s) in nid.szTip[..n].iter_mut().zip(infobulle(&b, &a).encode_utf16()) {
            *d = s;
        }
        Shell_NotifyIconW(op, &nid);
    }
}

/// Échelle de la fenêtre (× 1000), donnée par la boucle principale : la zone de la barre se
/// calcule ici comme dans `main::position`.
pub static ECHELLE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Écran sous la souris (rcMonitor).
fn moniteur() -> Option<RECT> {
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        (GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi) != 0).then_some(mi.rcMonitor)
    }
}

/// Zone de la fenêtre de la barre (taille maximale) sur l'écran sous la souris.
pub fn zone_barre() -> Option<(i32, i32, u32, u32)> {
    let k = ECHELLE.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1000.0;
    if k <= 0.0 {
        return None;
    }
    let r = moniteur()?;
    Some(crate::zone_barre((r.left, r.top), ((r.right - r.left) as u32, (r.bottom - r.top) as u32), k))
}

/// Capture de l'écran sous la souris.
fn capturer() -> Option<crate::capture::Capture> {
    let r = moniteur()?;
    crate::capture::Capture::ecran(r.left, r.top, (r.right - r.left) as u32, (r.bottom - r.top) as u32)
}

/// Accueil ouvert directement (raccourci de l'accueil, menu de l'icône).
fn accueil_direct() {
    // l'écran est lu tout de suite (la fenêtre n'apparaît qu'après, en fondu depuis 0)
    if unsafe { GetForegroundWindow() } as isize != BARRE.load(std::sync::atomic::Ordering::Relaxed) {
        std::thread::spawn(|| {
            if let Some(c) = capturer() {
                send(Fond::Ecran(c));
            }
        });
    }
    afficher(true);
}

/// Lit la sélection de l'app au premier plan (UI Automation) en laissant au plus 35 ms
/// avant d'ouvrir la barre : après, la barre a le focus et la sélection n'est plus lisible.
fn afficher(accueil: bool) {
    let fg = unsafe { GetForegroundWindow() } as isize;
    if fg == 0 || fg == BARRE.load(std::sync::atomic::Ordering::Relaxed) {
        send(Fond::Afficher { sel: None, accueil, capture: None });
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let s = crate::uia::selected_text();
        let _ = tx.send(s);
    });
    let t0 = std::time::Instant::now();
    let capture = if accueil { None } else { zone_barre().and_then(|z| crate::capture::Capture::ecran(z.0, z.1, z.2, z.3)) };
    match rx.recv_timeout(Duration::from_millis(35).saturating_sub(t0.elapsed())) {
        Ok(sel) => send(Fond::Afficher { sel, accueil, capture }),
        Err(_) => {
            send(Fond::Afficher { sel: None, accueil, capture });
            std::thread::spawn(move || {
                if let Ok(Some(s)) = rx.recv_timeout(Duration::from_millis(400)) {
                    send(Fond::Selection(s));
                }
            });
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if Some(&msg) == TASKBAR_CREATED.get() {
            tray(hwnd, NIM_ADD); // Explorer a redémarré : on remet l'icône
            return 0;
        }
        match msg {
            WM_HOTKEY if wp as i32 == ID_HOTKEY => {
                afficher(false);
                0
            }
            WM_HOTKEY if wp as i32 == ID_ACCUEIL => {
                accueil_direct();
                0
            }
            WM_RACCOURCI => {
                let cible = if lp as i32 == ID_ACCUEIL { Cible::Accueil } else { Cible::Barre };
                send(Fond::Raccourci(cible, prendre(hwnd, cible.id(), wp)));
                tray(hwnd, NIM_MODIFY); // infobulle à jour
                0
            }
            WM_SUSPENDRE => {
                let t = TENUS.lock().map(|t| *t).unwrap_or_default();
                for (id, v) in [(ID_HOTKEY, t[0]), (ID_ACCUEIL, t[1])] {
                    UnregisterHotKey(hwnd, id);
                    if wp == 0 && v != 0 {
                        RegisterHotKey(hwnd, id, (v >> 16) as u32 | MOD_NOREPEAT, (v & 0xFFFF) as u32);
                    }
                }
                0
            }
            WM_TRAY => {
                match lp as u32 {
                    WM_LBUTTONUP => send(Fond::Afficher { sel: None, accueil: false, capture: None }),
                    WM_RBUTTONUP | WM_CONTEXTMENU => menu(hwnd),
                    _ => {}
                }
                0
            }
            WM_DESTROY => {
                tray(hwnd, NIM_DELETE);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

unsafe fn menu(hwnd: HWND) {
    unsafe {
        let m = CreatePopupMenu();
        let [b, a] = textes();
        AppendMenuW(m, MF_STRING, CMD_OUVRIR, w(&libelle(tr!("Ouvrir"), &b)).as_ptr());
        AppendMenuW(m, MF_STRING, CMD_ACCUEIL, w(&libelle(tr!("Accueil"), &a)).as_ptr());
        let chk = if autostart_on() { MF_CHECKED } else { MF_UNCHECKED };
        AppendMenuW(m, MF_STRING | chk, CMD_DEMARRAGE, w(tr!("Démarrer avec Windows")).as_ptr());
        if let Some(v) = DISPO.lock().ok().and_then(|d| d.clone()) {
            AppendMenuW(m, MF_STRING, CMD_MAJ, w(&tr!("Mettre à jour ({v})", v = v)).as_ptr());
        }
        AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(m, MF_STRING, CMD_QUITTER, w(tr!("Quitter")).as_ptr());
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd); // exigé pour que le menu se ferme en cliquant ailleurs
        let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, std::ptr::null()) as usize;
        DestroyMenu(m);
        match cmd {
            CMD_OUVRIR => send(Fond::Afficher { sel: None, accueil: false, capture: None }),
            CMD_ACCUEIL => accueil_direct(),
            CMD_DEMARRAGE => {
                let on = !autostart_on();
                let _ = autostart_set(on);
                send(Fond::Demarrage(on));
            }
            CMD_MAJ => send(Fond::MiseAJour),
            CMD_QUITTER => send(Fond::Quitter),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Démarrage avec Windows : HKCU\Software\Microsoft\Windows\CurrentVersion\Run, valeur « Lanceur ».
// ---------------------------------------------------------------------------------------------

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

fn run_value() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\" --fond", exe.display()))
}

fn read_run() -> Option<String> {
    unsafe {
        let mut buf = [0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        let r = RegGetValueW(HKEY_CURRENT_USER, w(RUN).as_ptr(), w("Lanceur").as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as *mut c_void, &mut len);
        if r != 0 {
            return None;
        }
        let n = (len as usize / 2).saturating_sub(1);
        Some(String::from_utf16_lossy(&buf[..n.min(buf.len())]))
    }
}

pub fn autostart_on() -> bool {
    read_run().is_some()
}

/// Écrit ou retire l'entrée Run. Ne réécrit que si la valeur change (exe déplacé).
pub fn autostart_set(on: bool) -> Result<(), String> {
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w(RUN).as_ptr(), 0, KEY_SET_VALUE | KEY_QUERY_VALUE, &mut key) != 0 {
            return Err(tr!("clé Run inaccessible").into());
        }
        let r = if on {
            let v = run_value().ok_or_else(|| tr!("chemin de l'exe inconnu").to_string())?;
            if read_run().as_deref() == Some(v.as_str()) {
                0
            } else {
                let data = w(&v);
                RegSetValueExW(key, w("Lanceur").as_ptr(), 0, REG_SZ, data.as_ptr() as *const u8, (data.len() * 2) as u32)
            }
        } else {
            let r = RegDeleteValueW(key, w("Lanceur").as_ptr());
            if r == ERROR_FILE_NOT_FOUND { 0 } else { r }
        };
        RegCloseKey(key);
        if r == 0 { Ok(()) } else { Err(tr!("registre : erreur {code}", code = r)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infobulle_suit_les_raccourcis() {
        assert_eq!(infobulle("Alt+Espace", "Alt+Maj+Espace"), "Launcher (Alt+Espace)\nAccueil (Alt+Maj+Espace)");
        assert_eq!(infobulle("Ctrl+Alt+K", "Win+Maj+Espace"), "Launcher (Ctrl+Alt+K)\nAccueil (Win+Maj+Espace)");
        assert_eq!(infobulle("", ""), "Launcher");
        assert_eq!(libelle("Ouvrir", "Ctrl+Alt+K"), "Ouvrir (Ctrl+Alt+K)");
        assert_eq!(libelle("Accueil", ""), "Accueil");
        // changement dans l'éditeur → texte retenu pour l'icône (fenêtre du fond absente en test)
        changer_raccourci(Cible::Barre, "Ctrl+Alt+K");
        changer_raccourci(Cible::Accueil, " Win+Maj+Espace ");
        let [b, a] = textes();
        assert_eq!(infobulle(&b, &a), "Launcher (Ctrl+Alt+K)\nAccueil (Win+Maj+Espace)");
        assert!(infobulle(&b, &a).encode_utf16().count() < 128, "tient dans szTip");
        // l'ancien réglage Win+… reste un raccourci global valable
        assert_eq!(analyser("Win+Maj+Espace"), Some((MOD_WIN | MOD_SHIFT, VK_SPACE as u32)));
    }
}
