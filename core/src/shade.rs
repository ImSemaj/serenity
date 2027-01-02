//! Picks a deep background shade from a picture. The lightness is fixed, so white text stays readable even over snow.

/// Takes RGB pixels and gives a color such as "#1b2a33".
pub fn shade_of(pixels: &[u8]) -> String {
    #[derive(Clone, Copy, Default)]
    struct Bin {
        weight: f64,
        x: f64,
        y: f64,
        saturation: f64,
    }
    let mut bins = [Bin::default(); 24];
    let mut colorful = 0.0;
    let count = pixels.len() / 3;
    for pixel in pixels.chunks_exact(3) {
        let (h, s, l) = to_hsl(pixel[0], pixel[1], pixel[2]);
        // Near-black and near-white pixels carry a hue nobody can see.
        let weight = s * (1.0 - (2.0 * l - 1.0).abs());
        colorful += weight;
        let bin = &mut bins[((h / 15.0) as usize).min(23)];
        bin.weight += weight;
        bin.x += weight * h.to_radians().cos();
        bin.y += weight * h.to_radians().sin();
        bin.saturation += weight * s;
    }
    if count == 0 || colorful / (count as f64) < 0.02 {
        return to_hex(210.0, 0.12, 0.11); // Black and white picture.
    }
    // Neighbours count too, so one color split across two bins still wins.
    let score = |i: usize| bins[i].weight + 0.5 * (bins[(i + 1) % 24].weight + bins[(i + 23) % 24].weight);
    let best = bins[(0..24).fold(0, |top, i| if score(i) > score(top) { i } else { top })];
    let hue = (best.y.atan2(best.x).to_degrees() + 360.0) % 360.0;
    to_hex(hue, (best.saturation / best.weight * 0.75).clamp(0.2, 0.46), 0.13)
}

pub fn shade_of_file(bytes: &[u8]) -> Option<String> {
    let picture = image::load_from_memory(bytes).ok()?.thumbnail(64, 64).to_rgb8();
    Some(shade_of(picture.as_raw()))
}

fn to_hsl(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let (r, g, b) = (f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0);
    let max = r.max(g).max(b);
    let range = max - r.min(g).min(b);
    let l = max - range / 2.0;
    if range == 0.0 {
        return (0.0, 0.0, l);
    }
    let turn = if max == r { ((g - b) / range).rem_euclid(6.0) } else if max == g { (b - r) / range + 2.0 } else { (r - g) / range + 4.0 };
    (turn * 60.0, range / (1.0 - (2.0 * l - 1.0).abs()), l)
}

fn to_hex(h: f64, s: f64, l: f64) -> String {
    let part = |n: f64| {
        let k = (n + h / 30.0) % 12.0;
        let value = l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
        (value * 255.0).round() as u8
    };
    format!("#{:02x}{:02x}{:02x}", part(0.0), part(8.0), part(4.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_the_hue_and_stays_dark() {
        assert_eq!(shade_of(&[200, 40, 40].repeat(50)), to_hex(0.0, 0.46, 0.13));
        assert_eq!(shade_of(&[128, 128, 128].repeat(50)), to_hex(210.0, 0.12, 0.11));
    }
}
