//! Le vrai système des espaces : fenêtres d'applications, écrans, programmes, adresses. Seulement
//! des appels Win32 ordinaires (lister, déplacer, `WM_CLOSE`) : aucune injection, aucun droit admin.
use crate::espace::{Ecran, EtatFen, Fenetre, Rect, Systeme};
use crate::sysw;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub struct Reel;

struct Collecte(Vec<Fenetre>);

fn rect(r: RECT) -> Rect {
    Rect { x: r.left, y: r.top, l: r.right - r.left, h: r.bottom - r.top }
}

fn titre(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe extern "system" fn par_fenetre(h: HWND, lp: LPARAM) -> i32 {
    unsafe {
        let c = &mut *(lp as *mut Collecte);
        if IsWindowVisible(h) == 0 || !GetWindow(h, GW_OWNER).is_null() || GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_TOOLWINDOW as isize != 0 {
            return 1;
        }
        let mut cache = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut cache as *mut _ as *mut _, 4);
        if cache != 0 {
            return 1;
        }
        let t = titre(h);
        if t.trim().is_empty() {
            return 1;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        let Some(exe) = sysw::exe_of(pid) else { return 1 };
        let mut p: WINDOWPLACEMENT = std::mem::zeroed();
        p.length = size_of::<WINDOWPLACEMENT>() as u32;
        GetWindowPlacement(h, &mut p);
        let etat = if p.showCmd == SW_SHOWMAXIMIZED as u32 { EtatFen::Max } else if IsIconic(h) != 0 { EtatFen::Min } else { EtatFen::Normal };
        // Maximisée : la place « normale » ; sinon la place réelle.
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(h, &mut r);
        let place = if etat == EtatFen::Max { rect(p.rcNormalPosition) } else { rect(r) };
        c.0.push(Fenetre { h: h as isize, pid, exe: exe.to_string_lossy().into_owned(), titre: t, rect: place, etat });
        1
    }
}

unsafe extern "system" fn par_ecran(m: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> i32 {
    unsafe {
        let v = &mut *(lp as *mut Vec<Ecran>);
        let mut i: MONITORINFOEXW = std::mem::zeroed();
        i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(m, &mut i as *mut _ as *mut MONITORINFO) != 0 {
            let n = i.szDevice.iter().position(|&c| c == 0).unwrap_or(i.szDevice.len());
            v.push(Ecran { nom: String::from_utf16_lossy(&i.szDevice[..n]), zone: rect(i.monitorInfo.rcWork), primaire: i.monitorInfo.dwFlags & 1 != 0 });
        }
        1
    }
}

/// `npm` → `npm.cmd` : cherche le programme dans le PATH avec les extensions de Windows.
fn resoudre(exe: &str) -> PathBuf {
    let p = Path::new(exe);
    if p.extension().is_some() || exe.contains(['\\', '/']) {
        return p.to_path_buf();
    }
    let ext = ["exe", "cmd", "bat"];
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|v| std::env::split_paths(&v).collect::<Vec<_>>())
        .find_map(|d| ext.iter().map(|e| d.join(format!("{exe}.{e}"))).find(|c| c.is_file()))
        .unwrap_or_else(|| p.to_path_buf())
}

impl Systeme for Reel {
    fn fenetres(&self) -> Vec<Fenetre> {
        let mut c = Collecte(vec![]);
        unsafe { EnumWindows(Some(par_fenetre), &mut c as *mut _ as LPARAM) };
        c.0
    }

    fn ecrans(&self) -> Vec<Ecran> {
        let mut v: Vec<Ecran> = vec![];
        unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(par_ecran), &mut v as *mut _ as LPARAM) };
        v
    }

    fn lancer(&self, exe: &str, args: &[String], dossier: Option<&str>) -> Result<(), String> {
        let mut c = std::process::Command::new(resoudre(exe));
        c.args(args).creation_flags(0x0800_0000).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        if let Some(d) = dossier.filter(|d| Path::new(d).is_dir()) {
            c.current_dir(d);
        }
        c.spawn().map(|_| ()).map_err(|e| e.to_string())
    }

    fn url(&self, url: &str) -> Result<(), String> {
        sysw::open(url, None, None)
    }

    fn placer(&self, h: isize, r: Rect, etat: EtatFen) -> Result<(), String> {
        let h = h as HWND;
        unsafe {
            if IsIconic(h) != 0 || IsZoomed(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            // Deux fois : entre écrans de densités différentes, Windows redimensionne au passage.
            for _ in 0..2 {
                if SetWindowPos(h, std::ptr::null_mut(), r.x, r.y, r.l, r.h, SWP_NOZORDER | SWP_NOACTIVATE) == 0 {
                    return Err("déplacement refusé (fenêtre d'une appli élevée ?)".into());
                }
            }
            if etat == EtatFen::Max {
                ShowWindow(h, SW_MAXIMIZE);
            }
        }
        Ok(())
    }

    fn fermer(&self, h: isize) -> Result<(), String> {
        // WM_CLOSE : l'appli décide (elle peut demander d'enregistrer). Jamais de TerminateProcess.
        if unsafe { PostMessageW(h as HWND, WM_CLOSE, 0, 0) } == 0 { Err("fermeture refusée".into()) } else { Ok(()) }
    }

    fn cli(&self, exe: &str, args: &[&str]) -> Result<(i32, String), String> {
        sysw::run_capture(Path::new(exe), args, Duration::from_secs(20))
    }

    fn ecoute(&self, port: u16) -> bool {
        !sysw::listeners(port).is_empty()
    }

    fn attendre(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lecture_seule_des_ecrans_et_des_fenetres() {
        // Rien n'est déplacé ni fermé : on lit seulement. Les titres ne sont ni affichés ni journalisés.
        let ecrans = Reel.ecrans();
        assert!(ecrans.iter().any(|e| e.primaire) && ecrans.iter().all(|e| e.zone.l > 0 && e.zone.h > 0 && !e.nom.is_empty()));
        let ws = Reel.fenetres();
        eprintln!("{} écran(s), {} fenêtre(s)", ecrans.len(), ws.len());
        assert!(ws.iter().all(|w| w.h != 0 && !w.exe.is_empty() && !w.titre.trim().is_empty()));
    }

    #[test]
    fn programmes_cherches_dans_le_path() {
        assert!(resoudre("cmd").to_string_lossy().to_lowercase().ends_with("cmd.exe"));
        assert_eq!(resoudre(r"C:\x\y.exe"), PathBuf::from(r"C:\x\y.exe"));
    }
}
