//! Accueil plein écran : des éléments séparés posés sur le fond d'image flouté (heure, recherche,
//! résumé de Bilan, cartes « Reprendre », tuiles des fréquents, projets et actions). Tout vient de ce que le lanceur sait déjà :
//! apprentissage, jeux et jaquettes, projets, résumé de Bilan. Aucun texte de remplissage.
use super::*;
use crate::sources::Genre;
use egui::{Align2, CornerRadius, Pos2, Stroke, StrokeKind, UiBuilder};
use socle::icons::Icon;
use socle::theme::{Palette, anim, couleur};

/// Ce que l'accueil montre, calculé à son ouverture.
pub(super) struct Vitrine {
    /// Les 4 derniers jeux et apps lancés (une rangée de cartes), avec l'heure.
    reprendre: Vec<(Res, u64)>,
    /// Les épinglés d'abord (nombre = 0), puis les plus lancés hors « Reprendre ».
    frequents: Vec<(Res, u32)>,
    /// Projets : (nom, résultat de `d <nom>`, dernière ouverture).
    projets: Vec<(String, Res, Option<u64>)>,
    /// Veille, mode jeu, verrouiller (si disponibles).
    actions: Vec<Res>,
}

fn cr(r: f32) -> CornerRadius {
    CornerRadius::same(r as u8)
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

impl App {
    /// Calcule le contenu de l'accueil et demande ses images.
    fn faire_vitrine(&mut self) -> Vitrine {
        let usage = &self.s.appris.usage;
        let mut vus: Vec<(&sources::Item, u32, u64)> = self.d.items.iter().filter(|it| it.genre != Genre::Commande).filter_map(|it| usage.get(&it.cible).map(|&(n, t)| (it, n, t))).collect();
        vus.sort_by(|a, b| b.2.cmp(&a.2));
        let reprendre: Vec<(Res, u64)> = vus.iter().take(4).map(|(it, _, t)| (en_grand(moteur::item_res(it, &self.d.apps)), *t)).collect();
        vus.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)));
        let mut frequents: Vec<(Res, u32)> = self.s.epingles.iter().map(|r| (en_grand(r.clone()), 0)).collect();
        let pris = |c: &str| frequents.iter().any(|(r, _)| r.cle.as_deref() == Some(c)) || reprendre.iter().any(|(r, _)| r.cle.as_deref() == Some(c));
        let autres: Vec<(Res, u32)> = vus.iter().filter(|(it, _, _)| !pris(&it.cible)).take(10).map(|(it, n, _)| (en_grand(moteur::item_res(it, &self.d.apps)), *n)).collect();
        frequents.extend(autres);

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
            snippets_clip: &self.snippets_clip,
            espaces: &self.s.espaces,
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

    /// Icône d'un résultat (texture chargée, sinon carré coloré de la maquette).
    fn icone_de(&self, ui: &Ui, r: &Res, rc: Rect, _p: &Palette) {
        match r.img.as_ref().and_then(|k| self.icones.get(k)).and_then(|t| t.as_ref()) {
            Some(t) => {
                // garde les proportions (jaquette 2:3 dans une case carrée)
                let [w, h] = t.size();
                let k = (rc.width() / w as f32).min(rc.height() / h as f32);
                let r = Rect::from_center_size(rc.center(), vec2(w as f32 * k, h as f32 * k));
                egui::Image::new((t.id(), r.size())).corner_radius(cr(3.0)).paint_at(ui, r);
            }
            None => {
                let nom = r.cle.as_deref().and_then(|c| c.strip_prefix("dev:")).unwrap_or(&r.titre);
                tuile(ui, rc, couleur_de(nom), icone_de_nom(nom).unwrap_or(icone(r.ico)));
            }
        }
    }

    /// Clic droit sur une carte ou une tuile : épingler / désépingler.
    fn menu_epingle(&self, rep: &egui::Response, r: &Res, choix: &mut Option<Res>) {
        let epingle = self.epingle(r).is_some();
        rep.context_menu(|ui| {
            if ui.button(if epingle { tr!("Désépingler") } else { tr!("Épingler") }).clicked() {
                *choix = Some(r.clone());
                ui.close();
            }
        });
    }

    /// Panneau de verre (zone déclarée au socle + liseré), ou surface du thème sans image.
    fn plaque(&self, ui: &Ui, r: Rect, rayon: f32, p: &Palette) {
        self.hab.marquer(ui.ctx(), r, rayon);
        if self.hab.avec_image() {
            let reflet = if self.hab.sombre() { Color32::WHITE.gamma_multiply(0.14) } else { Color32::WHITE.gamma_multiply(0.75) };
            ui.painter().rect_stroke(r, cr(rayon), Stroke::new(1.0, reflet), StrokeKind::Inside);
        } else {
            ui.painter().rect(r, cr(rayon), self.hab.palette_base().surface, Stroke::new(1.0, p.border), StrokeKind::Inside);
        }
    }

    /// Pastille de verre (maquette B) : icône en accent (ou point de couleur d'un projet) puis
    /// nom. Renvoie la réponse.
    fn pastille(&self, ui: &Ui, r: Rect, id: impl std::hash::Hash + std::fmt::Debug, ic: Result<Icon, Color32>, nom: &str, p: &Palette, choisie: bool) -> egui::Response {
        self.plaque(ui, r, r.height() / 2.0, p);
        let rep = ui.interact(r, ui.scope_id().with(id), Sense::click());
        anim::fond(ui, r.shrink(1.0), &rep, choisie, p.hover_bg, p.sel_bg, cr(r.height() / 2.0));
        let x = match ic {
            Ok(ic) => {
                socle::icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 22.0, r.center().y), vec2(16.0, 16.0)), ic, p.accent);
                38.0
            }
            Err(c) => {
                ui.painter().circle_filled(pos2(r.left() + 20.0, r.center().y), 6.0, c);
                34.0
            }
        };
        if !nom.is_empty() {
            ui.painter().text(pos2(r.left() + x, r.center().y), Align2::LEFT_CENTER, nom, FontId::proportional(14.0), p.text);
        }
        rep
    }

    /// Accueil sur tout l'écran (maquette B) : l'heure en grand, la recherche, le résumé de Bilan,
    /// puis des éléments séparés posés sur le fond : grandes cartes « Reprendre », tuiles des
    /// fréquents, et en bas les projets et les actions. Tout est en points d'une maquette de
    /// 1280 × 800 points, agrandie selon l'écran (`echelle_accueil`).
    pub(super) fn dessiner_accueil(&mut self, ui: &mut Ui) {
        self.pal = self.palette_accueil();
        let p = self.pal;
        if self.vitrine.is_none() {
            self.vitrine = Some(self.faire_vitrine());
        }
        let ecran = ui.max_rect();
        if !self.hab.avec_image() {
            ui.painter().rect_filled(ecran, 0.0, self.hab.palette_base().bg);
        }
        // écran très large : une colonne centrée, le fond visible de part et d'autre
        let s = Rect::from_center_size(ecran.center(), vec2(ecran.width().min(1280.0), ecran.height()));
        let affiche = self.affiche == 2;
        let fort = move |t: f32| FontId::new(t, if affiche { socle::theme::display() } else { socle::theme::bold() });
        if self.affiche == 1 {
            ui.ctx().request_repaint();
        }
        // texte posé directement sur le fond : plus foncé si le gris ne s'y lit pas (thème clair)
        let sur_fond = if self.hab.calques().is_none_or(|c| c.texte_lisible_sur_base) { p.muted } else { p.text };
        let section = |ui: &Ui, pos: Pos2, t: &str| {
            ui.painter().text(pos, Align2::LEFT_CENTER, t.to_uppercase(), gras(11.5), sur_fond);
        };
        let (lx, rx) = (s.left() + 56.0, s.right() - 56.0);

        // --- Tête : l'heure en grand, la date ; recherche ; Bilan à droite ---
        let (js, jour, mois, h, mi, sec) = heure_locale();
        ui.painter().text(pos2(lx - 3.0, s.top() + 70.0), Align2::LEFT_CENTER, format!("{h:02}:{mi:02}"), fort(64.0), p.text);
        let date = tr!("{jour} {n} {mois}", jour = nom_jour(js), n = jour, mois = nom_mois(mois));
        ui.painter().text(pos2(lx, s.top() + 122.0), Align2::LEFT_CENTER, &date, FontId::proportional(15.0), sur_fond);
        // l'heure change : une image par minute, seulement pendant que l'accueil est ouvert
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(60 - sec.min(59) as u64));

        // Mise à jour prête : pastille du socle après la date ; l'avancement s'y lit aussi
        if let Some(r) = self.maj.disponible() {
            let w = ui.painter().layout_no_wrap(r.tag.clone(), FontId::proportional(12.5), p.on_accent).size().x.max(34.0) + 34.0;
            let dw = ui.painter().layout_no_wrap(date.clone(), FontId::proportional(15.0), sur_fond).size().x;
            let rc = Rect::from_min_size(pos2(lx + dw + 16.0, s.top() + 111.0), vec2(w, 22.0));
            ui.scope_builder(UiBuilder::new().max_rect(rc).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| self.maj.pastille(ui, &p));
        }

        let sr = Rect::from_min_size(pos2(lx, s.top() + 156.0), vec2(620.0, 56.0));
        self.plaque(ui, sr, self.coin(28.0), &p);
        let k = socle::i18n::keys(&self.s.raccourci_barre).replace('+', " ");
        let kw = if k.is_empty() { 0.0 } else { largeur_touche(ui.painter(), &k) };
        if !k.is_empty() {
            touche(ui.painter(), pos2(sr.right() - 34.0 - kw, sr.center().y - 9.0), &k, &p);
        }
        self.dessiner_champ(ui, Rect::from_min_max(sr.min, pos2(sr.right() - 34.0 - kw, sr.bottom())), 16.0);
        if let Some((m, err)) = &self.msg {
            socle::ui::paint_text_left(ui, Rect::from_min_size(pos2(lx, sr.bottom() + 6.0), vec2(620.0, 22.0)), lx + 24.0, m, FontId::proportional(13.0), if *err { p.del } else { p.accent }, 600.0);
        }

        if let Some(b) = self.bilan.as_ref().map(|b| b.0.clone()).filter(|b| !b.texte().is_empty()) {
            // grandit avec la taille du texte (au-delà de 100 %)
            let tt = self.hab.apparence.taille_texte.max(1.0);
            let carte = Rect::from_min_size(pos2(rx - 430.0 * tt, s.top() + 40.0), vec2(430.0 * tt, 92.0 * tt));
            self.plaque(ui, carte, self.coin(18.0), &p);
            let rep = ui.interact(carte, ui.scope_id().with("bilan"), Sense::click()).on_hover_text("Recap");
            anim::fond(ui, carte.shrink(1.0), &rep, false, p.hover_bg, p.sel_bg, cr(self.coin(18.0)));
            match b.chiffres {
                // maquette B : écran et jeu du jour (jauge sur 8 h au moins), commits de la semaine ;
                // une case absente si Bilan ne la donne pas
                Some(c) => {
                    let echelle = c[0].unwrap_or(0).max(c[1].unwrap_or(0)).max(480) as f32;
                    let cases = [(c[0], tr!("écran"), true), (c[1], tr!("jeu"), true), (c[2], tr!("commits · semaine"), false)];
                    for (i, (m, l, jauge)) in cases.into_iter().filter(|x| x.0.is_some()).enumerate() {
                        let m = m.unwrap_or(0);
                        let x = carte.left() + 22.0 + i as f32 * 138.0 * tt;
                        let v = if jauge { duree(m) } else { m.to_string() };
                        ui.painter().text(pos2(x, carte.top() + 32.0 * tt), Align2::LEFT_CENTER, v, fort(24.0), p.text);
                        ui.painter().text(pos2(x, carte.top() + 58.0 * tt), Align2::LEFT_CENTER, l, FontId::proportional(12.0), p.muted);
                        if jauge {
                            let barre = Rect::from_min_size(pos2(x, carte.top() + 72.0 * tt), vec2(112.0, 5.0));
                            ui.painter().rect_filled(barre, cr(3.0), p.soft);
                            let part = (m as f32 / echelle).clamp(0.0, 1.0);
                            if part > 0.0 {
                                ui.painter().rect_filled(Rect::from_min_size(barre.min, vec2((112.0 * part).max(5.0), 5.0)), cr(3.0), p.accent);
                            }
                        }
                    }
                }
                None => {
                    socle::icons::paint(ui.painter(), Rect::from_center_size(pos2(carte.left() + 30.0, carte.top() + 30.0), vec2(16.0, 16.0)), Icon::Chart, p.accent);
                    let g = ui.painter().layout(b.texte(), gras(18.0), p.text, carte.width() - 44.0);
                    ui.painter().galley(pos2(carte.left() + 22.0, carte.top() + 48.0), g, p.text);
                }
            }
            if rep.clicked()
                && let Some(exe) = &self.d.apps.bilan
            {
                let r = Res::new(Ico::Jauge, "Recap", "", Action::Ouvrir { cible: exe.to_string_lossy().into_owned(), args: None, dossier: None });
                self.lancer(r);
                return;
            }
        }

        let Some(v) = self.vitrine.take() else { return };
        let mut lancer = None;
        let mut epingler = None;

        // --- Bas : projets à gauche, actions et « Apparence » à droite (pastilles de verre) ---
        let by = s.bottom() - 120.0;
        let mut ax = rx;
        let mut fin_actions = rx;
        // réglages : bouton rond (icône + infobulle)
        let r_app = Rect::from_min_size(pos2(ax - 40.0, by + 18.0), vec2(40.0, 40.0));
        self.plaque(ui, r_app, self.coin(20.0), &p);
        let rep_app = ui.interact(r_app, ui.scope_id().with("apparence"), Sense::click()).on_hover_text(tr!("Réglages"));
        anim::fond(ui, r_app.shrink(1.0), &rep_app, self.apparence, p.hover_bg, p.sel_bg, cr(self.coin(20.0)));
        socle::icons::paint(ui.painter(), Rect::from_center_size(r_app.center(), vec2(16.0, 16.0)), Icon::Settings, p.accent);
        if rep_app.clicked() {
            self.apparence = !self.apparence;
        }
        ax = r_app.left() - 10.0;
        for (i, r) in v.actions.iter().enumerate().rev() {
            let w = ui.painter().layout_no_wrap(r.titre.clone(), FontId::proportional(14.0), p.text).size().x + 54.0;
            let rc = Rect::from_min_size(pos2(ax - w, by + 18.0), vec2(w, 40.0));
            let confirme = r.cle.is_some() && self.confirm_clic == r.cle;
            let ic = if r.ico == Ico::Jeu { Icon::Gamepad } else if r.cle.as_deref() == Some("cmd:Veille") { Icon::Sleep } else { Icon::Shield };
            if self.pastille(ui, rc, ("action", i), Ok(ic), &r.titre, &p, confirme).on_hover_text(r.sous.as_str()).clicked() {
                lancer = Some(r.clone());
            }
            ax = rc.left() - 10.0;
            fin_actions = rc.left();
        }
        if !v.projets.is_empty() {
            section(ui, pos2(lx, by), tr!("Projets"));
        }
        let mut x = lx;
        for (i, (nom, r, quand)) in v.projets.iter().enumerate() {
            let w = ui.painter().layout_no_wrap(nom.clone(), FontId::proportional(14.0), p.text).size().x + 48.0;
            if x + w > fin_actions - 24.0 {
                break;
            }
            let rc = Rect::from_min_size(pos2(x, by + 18.0), vec2(w, 40.0));
            let bulle = match quand {
                Some(t) => format!("{} · {}", r.titre, depuis(*t)),
                None => r.titre.clone(),
            };
            let rep = self.pastille(ui, rc, ("projet", i), Err(couleur_de(nom)), nom, &p, false).on_hover_text(bulle);
            self.menu_epingle(&rep, r, &mut epingler);
            if rep.clicked() {
                lancer = Some(r.clone());
            }
            x = rc.right() + 10.0;
        }

        // --- Mise à jour en cours ou ratée : le bandeau du socle (le bloc le montre quand Apparence est ouverte) ---
        let bw = (rx - (lx + 640.0)).min(440.0);
        if bw > 200.0 {
            ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_size(pos2(lx + 640.0, s.top() + 148.0), vec2(bw, 120.0))), |ui| self.maj.bandeau(ui, &p));
        }

        // --- Corps : réglages d'apparence, résultats d'une recherche, ou Reprendre et Fréquents ---
        let haut = s.top() + 252.0;
        let bas = by - 24.0;
        if self.apparence {
            // deux colonnes : fond à gauche ; texte, densité, coins, nuit, thèmes et raccourcis à droite
            let panneau = Rect::from_min_max(pos2(lx, haut - 12.0), pos2((lx + 1100.0).min(rx), bas));
            self.plaque(ui, panneau, self.coin(18.0), &p);
            let inner = panneau.shrink2(vec2(24.0, 18.0));
            let mil = inner.center().x;
            let gauche = Rect::from_min_max(inner.min, pos2(mil - 16.0, inner.bottom()));
            let droite = Rect::from_min_max(pos2(mil + 16.0, inner.top()), inner.max);
            ui.painter().vline(mil, inner.y_range(), egui::Stroke::new(1.0, p.border));
            ui.scope_builder(UiBuilder::new().max_rect(gauche), |ui| {
                egui::ScrollArea::vertical().id_salt("app-g").auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(gauche.width() - 12.0);
                    self.maj.bloc(ui, &p);
                    ui.add_space(14.0);
                    self.hab.reglages_fond(ui);
                });
            });
            ui.scope_builder(UiBuilder::new().max_rect(droite), |ui| {
                egui::ScrollArea::vertical().id_salt("app-d").auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(droite.width() - 12.0);
                    self.hab.reglages_perso(ui);
                    ui.add_space(14.0);
                    self.reglage_raccourci(ui);
                    // captures : bas de la colonne (thèmes, raccourcis)
                    if socle::testmode::enabled() && std::env::var_os("LANCEUR_DEFILER").is_some() {
                        ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                    }
                });
            });
        } else if !self.vide() {
            let total: f32 = self.lignes().iter().map(|x| x.1).sum();
            let panneau = Rect::from_min_size(pos2(lx, sr.bottom() + 30.0), vec2(760.0f32.min(rx - lx), (total + 24.0).min(bas - sr.bottom() - 30.0)));
            if total > 0.0 {
                self.plaque(ui, panneau, self.coin(18.0), &p);
                let zone = panneau.shrink2(vec2(6.0, 12.0));
                // les icônes aussi restent dans le panneau
                let clic = ui.scope(|ui| {
                    ui.set_clip_rect(zone);
                    self.dessiner_liste(ui, zone)
                });
                if let Some((k, alt)) = clic.inner {
                    self.i = k;
                    self.choisir(k, alt);
                }
            }
        } else {
            // Fréquents : tuiles dans un panneau de verre, à droite
            let gx = rx - 440.0;
            if !v.frequents.is_empty() {
                section(ui, pos2(gx, haut), tr!("Fréquents"));
                let lignes = v.frequents.len().min(8).div_ceil(4);
                let panneau = Rect::from_min_size(pos2(gx, haut + 18.0), vec2(440.0, 24.0 + 122.0 * lignes as f32));
                self.plaque(ui, panneau, self.coin(20.0), &p);
                let cw = (panneau.width() - 20.0) / 4.0;
                for (i, (r, n)) in v.frequents.iter().take(8).enumerate() {
                    let cell = Rect::from_min_size(pos2(panneau.left() + 10.0 + (i % 4) as f32 * cw, panneau.top() + 12.0 + (i / 4) as f32 * 122.0), vec2(cw, 116.0));
                    let rep = ui.interact(cell, ui.scope_id().with(("freq", i)), Sense::click());
                    let rep = if *n > 0 { rep.on_hover_text(tr!("{n} fois", n = n)) } else { rep };
                    self.menu_epingle(&rep, r, &mut epingler);
                    anim::fond(ui, cell.shrink(4.0), &rep, false, p.hover_bg, p.sel_bg, cr(self.coin(16.0)));
                    let lift = anim::soulever(ui, &rep, 3.0);
                    self.icone_de(ui, r, Rect::from_center_size(pos2(cell.center().x, cell.top() + 46.0 + lift), vec2(56.0, 56.0)), &p);
                    let g = socle::ui::trunc(ui, &r.titre, FontId::proportional(13.0), p.text, cw - 12.0);
                    ui.painter().galley(pos2(cell.center().x - g.size().x / 2.0, cell.top() + 94.0 - g.size().y / 2.0), g, p.text);
                    if *n == 0 {
                        socle::icons::paint(ui.painter(), Rect::from_center_size(pos2(cell.right() - 14.0, cell.top() + 14.0), vec2(11.0, 11.0)), Icon::Pin, p.muted);
                    }
                    if rep.clicked() {
                        lancer = Some(r.clone());
                    }
                }
            }
            // Reprendre : grandes cartes (jaquette du jeu, ou icône de l'app sur du verre)
            section(ui, pos2(lx, haut), tr!("Reprendre"));
            let place = ((gx - 24.0 - lx + 16.0) / 176.0).floor().max(1.0) as usize;
            for (i, (r, quand)) in v.reprendre.iter().take(place).enumerate() {
                let base = Rect::from_min_size(pos2(lx + i as f32 * 176.0, haut + 18.0), vec2(160.0, 240.0));
                let rep = ui.interact(base, ui.scope_id().with(("reprendre", i)), Sense::click()).on_hover_text(r.sous.as_str());
                self.menu_epingle(&rep, r, &mut epingler);
                let lift = anim::soulever(ui, &rep, 6.0);
                let c = base.translate(vec2(0.0, lift));
                let texture = r.img.as_ref().and_then(|k| self.icones.get(k)).and_then(|t| t.as_ref());
                match texture {
                    Some(t) if r.ico == Ico::Jeu => {
                        // ombre sous la jaquette seulement : sous du verre, elle le salirait
                        ombre(ui, c, self.coin(14.0), if rep.hovered() { 36 } else { 24 }, if rep.hovered() { 16 } else { 10 });
                        egui::Image::new((t.id(), c.size())).corner_radius(cr(self.coin(14.0))).paint_at(ui, c);
                        let bas = Rect::from_min_max(pos2(c.left(), c.bottom() - 90.0), c.max);
                        degrade(ui, bas, Color32::BLACK.gamma_multiply(0.85), cr(self.coin(14.0)));
                        let g = ui.painter().layout(r.titre.clone(), fort(16.0), Color32::WHITE, c.width() - 24.0);
                        ui.painter().galley(pos2(c.left() + 12.0, c.bottom() - 12.0 - g.size().y), g, Color32::WHITE);
                    }
                    _ => {
                        self.plaque(ui, c, self.coin(14.0), &p);
                        self.icone_de(ui, r, Rect::from_center_size(pos2(c.center().x, c.top() + 92.0), vec2(72.0, 72.0)), &p);
                        let g = ui.painter().layout(r.titre.clone(), fort(16.0), p.text, c.width() - 24.0);
                        ui.painter().galley(pos2(c.left() + 12.0, c.bottom() - 12.0 - g.size().y), g, p.text);
                    }
                }
                ui.painter().text(pos2(c.left() + 2.0, base.bottom() + 16.0), Align2::LEFT_CENTER, depuis(*quand), FontId::proportional(12.5), sur_fond);
                if rep.clicked() {
                    lancer = Some(r.clone());
                }
            }
        }

        self.vitrine = Some(v);
        if let Some(r) = epingler {
            self.basculer_epingle(&r);
        }
        if let Some(r) = lancer {
            self.lancer(r);
        }
    }
}

/// Ombre portée noire, douce (aucune couleur : pas de halo).
fn ombre(ui: &Ui, r: Rect, rayon: f32, flou: u8, dy: i8) {
    ui.painter().add(egui::Shadow { offset: [0, dy], blur: flou, spread: 0, color: Color32::BLACK.gamma_multiply(0.45) }.as_shape(r, cr(rayon)));
}

/// Dégradé vertical transparent → `c` à coins arrondis : petite texture de 64 px étirée,
/// gardée dans la mémoire d'egui.
fn degrade(ui: &Ui, r: Rect, c: Color32, coins: CornerRadius) {
    let id = egui::Id::unique("lanceur.degrade").with(c);
    let tex = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let px: Vec<Color32> = (0..64).map(|i| c.gamma_multiply(i as f32 / 63.0)).collect();
        let t = ui.ctx().load_texture("lanceur-degrade", egui::ColorImage::new([1, 64], px), egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().add(egui::epaint::RectShape::filled(r, coins, Color32::WHITE).with_texture(tex.id(), uv));
}
