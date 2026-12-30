//! Les notes de version, dans le programme : montrées au premier lancement d'une nouvelle version, et par « Nouveautés ».
//! Chaque version ajoute sa ligne en tête ; les textes se traduisent comme les autres (voir `langues`).
use crate::{App, ui, updating};
use eframe::egui::{Align2, Context, Id, OpenUrl, Rect, pos2, vec2};

pub const NOTES: &[(&str, &[&str])] = &[
    (
        "0.6.7",
        &[
            later!("Corrigé, PC : désinstaller Decompii en effaçant ses réglages supprimait aussi les jeux de son dossier par défaut ; jeux, captures et copies de sauvegardes restent"),
            later!("Sauvegardes : une copie incomplète est signalée, et un import qui échoue ne change plus rien"),
            later!("Corrigé, PC : si une mise à jour ou une installation échoue, l'ancien programme est remis en place"),
            later!("PC : « Gagner de la place » dit quand le disque n'est pas en NTFS"),
        ],
    ),
    (
        "0.6.6",
        &[
            later!("Connexions : le Wi-Fi, le Bluetooth, le son et la luminosité depuis Decompii, à la manette ; ouvre-les par le bouton aux trois ondes"),
            later!("Les pages, les fenêtres, les listes et les interrupteurs s'animent"),
            later!("« Affichage », en haut de l'accueil, change la disposition et la taille en un appui ; un appui long sur une icône la déplace"),
            later!("Icônes et jaquettes faites par des joueurs : la banque d'images d'iiSU (iiDB), en option, avec ta propre clé"),
            later!("Grandes collections : l'accueil est bien plus léger, et les jaquettes prennent moins de mémoire"),
        ],
    ),
    (
        "0.6.5",
        &[
            later!("18 thèmes complets, de nouveaux accueils et 38 tuiles de personnages ; chaque case a sa taille, sa forme, sa couleur, son image et son mouvement"),
            later!("Couleurs, police, sons et jaquette de chaque jeu au choix ; garde plusieurs accueils, et visite ceux de tes amis quand ils ouvrent leur porte"),
            later!("16 thèmes de jeux cultes, gratuits : cadres, icônes, curseur et musique changent ; et un Pass, des points en jouant pour 16 autres thèmes et 40 pin's"),
            later!("Super Nintendo et NES rejoignent la bibliothèque ; Decompii existe aussi pour Linux, avec les mêmes écrans et réglages"),
            later!("Dessine pour tes amis, sur une feuille ou sur une capture prise en jeu, et continue leurs dessins ; ou crée l'image d'une case, pixel par pixel"),
            later!("Tous tes succès RetroAchievements sur une page, avec ceux qu'il te reste, les plus courants d'abord. Tout se fait à la manette, même écrire et éteindre le PC"),
            later!("Bien moins de processeur et de mémoire ; déplacer une icône de l'accueil ne ferme plus Decompii"),
            later!("Console portable : boutons au choix avec leur test, mode léger et réglage de l'archivage"),
        ],
    ),
    (
        "0.6.4",
        &[
            later!("Un bouton Big Picture reste en haut à droite, sur tous les menus"),
            later!("PC : un jeu dans un .zip s'archive aussi ; le .zip est supprimé une fois le jeu vérifié, et ses sauvegardes suivent"),
            later!("Console portable : les jeux s'archivent aussi, à la demande ou tout seuls en charge, et reviennent au lancement"),
            later!("PC : un jeu GameCube délaissé rend aussi la place de son disque converti, si tu as dit oui ; il se refait au lancement suivant"),
        ],
    ),
    (
        "0.6.3",
        &[
            later!("Petits PC : un mode léger s'active tout seul, avec un fond immobile et moins de mémoire ; il se change dans Réglages"),
            later!("Réduit, caché ou derrière une autre fenêtre, Decompii ne dessine presque plus rien"),
            later!("Grandes collections : les jaquettes qu'on ne voit plus libèrent la mémoire"),
            later!("PC : les jeux compilés prennent environ trois fois moins de place, dès qu'ils sont prêts"),
            later!("Réglages → Stockage : « Gagner de la place » fait maigrir les jeux déjà là, sans rien changer au jeu"),
            later!("PC : un jeu auquel tu ne joues plus s'archive depuis le Stockage, et revient tout seul quand tu le lances"),
            later!("PC : si tu le veux bien, les jeux délaissés depuis un mois s'archivent tout seuls ; Decompii te pose la question une fois"),
        ],
    ),
    (
        "0.6.2",
        &[
            later!("Menu du bas allégé : Moteurs et Stockage sont maintenant dans Réglages"),
            later!("Moteur à mettre à jour : sa tuile montre le logo de la console et une flèche ; les messages du haut sont plus petits, deux à la fois"),
            later!("Corrigé : Decompii se fermait dans une petite fenêtre pendant une compilation"),
            later!("Corrigé : la visite de Deco se suit jusqu'au bout avec Entrée ou A"),
            later!("Corrigé : un disque GameCube abîmé ne vide plus toute la bibliothèque"),
        ],
    ),
    (
        "0.6.1",
        &[
            later!("Mods pour la Nintendo 64, la Game Boy, la Master System et la Mega Drive : choisis-les sur GameBanana, active-les et joue, ta copie du jeu n'est jamais modifiée"),
            later!("Musiques d'une partie des jeux Nintendo 64 dans le juke-box, les menus et l'allumage de la console"),
            later!("Boîtes Game Boy, Color, Advance et Nintendo 64 refaites d'après les vraies : bonne épaisseur, tranche à la couleur du jeu, avec son logo d'origine"),
            later!("Une mise à jour est prête ? Un bouton en haut de tous les écrans y passe tout de suite"),
            later!("Menu du bas : le curseur y reste quand tu changes de page, et « bas » y mène de partout"),
            later!("Copie un jeu dans un de tes dossiers : il apparaît tout seul en quelques secondes, avec ses musiques"),
            later!("Une compilation en cours s'affiche en bas à droite de tous les écrans, avec le temps restant"),
            later!("Nintendo 64 : la cartouche sort de sa boîte et entre dans la console ; bien plus de jeux ont leur image"),
        ],
    ),
    (
        "0.6.0",
        &[
            later!("Accueil façon console : une grille d'icônes qui défile de côté, de une à six rangées, avec les vraies icônes des jeux 3DS et le bandeau du jeu choisi"),
            later!("Mode édition : prends une icône ou fais-la glisser où tu veux, crée des dossiers, choisis tes jeux, tes widgets et tes raccourcis"),
            later!("Thèmes : cinq fournis, et les tiens avec ton image et tes musiques, à renommer ou à offrir à un ami en ligne ; quatre jeux de sons pour l'interface et un son de démarrage par console"),
            later!("Pass de combat gratuit : joue, relève les défis du jour et de la semaine, et gagne 36 récompenses ; tes amis voient ta carte et tes derniers succès ; rien à acheter, rien n'expire"),
            later!("Nintendo 64, Game Boy, Master System et Mega Drive : tes cartouches rejoignent la bibliothèque, avec leurs jaquettes et leurs sauvegardes"),
            later!("Mods : chacun a sa page, avec ses images et sa description ; la place qu'ils prennent, un nettoyage en un geste et le choix du disque"),
            later!("Sur PC, tes jeux se compilent d'avance dès qu'ils sont trouvés, un à la fois ; tout s'arrête quand tu lances un jeu et reprend ensuite"),
            later!("Mises à jour automatiques pour Decompii et ses moteurs, à couper dans Réglages ; adaptateur GameCube et manettes PlayStation et Switch lus directement dans les menus"),
        ],
    ),
    (
        "0.5.1",
        &[
            later!("Android : Decompii se met à jour tout seul depuis GitHub, dès qu'aucun jeu n'est ouvert ; Android demande ton accord la première fois"),
            later!("Test des boutons dans Réglages → Manette : ta manette dessinée selon sa marque, chaque bouton, stick et gâchette s'allume"),
            later!("Mode console sur PC : Decompii s'ouvre en plein écran à l'allumage ; Select + Start tenus ouvrent un menu rapide (reprendre, quitter le jeu, veille, éteindre)"),
            later!("Sauvegardes de jeu copiées avant chaque mise à jour d'un moteur, et à exporter ou importer dans Réglages pour passer d'un appareil à l'autre"),
            later!("Si une nouvelle version de Decompii plante au démarrage sur PC, la précédente revient d'elle-même"),
            later!("Plus rapide : la liste des jeux s'affiche dès l'ouverture, un jeu sélectionné est préparé avant son lancement, les jaquettes et le Mii arrivent plus vite"),
            later!("Création du Mii plus fluide : il change presque aussitôt, en fondu"),
            later!("Thor : toucher l'écran ne fait plus sauter la sélection"),
        ],
    ),
    (
    "0.5.0",
    &[
        later!("Installation sur le PC : menu Démarrer, raccourci, désinstallation par Windows, et lancement au démarrage si tu le veux"),
        later!("Deco te fait visiter Decompii au premier démarrage, en bulles et avec sa petite voix"),
        later!("Widgets pour l'accueil : horloge, batteries, musique, temps de jeu, succès, amis et stockage, à choisir dans Personnaliser"),
        later!("Batterie du PC et des manettes près de l'heure, avec le numéro de chaque joueur et une alerte quand elle faiblit"),
        later!("Manette : chaque bouton se règle dans Réglages"),
        later!("Jaquettes tirées du jeu lui-même quand il n'y en a pas en ligne"),
        later!("Bien plus de musiques : Pokémon X et Y, Kirby Battle Royale, les Pokémon Rumble et d'autres, avec l'écho des séquences"),
        later!("Longues listes : saut d'une lettre à l'autre, et morceaux presque identiques regroupés"),
        later!("Textes qui dépassaient corrigés dans les 12 langues"),
    ],
    ),
];

