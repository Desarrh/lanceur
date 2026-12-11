//! Ce qu'il y a derrière la fenêtre : une capture de l'écran prise **avant** de la montrer
//! (BitBlt depuis le DC de l'écran), pour que le verre floute le vrai bureau et les vraies
//! fenêtres. Gardée en mémoire seulement (jamais écrite sur disque), remplacée à chaque ouverture.
use windows_sys::Win32::Graphics::Gdi::*;

/// Pixels `0x00RRGGBB` d'un rectangle de l'écran (pixels physiques, origine `x, y`).
pub struct Capture {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub px: Vec<u32>,
}

impl Capture {
    /// Capture un rectangle de l'écran virtuel. ~10 à 30 ms pour un écran entier.
    pub fn ecran(x: i32, y: i32, w: u32, h: u32) -> Option<Capture> {
        if w == 0 || h == 0 {
            return None;
        }
        // SAFETY : DC et bitmap créés ici et libérés avant de sortir ; le tampon de la DIB
        // (haut en bas, 32 bits) est lu pendant qu'elle existe.
        unsafe {
            let ecran = GetDC(std::ptr::null_mut());
            if ecran.is_null() {
                return None;
            }
            let dc = CreateCompatibleDC(ecran);
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w as i32;
            bi.bmiHeader.biHeight = -(h as i32);
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB;
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            let mut res = None;
            if !bmp.is_null() && !bits.is_null() {
                let old = SelectObject(dc, bmp as _);
                if BitBlt(dc, 0, 0, w as i32, h as i32, ecran, x, y, SRCCOPY) != 0 {
                    let n = w as usize * h as usize;
                    let src = std::slice::from_raw_parts(bits as *const u32, n);
                    res = Some(Capture { x, y, w, h, px: src.iter().map(|p| p & 0x00FF_FFFF).collect() });
                }
                SelectObject(dc, old);
                DeleteObject(bmp as _);
            }
            DeleteDC(dc);
            ReleaseDC(std::ptr::null_mut(), ecran);
            res
        }
    }

