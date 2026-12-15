#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod calc;
mod espace;
mod fenetres;
mod capture;
mod fond;
mod icones;
mod integr;
mod moteur;
#[cfg(feature = "capture")]
mod script;
mod sources;
mod sysw;
mod uia;

use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{Window, WindowId, WindowLevel};

enum Evt {
    Repaint(Instant),
    Fond(fond::Fond),
    /// Message d'un 2e lancement (instance unique).
    Instance(Vec<String>),
}

/// Rendu CPU (comme l'explorateur) : pas de contexte GPU.
struct Gfx {
    window: Rc<Window>,
    egui: egui_winit::State,
    _context: softbuffer::Context<Rc<Window>>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    renderer: EguiSoftwareRender,
}

struct Runner {
    /// Raccourcis globaux suspendus (saisie d'un raccourci dans les réglages).
    suspendu: bool,
    ctx: egui::Context,
    gfx: Option<Gfx>,
    app: Option<app::App>,
    init: Option<(app::Settings, app::Donnees)>,
    next_repaint: Option<Instant>,
    /// Dernier passage de la recherche de mise à jour, barre cachée.
    maj_a: Instant,
    visible: bool,
    /// Heure d'ouverture : mesure (LANCEUR_MESURE) et garde contre une perte de focus immédiate.
    ouvert_a: Option<Instant>,
    mesure: bool,
    hauteur: f32,
    instance: Option<socle::instance::Instance>,
    proxy: winit::event_loop::EventLoopProxy<Evt>,
    /// Mode test : requête à taper puis capture (LANCEUR_REQUETE, LANCEUR_CAPTURE).
    images: u32,
    /// Apparition en cours : début et position finale.
    anim: Option<(Instant, PhysicalPosition<i32>)>,
    /// Raccourci global refusé : affiché à la 1re ouverture.
    erreur: Option<String>,
    /// La fenêtre couvre l'écran (accueil) au lieu d'être la barre.
    plein: bool,
    /// Écran de la dernière ouverture : (position de la barre, origine et taille de l'écran).
    ecran: Option<Ecran>,
    /// Écran entier capturé au raccourci de l'accueil, arrivé avant l'ouverture.
    ecran_attente: Option<capture::Capture>,
    /// Mode test : échelle imposée (`LANCEUR_ECHELLE=1.25` : captures au cadrage des maquettes).
    zoom: f32,
}

/// Position de la fenêtre de la barre, origine et taille de l'écran (pixels physiques).
#[derive(Clone, Copy)]
struct Ecran {
    barre: PhysicalPosition<i32>,
    origine: PhysicalPosition<i32>,
    taille: PhysicalSize<u32>,
}

fn hwnd(w: &Window) -> isize {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match w.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

/// Ni coins arrondis ni liseré de DWM : la fenêtre montre le bureau capturé autour de la barre,
/// qui dessine elle-même ses coins, son ombre et son reflet (maquette A).
fn dwm(h: isize) {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute};
    let coin = DWMWCP_DONOTROUND;
    let couleur: u32 = DWMWA_COLOR_NONE;
    unsafe {
        DwmSetWindowAttribute(h as _, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &coin as *const _ as _, 4);
        DwmSetWindowAttribute(h as _, DWMWA_BORDER_COLOR as u32, &couleur as *const _ as _, 4);
    }
}

/// Opacité de la fenêtre (fenêtre « layered » pendant l'animation, normale ensuite).
fn opacite(h: isize, a: Option<u8>) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongPtrW, WS_EX_LAYERED};
    unsafe {
        let ex = GetWindowLongPtrW(h as _, GWL_EXSTYLE);
        match a {
            Some(a) => {
                SetWindowLongPtrW(h as _, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
                SetLayeredWindowAttributes(h as _, 0, a, LWA_ALPHA);
            }
            None => {
                SetWindowLongPtrW(h as _, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize));
            }
        }
    }
}