/// Ce que seul le PC fait : une nouveauté qui en parle n'est pas montrée sur Android.
const PC_ONLY: [&str; 3] = ["PC", "Nintendo 64", "GameCube"];

/// Les nouveautés de cette version-ci.
fn current() -> Vec<&'static str> {
    let notes = NOTES.iter().find(|(v, _)| *v == updating::VERSION).map_or(&[][..], |(_, n)| n);
    notes.iter().copied().filter(|n| !cfg!(target_os = "android") || !PC_ONLY.iter().any(|w| n.contains(w))).collect()
}

impl App {
    /// Au démarrage : Deco présente une version encore jamais lancée, ou ses notes s'ouvrent s'il n'a rien à en dire.
    /// À la toute première installation, sa visite complète passe à la place.
    pub fn greet_version(&mut self) {
        if self.cfg.seen_version != updating::VERSION {
            if self.cfg.welcomed && crate::guide::has_news(&self.cfg.seen_version) {
                self.tour = Some(crate::guide::Tour::new(crate::guide::Told::since(&self.cfg.seen_version)));
            } else {
                self.notes_open = self.cfg.welcomed && !current().is_empty();
            }
            self.cfg.seen_version = updating::VERSION.into();
            self.save();
        }
    }

    pub fn close_notes(&mut self) -> bool {
        std::mem::take(&mut self.notes_open)
    }