    /// Mode test : une image (fond d'écran fourni avec Windows) tient lieu d'écran, recadrée pour
    /// le remplir. Jamais le vrai bureau de l'utilisateur dans une capture de test.
    pub fn depuis_image(chemin: &std::path::Path, x: i32, y: i32, w: u32, h: u32) -> Option<Capture> {
        let img = image::open(chemin).ok()?.to_rgba8();
        let (iw, ih) = img.dimensions();
        let k = (w as f32 / iw as f32).max(h as f32 / ih as f32);
        let (cw, ch) = (((w as f32 / k) as u32).clamp(1, iw), ((h as f32 / k) as u32).clamp(1, ih));
        let c = image::imageops::crop_imm(&img, (iw - cw) / 2, (ih - ch) / 2, cw, ch).to_image();
        let r = image::imageops::resize(&c, w, h, image::imageops::FilterType::Triangle);
        Some(Capture { x, y, w, h, px: r.pixels().map(|p| (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).collect() })
    }

    /// Colle `autre` (plus récente) par-dessus, à sa place.
    pub fn coller(&mut self, autre: &Capture) {
        let x0 = autre.x.max(self.x);
        let x1 = (autre.x + autre.w as i32).min(self.x + self.w as i32);
        if x1 <= x0 {
            return;
        }
        for y in autre.y.max(self.y)..(autre.y + autre.h as i32).min(self.y + self.h as i32) {
            let d = ((y - self.y) as u32 * self.w) as usize + (x0 - self.x) as usize;
            let s = ((y - autre.y) as u32 * autre.w) as usize + (x0 - autre.x) as usize;
            let n = (x1 - x0) as usize;
            self.px[d..d + n].copy_from_slice(&autre.px[s..s + n]);
        }
    }

    /// Partie `(x, y, w, h)` (coordonnées de l'écran), rognée à ce qui a été capturé.
    pub fn rogner(&self, x: i32, y: i32, w: u32, h: u32) -> Capture {
        let x0 = x.clamp(self.x, self.x + self.w as i32);
        let y0 = y.clamp(self.y, self.y + self.h as i32);
        let x1 = (x + w as i32).clamp(x0, self.x + self.w as i32);
        let y1 = (y + h as i32).clamp(y0, self.y + self.h as i32);
        let (cw, ch) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let mut px = Vec::with_capacity(cw * ch);
        for yy in 0..ch {
            let d = (y0 - self.y) as usize + yy;
            let s = d * self.w as usize + (x0 - self.x) as usize;
            px.extend_from_slice(&self.px[s..s + cw]);
        }
        Capture { x: x0, y: y0, w: cw as u32, h: ch as u32, px }
    }

    /// En image RGBA pleine taille pour `fond::preparer` (accueil net).
    pub fn en_image(&self) -> image::RgbaImage {
        let mut out = Vec::with_capacity(self.px.len() * 4);
        for &v in &self.px {
            out.extend_from_slice(&[(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]);
        }
        image::RgbaImage::from_raw(self.w, self.h, out).unwrap_or_default()
    }

    /// Réduction par moyenne de blocs `k × k` (rapide), en image RGBA pour `fond::preparer`.
    pub fn reduite(&self, k: u32) -> image::RgbaImage {
        let k = k.max(1);
        let (rw, rh) = (self.w.div_ceil(k).max(1), self.h.div_ceil(k).max(1));
        let mut out = image::RgbaImage::new(rw, rh);
        for (by, ligne) in out.rows_mut().enumerate() {
            let y0 = by as u32 * k;
            let y1 = (y0 + k).min(self.h);
            for (bx, p) in ligne.enumerate() {
                let x0 = bx as u32 * k;
                let x1 = (x0 + k).min(self.w);
                let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
                for y in y0..y1 {
                    for &v in &self.px[(y * self.w + x0) as usize..(y * self.w + x1) as usize] {
                        r += v >> 16 & 0xFF;
                        g += v >> 8 & 0xFF;
                        b += v & 0xFF;
                        n += 1;
                    }
                }
                let n = n.max(1);
                *p = image::Rgba([(r / n) as u8, (g / n) as u8, (b / n) as u8, 255]);
            }
        }
        out
    }
}

/// Capture de `zone` sur l'écran `ecran` (x, y, w, h). En mode test : l'image `LANCEUR_FOND`
/// (fond fourni avec Windows) tient lieu d'écran ; le vrai écran n'est lu que pour mesurer,
/// jamais quand une capture de test doit être écrite (`LANCEUR_CAPTURE`).
pub fn prendre(zone: (i32, i32, u32, u32), ecran: (i32, i32, u32, u32)) -> Option<Capture> {
    if socle::testmode::enabled() {
        if let Some(f) = std::env::var_os("LANCEUR_FOND") {
            static FAUX: std::sync::OnceLock<Option<Capture>> = std::sync::OnceLock::new();
            let c = FAUX.get_or_init(|| Capture::depuis_image(std::path::Path::new(&f), ecran.0, ecran.1, ecran.2, ecran.3));
            return c.as_ref().map(|c| c.rogner(zone.0, zone.1, zone.2, zone.3));
        }
        if std::env::var_os("LANCEUR_CAPTURE").is_some() {
            return None;
        }
    }
    Capture::ecran(zone.0, zone.1, zone.2, zone.3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rogner_et_reduire() {
        let c = Capture { x: 10, y: 20, w: 4, h: 2, px: vec![0x00FF_0000, 0, 0, 0x0000_00FF, 0, 0, 0, 0] };
        let r = c.rogner(13, 20, 10, 10);
        assert_eq!((r.x, r.y, r.w, r.h), (13, 20, 1, 2));
        assert_eq!(r.px, vec![0x0000_00FF, 0]);
        let p = c.reduite(2);
        assert_eq!(p.dimensions(), (2, 1));
        assert_eq!(p.get_pixel(0, 0)[0], 63);
    }
}