/// Durée de l'apparition (fondu ; sans glissement : le bureau capturé autour ne doit pas bouger).
const ANIM_MS: f32 = 110.0;

/// Fenêtre de la barre à sa hauteur maximale (pixels physiques) sur un écran d'origine `o`
/// et de taille `t`, à l'échelle `k` : centrée, la barre à 150 / 800 de la hauteur.
pub fn zone_barre(o: (i32, i32), t: (u32, u32), k: f64) -> (i32, i32, u32, u32) {
    let marge = (app::MARGE as f64 * k).round() as i32;
    let (fw, fh) = app::fenetre_max();
    let x = o.0 + ((t.0 as f64 - app::LARGEUR as f64 * k) / 2.0) as i32 - marge;
    let y = o.1 + (t.1 as f64 * 0.1875) as i32 - marge;
    (x, y, (fw as f64 * k).round() as u32, (fh as f64 * k).round() as u32)
}

/// Échelle de la fenêtre : celle de l'écran (× échelle de test).
fn echelle(w: &Window, zoom: f32) -> f64 {
    w.scale_factor() * zoom as f64
}

fn physique(w: &Window, zoom: f32, (lw, lh): (f32, f32)) -> PhysicalSize<u32> {
    let s = echelle(w, zoom);
    PhysicalSize::new((lw as f64 * s).round() as u32, (lh as f64 * s).round() as u32)
}

/// Écran sous la souris (l'utilisateur regarde là), barre à 150 / 800 de la hauteur (maquette) ; la fenêtre
/// commence `MARGE` avant la barre (le bureau capturé autour).
fn position(w: &Window, zoom: f32) -> Option<Ecran> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut pt = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut pt) };
    let mons: Vec<_> = w.available_monitors().collect();
    let m = mons
        .iter()
        .find(|m| {
            let (p, s) = (m.position(), m.size());
            pt.x >= p.x && pt.y >= p.y && pt.x < p.x + s.width as i32 && pt.y < p.y + s.height as i32
        })
        .cloned()
        .or_else(|| w.primary_monitor())?;
    let (p, mut s) = (m.position(), m.size());
    // mode test : écran imaginaire (`LANCEUR_ECRAN=1600x1000`), au cadrage des maquettes
    if let Some((w, h)) = std::env::var("LANCEUR_ECRAN").ok().filter(|_| socle::testmode::enabled()).and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))) {
        s = PhysicalSize::new(w, h);
    }
    let z = zone_barre((p.x, p.y), (s.width, s.height), m.scale_factor() * zoom as f64);
    Some(Ecran { barre: PhysicalPosition::new(z.0, z.1), origine: p, taille: s })
}

