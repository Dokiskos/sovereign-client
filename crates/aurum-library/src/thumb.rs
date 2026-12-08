//! Grid-card thumbnails: decoding a full 3840x1240 hero per card costs ~19 MB of RAM each.
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, ImageReader};
use std::path::{Path, PathBuf};

const WIDTH: u32 = 640;

/// The existing `<out_dir>/card.jpg` when it is not older than `hero` (no decoding).
pub fn cached_card(hero: &Path, out_dir: &Path) -> Option<PathBuf> {
    let out = out_dir.join("card.jpg");
    let hero_time = std::fs::metadata(hero).and_then(|m| m.modified()).ok()?;
    let fresh = std::fs::metadata(&out).and_then(|m| m.modified()).is_ok_and(|t| t >= hero_time);
    fresh.then_some(out)
}

/// Writes `<out_dir>/card.jpg` (640 px wide) from `hero`; reuses it when not older than the hero.
pub fn make_card_thumbnail(hero: &Path, out_dir: &Path) -> Option<PathBuf> {
    if let Some(out) = cached_card(hero, out_dir) {
        return Some(out);
    }
    let out = out_dir.join("card.jpg");
    let run = || -> Result<(), Box<dyn std::error::Error>> {
        std::fs::create_dir_all(out_dir)?;
        let img = ImageReader::open(hero)?.with_guessed_format()?.decode()?;
        let h = ((img.height() as u64 * WIDTH as u64) / img.width().max(1) as u64).max(1) as u32;
        let rgb = img.resize_exact(WIDTH, h, FilterType::Triangle).to_rgb8();
        let mut buf = Vec::new();
        rgb.write_with_encoder(JpegEncoder::new_with_quality(&mut buf, 85))?;
        crate::write_atomic(&out, &buf)?;
        Ok(())
    };
    match run() {
        Ok(()) => Some(out),
        Err(e) => {
            log::warn!("kart küçük resmi üretilemedi ({}): {e}", hero.display());
            None
        }
    }
}

/// Hue in degrees (0..360), HSL saturation and lightness of an RGB color in 0..1.
fn hsl([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (d, l) = (max - min, (max + min) / 2.0);
    if d == 0.0 {
        return (0.0, 0.0, l);
    }
    let h = if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, d / (1.0 - (2.0 * l - 1.0).abs()), l)
}

fn from_hsl(h: f32, s: f32, l: f32) -> [f32; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let [r, g, b] = match (h / 60.0) as u32 {
        0 => [c, x, 0.0],
        1 => [x, c, 0.0],
        2 => [0.0, c, x],
        3 => [0.0, x, c],
        4 => [x, 0.0, c],
        _ => [c, 0.0, x],
    };
    [r, g, b].map(|v| v + l - c / 2.0)
}

