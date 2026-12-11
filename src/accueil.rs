//! Accueil plein écran : une seule feuille de verre sur le fond d'image flouté, avec la recherche,
//! la date et le résumé de Bilan en tête, puis trois colonnes séparées par des filets fins :
//! « Reprendre » (le dernier lancé en grand, les suivants en liste), « Fréquents » (avec le
//! nombre de lancements), « Projets » et actions. Tout vient de ce que le lanceur sait déjà :
//! apprentissage, jeux et jaquettes, projets, résumé de Bilan. Aucun texte de remplissage.
use super::*;
use crate::sources::Genre;
use egui::{Align2, CornerRadius, Painter, Pos2, Stroke, StrokeKind, UiBuilder};
use socle::icons::Icon;
use socle::theme::{Palette, anim, couleur};

/// Ce que l'accueil montre, calculé à son ouverture.
pub(super) struct Vitrine {
    /// Derniers jeux et apps lancés, avec l'heure.
    reprendre: Vec<(Res, u64)>,
    /// Les plus lancés (hors « Reprendre »), avec leur nombre de lancements.
    frequents: Vec<(Res, u32)>,
    /// Projets : (nom, résultat de `d <nom>`, dernière ouverture).
    projets: Vec<(String, Res, Option<u64>)>,
    /// Veille, mode jeu, verrouiller (si disponibles).
    actions: Vec<Res>,
}

fn cr(r: f32) -> CornerRadius {
    CornerRadius::same(r as u8)
}

/// Touche dessinée (« Maj ↵ ») dont le bord droit est en `pos` (centrée sur `pos.y`). Renvoie sa
/// largeur. Réservée à la ligne active de la liste.
pub(super) fn touche(painter: &Painter, pos: Pos2, s: &str, p: &Palette, c: Color32) -> f32 {
    let g = painter.layout_no_wrap(s.to_string(), FontId::proportional(11.0), c);
    let w = g.size().x + 10.0;
    let x = pos.x - w;
    let r = Rect::from_min_size(pos2(x, pos.y - 9.0), vec2(w, 18.0));
    painter.rect_stroke(r, cr(4.0), Stroke::new(1.0, if c == p.muted { p.border } else { c }), StrokeKind::Inside);
    painter.galley(pos2(r.left() + 5.0, r.center().y - g.size().y / 2.0), g, c);
    w
}

/// Image du résultat en grand pour l'accueil : jaquette 240×360, icône Windows 64 px.
fn en_grand(mut r: Res) -> Res {
    r.img = r.img.map(|k| match (k.strip_prefix("j:"), k.strip_prefix("p:")) {
        (Some(x), _) => format!("J:{x}"),
        (_, Some(x)) => format!("P:{x}"),
        _ => k,
    });
    r
}

/// Heure locale : (jour de la semaine 0 = dimanche, jour, mois 1-12, heure, minute, seconde).
fn heure_locale() -> (u16, u16, u16, u16, u16, u16) {
    let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    (t.wDayOfWeek, t.wDay, t.wMonth, t.wHour, t.wMinute, t.wSecond)
}

fn nom_jour(j: u16) -> &'static str {
    match j {
        0 => tr!("dimanche"),
        1 => tr!("lundi"),
        2 => tr!("mardi"),
        3 => tr!("mercredi"),
        4 => tr!("jeudi"),
        5 => tr!("vendredi"),
        _ => tr!("samedi"),
    }
}

fn nom_mois(m: u16) -> &'static str {
    match m {
        1 => tr!("janvier"),
        2 => tr!("février"),
        3 => tr!("mars"),
        4 => tr!("avril"),
        5 => tr!("mai"),
        6 => tr!("juin"),
        7 => tr!("juillet"),
        8 => tr!("août"),
        9 => tr!("septembre"),
        10 => tr!("octobre"),
        11 => tr!("novembre"),
        _ => tr!("décembre"),
    }
}

/// « hier », « il y a 3 h »…
fn depuis(t: u64) -> String {
    let age = moteur::maintenant().saturating_sub(t);
    match age {
        0..3600 => tr!("il y a {n} min", n = (age / 60).max(1)),
        3600..86_400 => tr!("il y a {n} h", n = age / 3600),
        86_400..172_800 => tr!("hier").into(),
        172_800..1_209_600 => tr!("il y a {n} jours", n = age / 86_400),
        _ => tr!("il y a {n} semaines", n = age / 604_800),
    }
}