impl Runner {
    fn afficher(&mut self, sel: Option<String>, accueil: bool, deja: Option<capture::Capture>) {
        let zoom = self.zoom;
        let (Some(gfx), Some(app)) = (self.gfx.as_ref(), self.app.as_mut()) else { return };
        if self.visible {
            if sel.is_some() {
                app.set_selection(sel.unwrap_or_default());
            }
            gfx.window.focus_window();
            return;
        }
        self.ouvert_a = Some(Instant::now());
        app.ouvrir(sel);
        let ecran = position(&gfx.window, zoom);
        if let Some(e) = ecran {
            app.vitre = app::Vitre { ox: e.barre.x - e.origine.x, oy: e.barre.y - e.origine.y, mw: e.taille.width, mh: e.taille.height };
            self.ecran = Some(e);
            // le bureau derrière la fenêtre de la barre (taille maximale), pris fenêtre cachée ;
            // l'écran entier suit sur un thread (accueil)
            let t0 = Instant::now();
            let zone = zone_barre((e.origine.x, e.origine.y), (e.taille.width, e.taille.height), echelle(&gfx.window, zoom));
            let ecran = (e.origine.x, e.origine.y, e.taille.width, e.taille.height);
            if accueil {
                // la fenêtre couvrira l'écran : il a été capturé au raccourci (fond) ; en test,
                // la fausse capture arrive de la même façon
                app.poser_capture(None, zone, ecran);
                match self.ecran_attente.take() {
                    Some(c) => app.recevoir_ecran(c),
                    None if socle::testmode::enabled() => {
                        let p = self.proxy.clone();
                        std::thread::spawn(move || {
                            if let Some(c) = capture::prendre(ecran, ecran) {
                                let _ = p.send_event(Evt::Fond(fond::Fond::Ecran(c)));
                            }
                        });
                    }
                    None => {}
                }
            } else if let Some(c) = deja.filter(|c| (c.x, c.y, c.w, c.h) == zone).or_else(|| capture::prendre(zone, ecran)) {
                app.poser_capture(Some(c), zone, ecran);
            }
            if self.mesure {
                eprintln!("capture de l'écran : {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0);
            }
        }
        if accueil {
            app.ouvrir_accueil();
        }
        // pas d'attente : la 1re image a un voile (ou le dernier verre de l'accueil), le verre
        // frais arrive ~10 ms après, pendant le fondu d'apparition
        app.attendre_verre(std::time::Duration::ZERO);
        if self.mesure && let Some(t) = self.ouvert_a {
            eprintln!("verre attendu : {:.1} ms après l'ouverture", t.elapsed().as_secs_f64() * 1000.0);
        }
        let h = app.hauteur();
        self.hauteur = h;
        dwm(hwnd(&gfx.window));
        let pos = ecran.map(|e| if accueil { e.origine } else { e.barre });
        let taille = match ecran {
            Some(e) if accueil => e.taille,
            _ => physique(&gfx.window, zoom, app.taille_fenetre()),
        };
        let _ = gfx.window.request_inner_size(taille);
        if let Some(p) = pos {
            gfx.window.set_outer_position(p);
        }
        self.plein = accueil;
        if socle::testmode::enabled() {
            socle::testmode::hide(hwnd(&gfx.window)); // opacité 0, sans activation, avant d'apparaître
            gfx.window.set_visible(true);
        } else {
            // La saisie marche dès la 1re image : l'animation ne fait que l'habiller.
            opacite(hwnd(&gfx.window), Some(0));
            gfx.window.set_visible(true);
            gfx.window.focus_window();
            self.anim = pos.map(|p| (Instant::now(), p));
            if pos.is_none() {
                opacite(hwnd(&gfx.window), None);
            }
        }
        self.visible = true;
        gfx.window.request_redraw();
    }

    fn cacher(&mut self) {
        if let Some(g) = &self.gfx {
            g.window.set_visible(false);
            if self.anim.take().is_some() {
                opacite(hwnd(&g.window), None);
            }
        }
        self.visible = false;
        self.plein = false;
        self.ecran_attente = None;
        if std::mem::take(&mut self.suspendu) {
            fond::suspendre(false);
        }
        self.ctx.data_mut(|d| d.remove::<usize>(app::id_raccourcis()));
        if let Some(app) = self.app.as_mut() {
            app.cacher = false;
            app.retour_barre();
            app.oublier_capture();
            app.flush();
        }
    }

    /// Barre ↔ accueil : la même fenêtre change de taille (jamais recréée).
    fn geometrie(&mut self) {
        let (Some(gfx), Some(app), Some(e)) = (self.gfx.as_ref(), self.app.as_mut(), self.ecran) else { return };
        if self.anim.take().is_some() && !socle::testmode::enabled() {
            opacite(hwnd(&gfx.window), None);
        }
        app.attendre_verre(std::time::Duration::ZERO);
        if app.accueil {
            gfx.window.set_outer_position(e.origine);
            let _ = gfx.window.request_inner_size(e.taille);
        } else {
            self.hauteur = app.hauteur();
            gfx.window.set_outer_position(e.barre);
            let _ = gfx.window.request_inner_size(physique(&gfx.window, self.zoom, app.taille_fenetre()));
        }
        self.plein = app.accueil;
        if !socle::testmode::enabled() {
            gfx.window.focus_window();
        }
        gfx.window.request_redraw();
    }

    fn paint(&mut self, el: &ActiveEventLoop) {
        let (Some(gfx), Some(app)) = (self.gfx.as_mut(), self.app.as_mut()) else { return };
        let size = gfx.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
        if self.mesure && let Some(t0) = T0.get() {
            eprintln!("image à {:.0} ms", t0.elapsed().as_secs_f64() * 1000.0);
        }
        let mut raw = gfx.egui.take_egui_input(&gfx.window);
        socle::testmode::prepare_input(&mut raw);
        #[cfg(feature = "capture")]
        script::touches(&mut raw);
        let tm = Instant::now();
        let out = self.ctx.run_ui(raw, |ui| {
            app.tick();
            if self.visible {
                app.handle_keys();
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| app.draw(ui));
            }
        });
        gfx.egui.handle_platform_output(&gfx.window, out.platform_output);
        if let Some((c, r)) = app.raccourci_change.take() {
            fond::changer_raccourci(c, &r);
        }
        if app.en_capture != self.suspendu {
            self.suspendu = app.en_capture;
            fond::suspendre(self.suspendu);
        }
        if self.visible {
            let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point);
            if gfx.surface.resize(w, h).is_ok() && let Ok(mut buf) = gfx.surface.buffer_mut() {
                let t1 = Instant::now();
                app.composer(&mut buf, w.get() as usize, h.get() as usize);
                let t2 = Instant::now();
                {
                    let px: &mut [[u8; 4]] = bytemuck::cast_slice_mut(&mut buf[..]);
                    let mut target = BufferMutRef::new(px, w.get() as usize, h.get() as usize);
                    gfx.renderer.render(&mut target, &prims, &out.textures_delta, out.pixels_per_point);
                }
                let t3 = Instant::now();
                let _ = buf.present();
                if self.mesure {
                    let ms = |a: Instant, b: Instant| (b - a).as_secs_f64() * 1000.0;
                    eprintln!("image {}x{} : egui {:.1} ms, fond {:.1} ms, rendu {:.1} ms, présentation {:.1} ms", w, h, ms(tm, t1), ms(t1, t2), ms(t2, t3), ms(t3, Instant::now()));
                }
            }
            if let Some((t0, p)) = self.anim {
                let t = (t0.elapsed().as_secs_f32() * 1000.0 / ANIM_MS).min(1.0);
                let e = 1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t); // ease-out
                let h = hwnd(&gfx.window);
                if t >= 1.0 {
                    gfx.window.set_outer_position(p);
                    opacite(h, None);
                    self.anim = None;
                } else {
                    opacite(h, Some((e * 255.0) as u8));
                    gfx.window.request_redraw();
                }
            }
            if self.mesure && let Some(t) = self.ouvert_a.take() {
                eprintln!("ouverture : {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
                if self.images == 0 && let Some(t0) = T0.get() {
                    eprintln!("premiere image : {:.1} ms depuis le lancement", t0.elapsed().as_secs_f64() * 1000.0);
                }
            }
        }
        if self.visible && app.accueil != self.plein {
            self.geometrie();
            return;
        }
        // La hauteur suit le nombre de résultats.
        let hh = app.hauteur();
        if self.visible && !self.plein && (hh - self.hauteur).abs() > 0.5 {
            self.hauteur = hh;
            let _ = gfx.window.request_inner_size(physique(&gfx.window, self.zoom, app.taille_fenetre()));
            gfx.window.request_redraw();
        }
        // Bande-annonce : `LANCEUR_SCRIPT` rejoue des états, une image par état (voir script.rs).
        #[cfg(feature = "capture")]
        if socle::testmode::enabled() && self.visible && script::actif() {
            if let (Some(f), Some(e)) = (script::bureau(), self.ecran) {
                let z = (e.origine.x, e.origine.y, e.taille.width, e.taille.height);
                if let Some(c) = capture::prendre(z, z) {
                    let px: Vec<u8> = c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
                    let _ = image::save_buffer(&f, &px, c.w, c.h, image::ColorType::Rgb8);
                }
            }
            match script::suivant() {
                script::Pas::Attendre => gfx.window.request_redraw(),
                script::Pas::Requete(q) => {
                    app.taper(&q);
                    gfx.window.request_redraw();
                }
                script::Pas::Image(f) => {
                    if let Some((w, h, px)) = socle::testmode::capture(hwnd(&gfx.window)) {
                        let _ = image::save_buffer(&f, &px, w, h, image::ColorType::Rgba8);
                        let o = self.ecran.map_or((0, 0), |e| (e.barre.x - e.origine.x, e.barre.y - e.origine.y));
                        eprintln!("image {} {} {} {w} {h}", f.display(), o.0, o.1);
                    }
                    gfx.window.request_redraw();
                }
                script::Pas::Fin => app.quitter = true,
            }
        }
        // Mode test : `LANCEUR_CAPTURE=f.png` capture la barre invisible puis quitte.
        if socle::testmode::enabled() && self.visible {
            self.images += 1;
            let attente = std::env::var("LANCEUR_ATTENTE").ok().and_then(|x| x.parse().ok()).unwrap_or(0u64);
            let pret = T0.get().is_some_and(|t| t.elapsed().as_millis() as u64 >= attente);
            // Sans capture demandée, rien ne redemande d'image : le CPU au repos se mesure ainsi.
            if let Some(f) = std::env::var_os("LANCEUR_CAPTURE") {
                if self.images > 6 && pret {
                    if let Some((w, h, px)) = socle::testmode::capture(hwnd(&gfx.window)) {
                        let _ = image::save_buffer(std::path::Path::new(&f), &px, w, h, image::ColorType::Rgba8);
                    }
                    app.quitter = true;
                } else {
                    gfx.window.request_redraw();
                }
            }
        }
        if app.quitter {
            app.flush();
            el.exit();
            return;
        }
        if app.cacher {
            self.cacher();
            #[cfg(feature = "capture")]
            if script::actif() {
                if script::rouvrir() {
                    self.afficher(None, false, None);
                } else {
                    el.exit();
                }
            }
        }
    }
}

