//! Ce que Decompii demande au système : veille et arrêt, volume, fenêtres et processus des jeux. Chaque système a son fichier.
#[cfg_attr(windows, path = "window/windows.rs")]
#[cfg_attr(not(windows), path = "window/linux.rs")]
mod os;

pub use os::*;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
pub enum Power {
    Sleep,
    Off,
    Restart,
}

/// Un processus et tous ceux lancés par lui : python lance le jeu.
fn family(root: u32, all: &[(u32, u32)]) -> Vec<u32> {
    let mut family = vec![root];
    let mut i = 0;
    while i < family.len() {
        let parent = family[i];
        let children: Vec<u32> = all.iter().filter(|(id, p)| *p == parent && !family.contains(id)).map(|(id, _)| *id).collect();
        family.extend(children);
        i += 1;
    }
    family
}

/// Une image lue en bleu, vert, rouge, vide ; `None` si elle est d'une seule couleur : la fenêtre ne s'est pas laissé lire.
fn picture(w: u32, h: u32, dots: &[u8]) -> Option<image::RgbImage> {
    let rgb: Vec<u8> = dots.chunks_exact(4).flat_map(|c| [c[2], c[1], c[0]]).collect();
    rgb.chunks_exact(3).any(|c| c != &rgb[..3]).then(|| image::RgbImage::from_raw(w, h, rgb)).flatten()
}

/// Jamais plus d'images que l'écran n'en montre, même si le pilote est réglé pour ne pas l'attendre.
pub struct Beat(Instant);

impl Beat {
    pub fn new() -> Beat {
        Beat(Instant::now())
    }

    /// `hertz` : la fréquence de l'écran où est la fenêtre. 0 et 1 veulent dire « inconnue ».
    pub fn wait(&mut self, hertz: Option<f32>) {
        let gap = hertz.filter(|&hz| hz > 1.0).map_or(Duration::ZERO, |hz| Duration::from_secs_f32(0.97 / hz));
        std::thread::sleep(self.turn(Instant::now(), gap));
    }

    /// Combien attendre. Une image d'avance est permise : celles que l'écran cadence déjà n'attendent jamais.
    fn turn(&mut self, now: Instant, gap: Duration) -> Duration {
        let left = self.0.saturating_duration_since(now);
        self.0 = self.0.max(now.checked_sub(gap).unwrap_or(now)) + gap;
        left
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn frames_never_outrun_the_screen() {
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let ms = Duration::from_micros;
        // Calées sur l'écran, à un peu près : aucune attente.
        let mut beat = super::Beat(start);
        for i in 0..100u64 {
            assert_eq!(beat.turn(start + ms(i * 10_000 + i % 3 * 900), ms(9_700)), Duration::ZERO);
        }
        // Un pilote qui n'attend pas : 100 images prennent bien 100 tours.
        let (mut beat, mut now) = (super::Beat(start), start);
        for _ in 0..100 {
            now += beat.turn(now, ms(9_700)) + ms(500);
        }
        assert!(now - start > ms(98 * 9_700));
    }

    #[test]
    fn the_game_is_found_behind_its_launcher() {
        // 10 lance python (20), qui lance le jeu (30) ; 40 est à quelqu'un d'autre, et 10 se croit son propre père.
        let all = [(30, 20), (10, 10), (20, 10), (40, 1)];
        assert_eq!(super::family(10, &all), [10, 20, 30]);
        assert!(super::processes().iter().any(|(id, _)| *id == std::process::id()));
    }
}