    pub fn show_notes(&mut self, ctx: &Context) {
        let pal_text = || self.ux.pal.text;
        if !self.notes_open {
            return;
        }
        (self.ux.first, self.ux.last) = (None, None);
        let notes = current();
        // La hauteur suit les lignes vraiment écrites : une traduction plus longue prend une ligne de plus.
        let (wide, width) = (760.0, 760.0 - 90.0);
        let measure = ctx.layer_painter(eframe::egui::LayerId::background());
        let lines: f32 = notes.iter().map(|n| measure.layout(crate::langue::t(n).into(), ui::font(15.5, false), pal_text(), width).size().y.min(3.0 * 22.0) + 10.0).sum();
        let room = self.upper.map_or(ctx.content_rect().height() - 40.0, |top| top.height() - ui::BAR - 16.0);
        let size = vec2(wide, (26.0 + 36.0 + 16.0 + lines + 96.0).min(room));
        let beside = ui::popup(ctx, "nouveautés", size, 150, self.upper, |ui, rect| {
            let (pal, p) = (self.ux.pal, ui.painter().clone());
            self.ux.shadow(&p, rect, 30.0, 24);
            ui::gradient(&p, rect, 30.0, [pal.plate[1], pal.bg[0]]);
            let title = ui::text(&p, rect.min + vec2(32.0, 26.0), Align2::LEFT_TOP, &tr!("Nouveautés de Decompii {0}", updating::VERSION), 26.0, true, pal.text, rect.width() - 64.0);
            let mut y = title.bottom() + 16.0;
            let width = rect.width() - 90.0;
            for note in notes {
                p.circle_filled(pos2(rect.left() + 40.0, y + 10.0), 4.5, pal.accent);
                y = ui::paragraph(&p, pos2(rect.left() + 56.0, y), crate::langue::t(note), 15.5, false, pal.text, width, 3).bottom() + 10.0;
            }
            self.ux.spoken = tr!("Nouveautés de Decompii {0}", updating::VERSION);
            let slot = |i: f32| Rect::from_min_size(pos2(rect.left() + 32.0 + i * 254.0, rect.bottom() - 70.0), vec2(238.0, 44.0));
            if self.ux.button(ui, slot(0.0), Id::unique("nouveautés vues"), tr!("Super !"), ui::Kind::Primary) {
                self.notes_open = false;
            }
            if self.ux.button(ui, slot(1.0), Id::unique("toutes les versions"), tr!("Toutes les versions"), ui::Kind::Plain) {
                ctx.open_url(OpenUrl::new_tab(format!("https://github.com/{}/releases", updating::REPO)));
            }
        });
        if beside {
            self.notes_open = false;
        } else if self.notes_open && !self.ux.aside && self.ux.last.is_none() && self.ux.refocus.is_none() {
            self.ux.refocus = self.ux.first;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_version_has_its_notes() {
        assert!(!current().is_empty(), "ajouter les nouveautés de {} dans notes.rs", updating::VERSION);
        assert_eq!(NOTES[0].0, updating::VERSION, "la version la plus récente en tête");
    }
}
