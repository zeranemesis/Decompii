//! Ce que partagent les séquenceurs : jouer un échantillon à la bonne hauteur, puis rendre un morceau propre.
use crate::music::Sound;

pub const RATE: u32 = 32_000;
/// Les consoles recalculent volumes et hauteurs tous les 80 échantillons.
pub const STEP: usize = 80;
/// Au-delà, le morceau est coupé en fondu.
pub const LONGEST: f64 = 240.0;
/// Durée du fondu, une fois la boucle jouée.
pub const FADE: f64 = 6.0;
/// Une boucle plus courte est rejouée jusque-là.
pub const LOOPED: f64 = 60.0;

pub struct Wave {
    /// Un échantillon muet devant et trois derrière : l'interpolation ne sort jamais du tableau.
    samples: Vec<f32>,
    pub turn: Option<usize>,
    end: usize,
}

impl Wave {
    /// `turn` : début et fin de la partie qui tourne en rond.
    pub fn new(pcm: &[i16], turn: Option<(usize, usize)>) -> Option<Wave> {
        let turn = turn.filter(|(from, to)| from < to && *from < pcm.len());
        let end = turn.map_or(pcm.len(), |(_, to)| to.min(pcm.len()));
        let mut samples = vec![0.0];
        samples.extend(pcm[..end].iter().map(|s| *s as f32 / 32768.0));
        let from = turn.map(|(from, _)| from);
        samples.extend((0..3).map(|i| from.map_or(0.0, |from| pcm[from + i % (end - from)] as f32 / 32768.0)));
        (end > 0).then_some(Wave { samples, turn: from, end })
    }
}

/// La tête de lecture d'une note.
#[derive(Default)]
pub struct Head {
    pub at: f64,
    ears: Option<[f32; 2]>,
}

impl Head {
    /// Ajoute la note à `out`, en glissant vers le nouveau volume de chaque oreille. Faux : l'échantillon est fini.
    pub fn mix(&mut self, wave: &Wave, step: f64, goal: [f32; 2], out: &mut [f32]) -> bool {
        let step = if step.is_finite() { step.clamp(0.0, 64.0) } else { 0.0 };
        let mut ears = self.ears.unwrap_or(goal);
        let slope = [0, 1].map(|e| (goal[e] - ears[e]) * 2.0 / out.len() as f32);
        for pair in out.chunks_exact_mut(2) {
            if self.at >= wave.end as f64 {
                let Some(from) = wave.turn else { return false };
                self.at = from as f64 + (self.at - wave.end as f64) % (wave.end - from) as f64;
            }
            let i = self.at as usize;
            let t = (self.at - i as f64) as f32;
            let [a, b, c, d] = wave.samples[i..i + 4] else { return false };
            let value = b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)));
            for e in 0..2 {
                ears[e] += slope[e];
                pair[e] += value * ears[e];
            }
            self.at += step;
        }
        self.ears = Some(goal);
        true
    }
}

/// La réverbération du bus d'effet : quatre peignes et deux passe-tout par oreille (Freeverb), le réglage le plus courant
/// des jeux ; la vraie est réglée par le code du jeu, que l'on n'a pas.
pub struct Reverb {
    combs: [[(Vec<f32>, usize, f32); 4]; 2],
    passes: [[(Vec<f32>, usize); 2]; 2],
}

impl Default for Reverb {
    fn default() -> Reverb {
        // Les longueurs de Freeverb, ramenées de 44,1 à 32 kHz ; l'oreille droite un peu plus longue.
        let combs = [0, 17].map(|spread| [810, 862, 927, 984].map(|n| (vec![0.0; n + spread], 0, 0.0)));
        let passes = [0, 17].map(|spread| [403, 320].map(|n| (vec![0.0; n + spread], 0)));
        Reverb { combs, passes }
    }
}

impl Reverb {
    const FEEDBACK: f32 = 0.84;
    const DAMP: f32 = 0.2;
    const WET: f32 = 0.06;

    /// Ajoute à `out` l'écho de `send`, deux oreilles entrelacées.
    pub fn add(&mut self, send: &[f32], out: &mut [f32]) {
        for (pair, input) in out.chunks_exact_mut(2).zip(send.chunks_exact(2)) {
            let x = (input[0] + input[1]) * Self::WET;
            for ear in 0..2 {
                let mut y = 0.0;
                for (line, at, low) in &mut self.combs[ear] {
                    let o = line[*at];
                    *low = o * (1.0 - Self::DAMP) + *low * Self::DAMP;
                    line[*at] = x + *low * Self::FEEDBACK;
                    *at = (*at + 1) % line.len();
                    y += o;
                }
                for (line, at) in &mut self.passes[ear] {
                    let o = line[*at];
                    line[*at] = y + o * 0.5;
                    *at = (*at + 1) % line.len();
                    y = o - y;
                }
                pair[ear] += y;
            }
        }
    }
}

/// Fondu à partir de `fade` secondes, silence final coupé, et volume ramené juste sous le maximum.
pub fn finish(mut samples: Vec<f32>, fade: Option<f64>) -> Option<Sound> {
    if let Some(from) = fade {
        let from = (from * RATE as f64) as usize * 2;
        let len = samples.len().saturating_sub(from).max(1) as f32;
        samples.iter_mut().skip(from).enumerate().for_each(|(i, s)| *s *= (1.0 - i as f32 / len).powi(2));
    }
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let last = samples.iter().rposition(|s| s.abs() > peak * 0.001)?;
    samples.truncate((last / 2 + 1) * 2);
    samples.iter_mut().for_each(|s| *s *= 0.9 / peak);
    Some(Sound { rate: RATE, channels: 2, samples })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_looped_wave_keeps_its_pitch() {
        // 64 échantillons par tour à 32 kHz, lus à vitesse 1,5 : 750 Hz, soit 750 passages par zéro montants par seconde.
        let pcm: Vec<i16> = (0..128).map(|i| ((i as f64 / 64.0 * std::f64::consts::TAU).sin() * 20000.0) as i16).collect();
        let wave = Wave::new(&pcm, Some((64, 128))).unwrap();
        let (mut head, mut out) = (Head::default(), vec![0.0; RATE as usize * 2]);
        assert!(out.chunks_mut(STEP * 2).all(|block| head.mix(&wave, 1.5, [0.5, 0.25], block)));
        let left: Vec<f32> = out.iter().step_by(2).copied().collect();
        let rises = left.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((749..=751).contains(&rises), "{rises}");
        assert!((out[2 * 1000] - 2.0 * out[2 * 1000 + 1]).abs() < 1e-6);
        assert!(!Head::default().mix(&Wave::new(&pcm, None).unwrap(), 2.0, [1.0; 2], &mut [0.0; 400]));
        assert!(Wave::new(&[], None).is_none() && Wave::new(&pcm, Some((5, 5))).unwrap().turn.is_none());
        assert!(finish(vec![0.0; 10], None).is_none());
    }

    #[test]
    fn the_echo_follows_the_sound_and_dies_out() {
        let mut room = Reverb::default();
        let mut send = vec![0.0; RATE as usize * 2 * 4];
        send[0] = 1.0;
        let mut out = vec![0.0; send.len()];
        room.add(&send, &mut out);
        let energy = |s: &[f32]| s.iter().map(|v| v * v).sum::<f32>();
        let second = RATE as usize * 2;
        assert_eq!(out[0], 0.0); // rien avant le premier retour
        assert!(energy(&out[..second]) > 0.0 && energy(&out[3 * second..]) < energy(&out[..second]) * 0.01);
    }
}
