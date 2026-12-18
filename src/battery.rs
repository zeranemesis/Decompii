//! Les batteries : celle de l'appareil et celles des manettes, en jauges à côté de l'heure.
use crate::ui::{self, AMBER, CORAL, GREEN};
use eframe::egui::{Color32, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};

/// En dessous, une annonce prévient, une fois.
pub const LOW: u8 = 15;

#[derive(Clone, Debug, PartialEq)]
pub struct Charge {
    /// Vide pour l'appareil lui-même.
    pub name: String,
    pub percent: u8,
    pub charging: bool,
}

/// Ce que donne Android (voir `Ecran.batteries`) : une ligne par batterie, « nom|pour cent|1 si elle charge ».
pub fn parse(lines: &str) -> Vec<Charge> {
    lines
        .lines()
        .filter_map(|line| {
            let mut parts = line.rsplitn(3, '|');
            let charging = parts.next()? == "1";
            let percent = parts.next()?.parse::<u8>().ok()?.min(100);
            Some(Charge { name: parts.next()?.to_string(), percent, charging })
        })
        .collect()
}

/// La batterie du PC portable ; rien sur un fixe.
#[cfg(windows)]
pub fn device() -> Option<Charge> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    // SAFETY: la structure est à nous, et la fonction ne fait que la remplir.
    if unsafe { GetSystemPowerStatus(&mut s) } == 0 || s.BatteryFlag & 128 != 0 || s.BatteryFlag == 255 || s.BatteryLifePercent > 100 {
        return None;
    }
    Some(Charge { name: String::new(), percent: s.BatteryLifePercent, charging: s.ACLineStatus == 1 })
}

#[cfg(all(unix, not(target_os = "android")))]
pub fn device() -> Option<Charge> {
    let dir = std::fs::read_dir("/sys/class/power_supply").ok()?.flatten().map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("BAT")))?;
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).ok().map(|s| s.trim().to_string());
    let percent = read("capacity")?.parse::<u8>().ok()?.min(100);
    Some(Charge { name: String::new(), percent, charging: matches!(read("status").as_deref(), Some("Charging" | "Full")) })
}

#[cfg(target_os = "android")]
pub fn device() -> Option<Charge> {
    None
}

/// Vert, puis orange sous la moitié, rouge sous un cinquième ; vert en charge.
pub fn color(c: &Charge) -> Color32 {
    match c.percent {
        _ if c.charging => GREEN,
        0..=20 => CORAL,
        21..=50 => AMBER,
        _ => GREEN,
    }
}

/// Les jauges, de droite à gauche à partir de `right` ; rend le bord gauche de la dernière.
pub fn draw(p: &Painter, right: Pos2, charges: &[Charge], ink: Color32) -> f32 {
    let mut x = right.x;
    for c in charges.iter().rev() {
        let body = Rect::from_min_size(pos2(x - 26.0, right.y - 6.5), vec2(23.0, 13.0));
        p.rect_filled(Rect::from_min_size(pos2(body.right() + 0.5, right.y - 3.0), vec2(2.5, 6.0)), 1.0, ink);
        p.rect_stroke(body, 3.0, Stroke::new(1.5, ink), StrokeKind::Inside);
        let inner = body.shrink(3.0);
        let fill = inner.with_max_x(inner.left() + inner.width() * (c.percent.max(4) as f32 / 100.0));
        p.rect_filled(fill, 1.0, color(c));
        if c.charging {
            let m = inner.center();
            p.line(vec![m + vec2(1.5, -5.0), m + vec2(-2.0, 0.5), m + vec2(2.0, -0.5), m + vec2(-1.5, 5.0)], Stroke::new(1.6, ink));
        }
        x = body.left();
        if !c.name.is_empty() {
            ui::icon(p, pos2(x - 12.0, right.y), 6.0, ui::Icon::Pad, ink);
            x -= 20.0;
        }
        x -= 10.0;
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_lines_are_read() {
        let found = parse("|85|0\nXbox | Wireless|12|1\nabîmé|x|0\n");
        assert_eq!(found, [Charge { name: String::new(), percent: 85, charging: false }, Charge { name: "Xbox | Wireless".into(), percent: 12, charging: true }]);
        assert_eq!([5, 30, 80].map(|percent| color(&Charge { name: String::new(), percent, charging: false })), [CORAL, AMBER, GREEN]);
    }
}