/// The image's dominant vivid color as "#rrggbb", tuned to work as a button background.
pub fn accent_color(image: &Path) -> Option<String> {
    let img = ImageReader::open(image).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let small = img.resize_exact(32, 18, FilterType::Triangle).to_rgba8();
    // 12 hue buckets of (weight, weighted rgb sum)
    let mut buckets = [(0.0f32, [0.0f32; 3]); 12];
    for p in small.pixels() {
        let [r, g, b, a] = p.0;
        if a < 128 {
            continue; // transparent parts of a logo-like image say nothing about its color
        }
        let rgb = [r, g, b].map(|c| c as f32 / 255.0);
        let (max, min) = (rgb[0].max(rgb[1]).max(rgb[2]), rgb[0].min(rgb[1]).min(rgb[2]));
        let sat = if max > 0.0 { (max - min) / max } else { 0.0 };
        if max < 0.15 || min > 0.9 || sat < 0.25 {
            continue; // near-black, near-white or washed out
        }
        let w = sat * max;
        let bucket = &mut buckets[(hsl(rgb).0 / 30.0) as usize % 12];
        bucket.0 += w;
        for (sum, c) in bucket.1.iter_mut().zip(rgb) {
            *sum += w * c;
        }
    }
    let (w, sum) = buckets.into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).filter(|b| b.0 > 0.0)?;
    let (h, s, l) = hsl(sum.map(|c| c / w));
    let [r, g, b] = from_hsl(h, s.max(0.45), l.clamp(0.42, 0.62)).map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hero(dir: &Path) -> PathBuf {
        let p = dir.join("hero.png");
        image::RgbImage::new(1600, 500).save(&p).unwrap();
        p
    }

    #[test]
    fn card_thumbnail_is_640_wide() {
        let d = tempfile::tempdir().unwrap();
        let out = make_card_thumbnail(&hero(d.path()), &d.path().join("o")).unwrap();
        assert_eq!(image::image_dimensions(out).unwrap(), (640, 200));
    }

    #[test]
    fn card_thumbnail_reused_when_fresh() {
        let d = tempfile::tempdir().unwrap();
        let h = hero(d.path());
        let o = d.path().join("o");
        let card = make_card_thumbnail(&h, &o).unwrap();
        std::fs::write(&card, b"marker").unwrap();
        make_card_thumbnail(&h, &o).unwrap();
        assert_eq!(std::fs::read(&card).unwrap(), b"marker");
    }

    #[test]
    fn card_thumbnail_none_for_missing_hero() {
        let d = tempfile::tempdir().unwrap();
        assert!(make_card_thumbnail(&d.path().join("nope.jpg"), d.path()).is_none());
    }

    fn solid(dir: &Path, rgb: [u8; 3]) -> PathBuf {
        let p = dir.join("solid.png");
        image::RgbImage::from_pixel(64, 36, image::Rgb(rgb)).save(&p).unwrap();
        p
    }

    fn rgb_of(hex: &str) -> [f32; 3] {
        assert!(hex.starts_with('#') && hex.len() == 7, "{hex}");
        let c = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap() as f32 / 255.0;
        [c(1), c(3), c(5)]
    }

    #[test]
    fn accent_of_solid_red_is_red() {
        let d = tempfile::tempdir().unwrap();
        let hex = accent_color(&solid(d.path(), [200, 30, 30])).unwrap();
        let [r, g, b] = rgb_of(&hex);
        assert!(r > 0.5 && g < 0.3 && b < 0.3, "{hex}");
    }

    #[test]
    fn accent_none_for_grayscale() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("gray.png");
        image::RgbImage::from_fn(64, 36, |x, _| image::Rgb([(x * 4) as u8; 3])).save(&p).unwrap();
        assert!(accent_color(&p).is_none());
    }

    #[test]
    fn accent_lightness_clamped() {
        let d = tempfile::tempdir().unwrap();
        for rgb in [[20, 20, 90], [255, 150, 190]] {
            let hex = accent_color(&solid(d.path(), rgb)).unwrap();
            let [r, g, b] = rgb_of(&hex);
            let l = (r.max(g).max(b) + r.min(g).min(b)) / 2.0;
            assert!((0.41..=0.63).contains(&l), "{rgb:?} -> {hex} (l = {l})");
        }
    }

    #[test]
    fn accent_none_for_missing_file() {
        let d = tempfile::tempdir().unwrap();
        assert!(accent_color(&d.path().join("nope.jpg")).is_none());
    }

    #[test]
    fn accent_of_1x1_image() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("one.png");
        image::RgbImage::from_pixel(1, 1, image::Rgb([30, 60, 210])).save(&p).unwrap();
        let [r, g, b] = rgb_of(&accent_color(&p).unwrap());
        assert!(b > r && b > g);
    }

    #[test]
    fn accent_ignores_transparent_pixels() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("clear.png");
        image::RgbaImage::from_pixel(64, 36, image::Rgba([220, 20, 20, 0])).save(&p).unwrap();
        assert!(accent_color(&p).is_none());
    }
}