fn genre(r: &Res) -> &'static str {
    if r.ico == Ico::Jeu { tr!("Jeu") } else { "App" }
}

impl App {
    /// Calcule le contenu de l'accueil et demande ses images.
    fn faire_vitrine(&mut self) -> Vitrine {
        let usage = &self.s.appris.usage;
        let mut vus: Vec<(&sources::Item, u32, u64)> = self.d.items.iter().filter(|it| it.genre != Genre::Commande).filter_map(|it| usage.get(&it.cible).map(|&(n, t)| (it, n, t))).collect();
        vus.sort_by(|a, b| b.2.cmp(&a.2));
        let reprendre: Vec<(Res, u64)> = vus.iter().take(6).map(|(it, _, t)| (en_grand(moteur::item_res(it)), *t)).collect();
        vus.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)));
        let frequents: Vec<(Res, u32)> = vus.iter().filter(|(it, _, _)| !reprendre.iter().any(|(r, _)| r.cle.as_deref() == Some(it.cible.as_str()))).take(10).map(|(it, n, _)| (en_grand(moteur::item_res(it)), *n)).collect();

        // Projets : les derniers ouverts par « d », complétés par ceux du dossier de dev.
        let mut noms: Vec<(String, Option<u64>)> = usage.iter().filter_map(|(k, &(_, t))| k.strip_prefix("dev:").map(|n| (n.to_string(), Some(t)))).collect();
        noms.sort_by(|a, b| b.1.cmp(&a.1));
        for p in &self.d.projets {
            if let Some(n) = p.file_name().map(|n| n.to_string_lossy().into_owned())
                && !noms.iter().any(|x| x.0 == n)
            {
                noms.push((n, None));
            }
        }
        let projets: Vec<(String, Res, Option<u64>)> = noms.into_iter().filter_map(|(n, t)| self.premier(&format!("d {n}"), &format!("dev:{n}")).map(|r| (n, r, t))).take(8).collect();

        let actions: Vec<Res> = ["cmd:Veille", "cmd:Mode jeu", "cmd:Verrouiller"].iter().filter_map(|k| moteur::commandes(&self.d.apps).into_iter().find(|r| r.cle.as_deref() == Some(*k))).collect();

        for r in reprendre.iter().map(|x| &x.0).chain(frequents.iter().map(|x| &x.0)) {
            if let Some(k) = &r.img
                && !self.icones.contains_key(k)
            {
                self.icones.insert(k.clone(), None);
                let _ = self.tx_ico.send(k.clone());
            }
        }
        Vitrine { reprendre, frequents, projets, actions }
    }

    /// Premier résultat de `q` qui porte la clé `cle`.
    fn premier(&self, q: &str, cle: &str) -> Option<Res> {
        let d = &self.d;
        let cx = moteur::Ctx {
            items: &d.items,
            index: &d.index,
            appris: &self.s.appris,
            taux: &d.taux,
            snippets: &self.s.snippets,
            projets: &d.projets,
            apps: &d.apps,
            sel: None,
            derniere: None,
            asyncs: &self.asyncs,
        };
        moteur::requete(q, &cx).0.into_iter().find(|r| r.cle.as_deref() == Some(cle))
    }

    /// Clic sur une ligne ou une action (une action risquée veut un 2e clic).
    fn lancer(&mut self, r: Res) {
        if r.confirmer && self.confirm_clic != r.cle {
            self.confirm_clic = r.cle.clone();
            self.msg = Some((tr!("Clique encore pour confirmer : {t}", t = r.titre), false));
            return;
        }
        self.confirm_clic = None;
        let a = r.action.clone();
        self.executer(r, a);
    }

    /// Accent tiré de l'image de fond (sauf accent choisi), et la palette qui va avec.
    fn palette_accueil(&self) -> Palette {
        let mut p = *self.hab.palette();
        let image = self.hab.calques().filter(|_| self.hab.avec_image()).and_then(|c| c.accent);
        if let (Some(a), false) = (image, matches!(self.hab.apparence.accent, ModeAccent::Perso(_))) {
            p.accent = a;
            let noir = socle::theme::hex(0x0A0A0C);
            p.on_accent = if couleur::contraste(Color32::WHITE, a) >= couleur::contraste(noir, a) { Color32::WHITE } else { noir };
            p.sel_bg = a.gamma_multiply(if self.hab.sombre() { 0.28 } else { 0.20 });
        }
        p
    }

    /// Icône d'un résultat (texture chargée, sinon icône du socle).
    fn icone_de(&self, ui: &Ui, r: &Res, rc: Rect, p: &Palette) {
        match r.img.as_ref().and_then(|k| self.icones.get(k)).and_then(|t| t.as_ref()) {
            Some(t) => {
                // garde les proportions (jaquette 2:3 dans une case carrée)
                let [w, h] = t.size();
                let k = (rc.width() / w as f32).min(rc.height() / h as f32);
                let r = Rect::from_center_size(rc.center(), vec2(w as f32 * k, h as f32 * k));
                egui::Image::new((t.id(), r.size())).corner_radius(cr(3.0)).paint_at(ui, r);
            }
            None => socle::icons::paint(ui.painter(), rc.shrink(rc.width() * 0.15), icone(r.ico), p.muted),
        }
    }

    /// Ligne cliquable à plat : survol en fondu, rien d'autre.
    fn ligne(&self, ui: &Ui, r: Rect, id: impl std::hash::Hash + std::fmt::Debug, p: &Palette, choisie: bool) -> egui::Response {
        let rep = ui.interact(r, ui.scope_id().with(id), Sense::click());
        anim::fond(ui, r, &rep, choisie, p.hover_bg, p.sel_bg, cr(6.0));
        rep
    }

    pub(super) fn dessiner_accueil(&mut self, ui: &mut Ui) {
        self.pal = self.palette_accueil();
        let p = self.pal;
        if self.vitrine.is_none() {
            self.vitrine = Some(self.faire_vitrine());
        }
        let s = ui.max_rect();
        let theme = socle::theme::palette(self.hab.sombre());
        if !self.hab.avec_image() {
            ui.painter().rect_filled(s, 0.0, theme.bg);
        }
        let affiche = self.affiche == 2;
        let fort = move |t: f32| FontId::new(t, if affiche { socle::theme::display() } else { socle::theme::bold() });
        if self.affiche == 1 {
            ui.ctx().request_repaint();
        }
        let filet = Stroke::new(1.0, p.border);
        let section = |ui: &Ui, pos: Pos2, t: &str| {
            ui.painter().text(pos, Align2::LEFT_TOP, t.to_uppercase(), gras(11.0), p.muted);
        };

        // Une seule feuille de verre, centrée (1400 × 820 points au plus).
        let feuille = Rect::from_center_size(s.center(), vec2((s.width() - 96.0).min(1400.0), (s.height() - 96.0).min(820.0)));
        self.hab.marquer(ui.ctx(), feuille, 16.0);
        if self.hab.avec_image() {
            ui.painter().rect_stroke(feuille, cr(16.0), Stroke::new(1.0, if self.hab.sombre() { Color32::WHITE.gamma_multiply(0.12) } else { Color32::WHITE.gamma_multiply(0.6) }), StrokeKind::Inside);
        } else {
            ui.painter().rect(feuille, cr(16.0), theme.surface, filet, StrokeKind::Inside);
        }
        let (lx, rx) = (feuille.left() + 32.0, feuille.right() - 32.0);

        // --- Tête : recherche à gauche ; date, heure et Bilan à droite ---
        let tete = Rect::from_min_max(feuille.min, pos2(feuille.right(), feuille.top() + 84.0));
        let champ = Rect::from_min_max(pos2(lx - 18.0, tete.top() + 10.0), pos2(lx + 620.0, tete.bottom() - 10.0));
        self.dessiner_champ(ui, champ, 19.0);
        let (js, jour, mois, h, mi, sec) = heure_locale();
        let date = tr!("{jour} {n} {mois}", jour = nom_jour(js), n = jour, mois = nom_mois(mois));
        let heure = ui.painter().text(pos2(rx, tete.top() + 30.0), Align2::RIGHT_CENTER, format!("{h:02}:{mi:02}"), fort(22.0), p.text);
        ui.painter().text(pos2(heure.left() - 12.0, tete.top() + 32.0), Align2::RIGHT_CENTER, &date, FontId::proportional(13.0), p.muted);
        // l'heure change : une image par minute, seulement pendant que l'accueil est ouvert
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(60 - sec.min(59) as u64));
        if let Some(b) = self.bilan.as_ref().map(|b| b.0.clone()).filter(|b| !b.is_empty()) {
            let g = ui.painter().layout_no_wrap(b, FontId::proportional(13.0), p.text);
            let r = Rect::from_min_size(pos2(rx - g.size().x - 22.0, tete.top() + 48.0), vec2(g.size().x + 22.0, 22.0));
            let rep = ui.interact(r, ui.scope_id().with("bilan"), Sense::click()).on_hover_text(tr!("Ouvrir Bilan"));
            socle::icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 7.0, r.center().y), vec2(14.0, 14.0)), Icon::Chart, p.accent);
            ui.painter().galley(pos2(r.left() + 22.0, r.center().y - g.size().y / 2.0), g, if rep.hovered() { p.accent } else { p.text });
            if rep.clicked()
                && let Some(exe) = &self.d.apps.bilan
            {
                let r = Res::new(Ico::Jauge, tr!("Ouvrir Bilan"), "", Action::Ouvrir { cible: exe.to_string_lossy().into_owned(), args: None, dossier: None });
                self.lancer(r);
                return;
            }
        }
        ui.painter().hline(feuille.x_range(), tete.bottom(), filet);

        // --- Pied : message, sinon les gestes utiles ---
        let pied = Rect::from_min_max(pos2(feuille.left(), feuille.bottom() - 40.0), feuille.max);
        ui.painter().hline(feuille.x_range(), pied.top(), filet);
        let (texte_pied, couleur_pied) = match &self.msg {
            Some((m, err)) => (m.clone(), if *err { p.del } else { p.accent }),
            None => (tr!("Échap : barre · Alt+Espace : fermer · déposer une image : nouveau fond").to_string(), p.muted),
        };
        socle::ui::paint_text_left(ui, pied, lx, &texte_pied, FontId::proportional(12.0), couleur_pied, pied.width() - 200.0);
        let g = ui.painter().layout_no_wrap(tr!("Apparence").to_string(), FontId::proportional(12.0), p.muted);
        let bouton = Rect::from_min_size(pos2(rx - g.size().x - 22.0, pied.center().y - 12.0), vec2(g.size().x + 22.0, 24.0));
        let rep_app = ui.interact(bouton, ui.scope_id().with("apparence"), Sense::click());
        let c_app = if rep_app.hovered() || self.apparence { p.accent } else { p.muted };
        socle::icons::paint(ui.painter(), Rect::from_center_size(pos2(bouton.left() + 7.0, bouton.center().y), vec2(14.0, 14.0)), Icon::Image, c_app);
        ui.painter().galley(pos2(bouton.left() + 22.0, bouton.center().y - g.size().y / 2.0), g, c_app);
        if rep_app.clicked() {
            self.apparence = !self.apparence;
        }

        let corps = Rect::from_min_max(pos2(feuille.left(), tete.bottom()), pos2(feuille.right(), pied.top()));

        // --- Réglages d'apparence (à la place du corps) ---
        if self.apparence {
            let inner = Rect::from_min_max(pos2(lx, corps.top() + 20.0), pos2((lx + 640.0).min(rx), corps.bottom() - 12.0));
            ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(inner.width() - 12.0);
                    self.hab.reglages(ui);
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new(tr!("La barre montre le fond comme à travers une vitre ; l'accueil peut avoir son propre fond (« Fond propre à cette vue »).")).color(p.muted).size(12.0));
                });
            });
            return;
        }

        // --- Recherche en cours : les résultats prennent le corps ---
        if !self.vide() {
            let zone = Rect::from_min_max(pos2(feuille.left() + 14.0, corps.top() + 8.0), pos2((feuille.left() + 14.0 + 760.0).min(feuille.right() - 14.0), corps.bottom() - 8.0));
            if let Some((k, alt)) = self.dessiner_liste(ui, zone) {
                self.i = k;
                self.choisir(k, alt);
            }
            return;
        }

        let Some(v) = self.vitrine.take() else { return };
        let mut lancer = None;
        // Trois colonnes à filets : Reprendre (la plus large), Fréquents, Projets et actions.
        let largeur = corps.width();
        let x1 = feuille.left() + largeur * 0.42;
        let x2 = feuille.left() + largeur * 0.71;
        ui.painter().vline(x1, corps.top() + 20.0..=corps.bottom() - 20.0, filet);
        ui.painter().vline(x2, corps.top() + 20.0..=corps.bottom() - 20.0, filet);
        let y0 = corps.top() + 24.0;

        // Reprendre : le dernier lancé en grand (jaquette ou icône), les suivants en liste.
        section(ui, pos2(lx, y0), tr!("Reprendre"));
        match v.reprendre.split_first() {
            None => {
                ui.painter().text(pos2(lx, y0 + 30.0), Align2::LEFT_TOP, tr!("Rien encore : ce que tu lances apparaîtra ici."), FontId::proportional(13.0), p.muted);
            }
            Some(((r, quand), suite)) => {
                let haut = 270.0;
                let zone = Rect::from_min_max(pos2(lx - 10.0, y0 + 24.0), pos2(x1 - 22.0, y0 + 24.0 + haut + 20.0));
                let rep = self.ligne(ui, zone, "heros", &p, false);
                let img = Rect::from_min_size(zone.min + vec2(10.0, 10.0), vec2(180.0, haut));
                let texture = r.img.as_ref().and_then(|k| self.icones.get(k)).and_then(|t| t.as_ref());
                match texture {
                    Some(t) if r.ico == Ico::Jeu => {
                        egui::Image::new((t.id(), img.size())).corner_radius(cr(8.0)).paint_at(ui, img);
                    }
                    _ => {
                        ui.painter().rect_filled(img, cr(8.0), p.soft);
                        self.icone_de(ui, r, Rect::from_center_size(img.center(), vec2(72.0, 72.0)), &p);
                    }
                }
                ui.painter().rect_stroke(img, cr(8.0), filet, StrokeKind::Inside);
                let tx = img.right() + 22.0;
                let tw = zone.right() - tx - 10.0;
                let nom = ui.painter().layout(r.titre.clone(), fort(26.0), p.text, tw);
                let nh = nom.size().y;
                ui.painter().galley(pos2(tx, img.top() + 4.0), nom, p.text);
                let y = img.top() + 10.0 + nh;
                // « Jeu · Steam · hier » : le détail de l'élément, sauf s'il répète le nom
                let detail = if r.sous.is_empty() || r.sous.contains(&r.titre) { genre(r).to_string() } else { r.sous.clone() };
                let g = socle::ui::trunc(ui, &format!("{detail} · {}", depuis(*quand)), FontId::proportional(13.0), p.muted, tw);
                ui.painter().galley(pos2(tx, y), g, p.muted);
                let lien = ui.painter().text(pos2(tx, img.bottom() - 6.0), Align2::LEFT_BOTTOM, if r.ico == Ico::Jeu { tr!("Jouer") } else { tr!("Ouvrir") }, gras(14.0), p.accent);
                socle::icons::paint(ui.painter(), Rect::from_center_size(pos2(lien.right() + 12.0, lien.center().y), vec2(12.0, 12.0)), Icon::ChevronRight, p.accent);
                if rep.clicked() {
                    lancer = Some(r.clone());
                }
                let mut y = zone.bottom() + 14.0;
                for (i, (r, quand)) in suite.iter().enumerate() {
                    if y + 40.0 > corps.bottom() - 12.0 {
                        break;
                    }
                    let row = Rect::from_min_max(pos2(lx - 10.0, y), pos2(x1 - 22.0, y + 40.0));
                    if self.ligne(ui, row, ("reprendre", i), &p, false).clicked() {
                        lancer = Some(r.clone());
                    }
                    self.icone_de(ui, r, Rect::from_center_size(pos2(row.left() + 24.0, row.center().y), vec2(24.0, 24.0)), &p);
                    let quand = depuis(*quand);
                    let gq = ui.painter().text(pos2(row.right() - 10.0, row.center().y), Align2::RIGHT_CENTER, &quand, FontId::proportional(12.0), p.muted);
                    let g = socle::ui::trunc(ui, &r.titre, FontId::proportional(14.0), p.text, gq.left() - row.left() - 60.0);
                    ui.painter().galley(pos2(row.left() + 46.0, row.center().y - g.size().y / 2.0), g, p.text);
                    y += 40.0;
                }
            }
        }

        // Fréquents : liste dense, avec le nombre de lancements.
        let fx = x1 + 28.0;
        section(ui, pos2(fx, y0), tr!("Fréquents"));
        let mut y = y0 + 24.0;
        if v.frequents.is_empty() {
            ui.painter().text(pos2(fx, y + 6.0), Align2::LEFT_TOP, tr!("Rien encore."), FontId::proportional(13.0), p.muted);
        }
        for (i, (r, n)) in v.frequents.iter().enumerate() {
            if y + 36.0 > corps.bottom() - 12.0 {
                break;
            }
            let row = Rect::from_min_max(pos2(fx - 10.0, y), pos2(x2 - 18.0, y + 36.0));
            if self.ligne(ui, row, ("freq", i), &p, false).on_hover_text(r.sous.as_str()).clicked() {
                lancer = Some(r.clone());
            }
            self.icone_de(ui, r, Rect::from_center_size(pos2(row.left() + 22.0, row.center().y), vec2(22.0, 22.0)), &p);
            let gn = ui.painter().text(pos2(row.right() - 10.0, row.center().y), Align2::RIGHT_CENTER, tr!("{n} fois", n = n), FontId::proportional(12.0), p.muted);
            let g = socle::ui::trunc(ui, &r.titre, FontId::proportional(14.0), p.text, gn.left() - row.left() - 56.0);
            ui.painter().galley(pos2(row.left() + 42.0, row.center().y - g.size().y / 2.0), g, p.text);
            y += 36.0;
        }

        // Projets (ouverts par « d ») puis actions rapides.
        let px = x2 + 28.0;
        section(ui, pos2(px, y0), tr!("Projets"));
        let mut y = y0 + 24.0;
        let bas_projets = corps.bottom() - 24.0 - 36.0 * v.actions.len() as f32 - 30.0;
        for (i, (nom, r, quand)) in v.projets.iter().enumerate() {
            if y + 36.0 > bas_projets {
                break;
            }
            let row = Rect::from_min_max(pos2(px - 10.0, y), pos2(rx + 10.0, y + 36.0));
            if self.ligne(ui, row, ("projet", i), &p, false).on_hover_text(r.titre.as_str()).clicked() {
                lancer = Some(r.clone());
            }
            let droite = match quand {
                Some(t) => ui.painter().text(pos2(row.right() - 10.0, row.center().y), Align2::RIGHT_CENTER, depuis(*t), FontId::proportional(12.0), p.muted).left(),
                None => row.right(),
            };
            let g = socle::ui::trunc(ui, nom, FontId::proportional(14.0), p.text, droite - row.left() - 30.0);
            ui.painter().galley(pos2(row.left() + 10.0, row.center().y - g.size().y / 2.0), g, p.text);
            y += 36.0;
        }
        if !v.actions.is_empty() {
            let mut y = corps.bottom() - 16.0 - 36.0 * v.actions.len() as f32;
            ui.painter().hline(px - 10.0..=rx + 10.0, y - 10.0, filet);
            for (i, r) in v.actions.iter().enumerate() {
                let row = Rect::from_min_max(pos2(px - 10.0, y), pos2(rx + 10.0, y + 36.0));
                let confirme = r.cle.is_some() && self.confirm_clic == r.cle;
                if self.ligne(ui, row, ("action", i), &p, confirme).on_hover_text(r.sous.as_str()).clicked() {
                    lancer = Some(r.clone());
                }
                let ic = if r.ico == Ico::Jeu { Icon::Gamepad } else if r.cle.as_deref() == Some("cmd:Veille") { Icon::Sleep } else { Icon::Shield };
                socle::icons::paint(ui.painter(), Rect::from_center_size(pos2(row.left() + 18.0, row.center().y), vec2(16.0, 16.0)), ic, p.muted);
                ui.painter().text(pos2(row.left() + 36.0, row.center().y), Align2::LEFT_CENTER, &r.titre, FontId::proportional(14.0), p.text);
                y += 36.0;
            }
        }

        self.vitrine = Some(v);
        if let Some(r) = lancer {
            self.lancer(r);
        }
    }
}