/// La barre se cache quand elle perd le focus, sauf en test et pendant la pipette (elle prend le focus).
fn cache_sur_perte_de_focus(visible: bool, test: bool, pipette: bool) -> bool {
    visible && !test && !pipette
}

impl ApplicationHandler<Evt> for Runner {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes()
            .with_title("Launcher")
            .with_inner_size(LogicalSize::new(app::LARGEUR + 2.0 * app::MARGE, 200.0))
            .with_decorations(false)
            .with_resizable(false)
            .with_visible(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_skip_taskbar(true)
            .with_undecorated_shadow(false)
            .with_window_icon(window_icon());
        // Règle n° 0 : en test, jamais de fenêtre active (ShowWindow ne doit pas voler le focus).
        if socle::testmode::enabled() {
            attrs = attrs.with_active(false);
        }
        let Ok(window) = el.create_window(attrs) else {
            el.exit();
            return;
        };
        let window = Rc::new(window);
        fond::BARRE.store(hwnd(&window), std::sync::atomic::Ordering::Relaxed);
        let (Ok(context), egui) = (
            softbuffer::Context::new(window.clone()),
            egui_winit::State::new(self.ctx.clone(), egui::ViewportId::ROOT, &*window, Some(window.scale_factor() as f32), None, Some(8192)),
        ) else {
            el.exit();
            return;
        };
        let Ok(surface) = softbuffer::Surface::new(&context, window.clone()) else {
            el.exit();
            return;
        };
        self.gfx = Some(Gfx { window, egui, _context: context, surface, renderer: EguiSoftwareRender::new(ColorFieldOrder::Bgra) });
        if let Some((s, d)) = self.init.take() {
            let mut a = app::App::new(&self.ctx, s, d);
            a.zoom_barre = self.zoom;
            if let Some(g) = &self.gfx {
                fond::ECHELLE.store((echelle(&g.window, self.zoom) * 1000.0) as u32, std::sync::atomic::Ordering::Relaxed);
            }
            self.ctx.set_zoom_factor(self.zoom);
            if let Some(e) = self.erreur.take() {
                a.erreur(e);
            }
            if let Some(g) = &self.gfx {
                dwm(hwnd(&g.window));
                // Fond d'une image choisie préparé dès maintenant (thread) : prêt à la 1re ouverture.
                if let Some(e) = position(&g.window, self.zoom) {
                    a.vitre = app::Vitre { ox: e.barre.x - e.origine.x, oy: e.barre.y - e.origine.y, mw: e.taille.width, mh: e.taille.height };
                    a.precharger();
                }
            }
            self.app = Some(a);
            let p = std::sync::Mutex::new(self.proxy.clone());
            if let Some(a) = self.app.as_mut() {
                a.maj_reveil(move || {
                    if let Ok(p) = p.lock() {
                        let _ = p.send_event(Evt::Repaint(Instant::now()));
                    }
                });
            }
            // Démarrage caché : la recherche quotidienne part tout de suite.
            if self.app.as_mut().is_some_and(|a| a.maj_debut()) {
                el.exit();
                return;
            }
        }
        if let Some(inst) = self.instance.take() {
            let p = self.proxy.clone();
            inst.listen(move |args| {
                let _ = p.send_event(Evt::Instance(args));
            });
        }
        // La barre démarre cachée : être arrivé ici vaut « la nouvelle version marche ». Sans cet
        // appel, le socle remettrait l'ancienne au 3e lancement.
        socle::update::confirm_started();
        // Mode test : ouvre la barre invisible avec une requête, pour la capture.
        if socle::testmode::enabled() {
            let accueil = std::env::var_os("LANCEUR_ACCUEIL").is_some();
            self.afficher(None, accueil, None);
            if let Some(app) = self.app.as_mut() {
                if std::env::var("LANCEUR_ACCUEIL").as_deref() == Ok("apparence") {
                    app.ouvrir_apparence();
                }
                if let Ok(q) = std::env::var("LANCEUR_REQUETE") {
                    app.taper(&q);
                }
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(gfx) = self.gfx.as_mut() else { return };
        let resp = gfx.egui.on_window_event(&gfx.window, &event);
        match event {
            WindowEvent::CloseRequested => self.cacher(),
            WindowEvent::Focused(false) if cache_sur_perte_de_focus(self.visible, socle::testmode::enabled(), socle::theme::pipette::ouverte()) => self.cacher(),
            WindowEvent::RedrawRequested => self.paint(el),
            _ if resp.repaint => gfx.window.request_redraw(),
            _ => {}
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, e: Evt) {
        match e {
            Evt::Repaint(t) => {
                // Mise à jour finie pendant que la barre est cachée : personne ne dessine, on ferme ici.
                if !self.visible && self.app.as_mut().is_some_and(|a| a.maj_debut()) {
                    el.exit();
                    return;
                }
                if t <= Instant::now() {
                    if let Some(g) = &self.gfx {
                        g.window.request_redraw();
                    }
                } else {
                    self.next_repaint = Some(self.next_repaint.map_or(t, |n| n.min(t)));
                }
            }
            Evt::Fond(fond::Fond::Afficher { sel, accueil, capture }) => {
                if self.visible && (sel.is_none() || accueil) {
                    // Alt+Espace une 2e fois : l'accueil plein écran ; une 3e fois : referme.
                    // Raccourci de l'accueil : ouvre l'accueil, ou le referme s'il est affiché.
                    match self.app.as_mut() {
                        Some(app) if !app.accueil => {
                            app.ouvrir_accueil();
                            if let Some(g) = &self.gfx {
                                g.window.request_redraw();
                            }
                        }
                        _ => self.cacher(),
                    }
                } else {
                    self.afficher(sel, accueil, capture);
                }
            }
            Evt::Fond(fond::Fond::Ecran(c)) => match self.app.as_mut() {
                Some(app) if self.visible => app.recevoir_ecran(c),
                _ => self.ecran_attente = Some(c),
            },
            Evt::Fond(fond::Fond::Raccourci(c, r)) => {
                if let Some(app) = self.app.as_mut() {
                    app.raccourci_pris(c, r);
                    if let Some(g) = &self.gfx {
                        g.window.request_redraw();
                    }
                }
            }
            Evt::Fond(fond::Fond::Selection(s)) => {
                if let Some(app) = self.app.as_mut().filter(|_| self.visible) {
                    app.set_selection(s);
                    if let Some(g) = &self.gfx {
                        g.window.request_redraw();
                    }
                }
            }
            Evt::Fond(fond::Fond::Demarrage(on)) => {
                if let Some(app) = self.app.as_mut() {
                    app.set_demarrage(on);
                }
            }
            Evt::Fond(fond::Fond::MiseAJour) => {
                if let Some(app) = self.app.as_mut() {
                    app.maj_installer();
                }
            }
            Evt::Fond(fond::Fond::Quitter) => {
                if let Some(app) = self.app.as_mut() {
                    app.flush();
                }
                el.exit();
            }
            Evt::Instance(args) => {
                if let Some(i) = args.iter().position(|a| a == "--action") {
                    let q = args.get(i + 1).cloned().unwrap_or_default();
                    if let Some(app) = self.app.as_mut() {
                        app.action_en_fond(q);
                    }
                } else if !args.iter().any(|a| a == "--fond") {
                    self.afficher(None, false, None);
                }
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        // Barre cachée : la recherche quotidienne de mise à jour n'a que ce passage, une fois par heure.
        if !self.visible && self.maj_a.elapsed() >= HEURE {
            self.maj_a = Instant::now();
            if self.app.as_mut().is_some_and(|a| a.maj_debut()) {
                el.exit();
                return;
            }
        }
        if !self.visible && self.next_repaint.is_none() {
            el.set_control_flow(ControlFlow::WaitUntil(self.maj_a + HEURE));
            return;
        }
        match self.next_repaint {
            Some(t) if t <= Instant::now() => {
                self.next_repaint = None;
                if let Some(g) = &self.gfx {
                    g.window.request_redraw();
                }
                el.set_control_flow(ControlFlow::Wait);
            }
            Some(t) => el.set_control_flow(ControlFlow::WaitUntil(t)),
            None => el.set_control_flow(ControlFlow::Wait),
        }
    }

    fn exiting(&mut self, _el: &ActiveEventLoop) {
        if let Some(app) = self.app.as_mut() {
            app.flush();
        }
    }
}

fn window_icon() -> Option<winit::window::Icon> {
    let img = image::load_from_memory(include_bytes!("../assets/icon64.png")).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    winit::window::Icon::from_rgba(img.into_raw(), w, h).ok()
}

const HEURE: std::time::Duration = std::time::Duration::from_secs(3600);

static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn main() {
    T0.get_or_init(Instant::now);
    let args = socle::update::arguments();
    if socle::testmode::enabled() {
        socle::testmode::low_priority();
    }
    app::init_nom();
    socle::crash::install(app::app(), env!("CARGO_PKG_VERSION"));
    app::langue(""); // langue de Windows en attendant les réglages

    // `Lanceur.exe --action "texte"` : exécute sans interface (Stream Deck). Transmis à l'instance
    // ouverte si elle existe (son index est chaud), sinon fait ici puis quitte.
    if let Some(i) = args.iter().position(|a| a == "--action") {
        let q = args.get(i + 1).cloned().unwrap_or_default();
        if !socle::testmode::enabled() && let socle::instance::Start::Forwarded = socle::instance::start(app::app(), &["--action".into(), q.clone()]) {
            return;
        }
        let mut s = app::Settings::load();
        app::langue(&s.langue);
        let d = app::charger(false);
        let r = app::App::action_directe(&d, &mut s, &q);
        let _ = socle::settings::save(app::ecriture(), &s);
        match r {
            Ok(m) => {
                if let Some(m) = m {
                    println!("{m}");
                }
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(2);
            }
        }
        return;
    }

    socle::update::rollback_on_panic();
    if socle::update::startup() == socle::update::Startup::RolledBack {
        return;
    }
    socle::update::cleanup_old();
    let after_update = socle::update::is_after_update();
    // Déjà lancé : le 2e lancement ouvre la barre de l'instance existante.
    let mut instance = None;
    // Règle n° 0 : une instance de test ne parle jamais à la vraie (elle lui ferait ouvrir la barre).
    let start = if socle::testmode::enabled() { socle::instance::Start::Alone } else { socle::instance::start(app::app(), &args) };
    match start {
        socle::instance::Start::Forwarded if !after_update => return,
        socle::instance::Start::Primary(i) => instance = Some(i),
        _ => {}
    }
    let settings = app::Settings::load();
    app::langue(&settings.langue);
    // Pas depuis un build de dev : Windows relancerait `target\debug` au prochain démarrage.
    if !socle::testmode::enabled() && !cfg!(debug_assertions) {
        let _ = fond::autostart_set(settings.demarrage);
    }
    let donnees = app::charger(false);

    let Ok(event_loop) = EventLoop::<Evt>::with_user_event().build() else { return };
    let proxy = event_loop.create_proxy();
    let ctx = egui::Context::default();
    let p = proxy.clone();
    ctx.set_request_repaint_callback(move |info| {
        let _ = p.send_event(Evt::Repaint(Instant::now() + info.delay));
    });
    let mut erreur = None;
    // Règle n° 0 : en mode test, ni raccourci global ni icône de notification.
    if !socle::testmode::enabled() {
        let p = std::sync::Mutex::new(proxy.clone());
        let rx = fond::start(
            move |f| {
                if let Ok(p) = p.lock() {
                    let _ = p.send_event(Evt::Fond(f));
                }
            },
            settings.raccourci_barre.clone(),
            settings.raccourci_accueil.clone(),
        );
        if let Ok(Err(e)) = rx.recv_timeout(std::time::Duration::from_secs(2)) {
            erreur = Some(e);
        }
    }
    // Copper demande la fermeture (« Tout mettre à jour ») : enregistrer et quitter, sans question.
    if !socle::testmode::enabled() {
        let p = std::sync::Mutex::new(proxy.clone());
        socle::copper::ecouter(move || {
            if let Ok(p) = p.lock() {
                let _ = p.send_event(Evt::Fond(fond::Fond::Quitter));
            }
        });
    }
    let mut runner = Runner {
        ctx,
        gfx: None,
        app: None,
        init: Some((settings, donnees)),
        next_repaint: None,
        maj_a: Instant::now(),
        visible: false,
        ouvert_a: None,
        mesure: std::env::var_os("LANCEUR_MESURE").is_some(),
        hauteur: 0.0,
        instance,
        proxy,
        images: 0,
        anim: None,
        erreur,
        plein: false,
        ecran: None,
        ecran_attente: None,
        suspendu: false,
        zoom: std::env::var("LANCEUR_ECHELLE").ok().and_then(|z| z.parse().ok()).filter(|_| socle::testmode::enabled()).unwrap_or(1.0f32).clamp(0.5, 3.0),
    };
    let _ = event_loop.run_app(&mut runner);
}

#[cfg(test)]
mod tests {
    use super::cache_sur_perte_de_focus as cache;

    #[test]
    fn la_pipette_garde_la_barre_ouverte() {
        assert!(cache(true, false, false));
        assert!(!cache(true, false, true), "la pipette prend le focus : la barre reste");
        assert!(!cache(false, false, false) && !cache(true, true, false));
    }
}
