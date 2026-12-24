//! What each section looks like, and which applications to show in which order.
use crate::app::{
    Color32, Icon, amber,
    apps::{Installed, Kind, Library, Origin},
    blue, heat, purple, secondary, settings, teal, tertiary, tr,
};
use chrono::{DateTime, Datelike, Local, TimeZone};

/// Glyph, lobes and color that identify a section before reading its name.
pub(super) fn look(kind: Kind) -> (Icon, usize, Color32) {
    let mix = |a: Color32, b: Color32| a.lerp_to_gamma(b, 0.5);
    match kind {
        Kind::Internet => (Icon::Globe, 8, blue()),
        Kind::Development => (Icon::Code, 6, purple()),
        Kind::Office => (Icon::Document, 4, amber()),
        Kind::Media => (Icon::Music, 9, mix(purple(), heat(1.))),
        Kind::Graphics => (Icon::Picture, 5, heat(0.75)),
        Kind::Games => (Icon::Gamepad, 7, heat(0.)),
        Kind::Learning => (Icon::Graduation, 10, heat(0.25)),
        Kind::System => (Icon::Gear, 12, teal()),
        Kind::Utilities => (Icon::Toolbox, 5, mix(teal(), blue())),
        Kind::Terminal => (Icon::Terminal, 4, tertiary()),
        Kind::Other => (Icon::More, 8, mix(secondary(), tertiary())),
    }
}

pub(super) fn origin(origin: Origin) -> (Icon, &'static str, &'static str) {
    match origin {
        Origin::Repository => (
            Icon::Shield,
            tr("Repositorio", "Repository"),
            tr(
                "Paquete firmado por la distribución",
                "Package signed by the distribution",
            ),
        ),
        Origin::Aur => (
            Icon::Hammer,
            "AUR",
            tr("Compilado en este equipo", "Built on this computer"),
        ),
        Origin::Deb | Origin::Rpm => (
            Icon::Shield,
            if origin == Origin::Deb { "DEB" } else { "RPM" },
            tr(
                "Instalado con el gestor de paquetes",
                "Installed by the package manager",
            ),
        ),
        Origin::Snap => (
            Icon::Package,
            "Snap",
            tr(
                "Trae consigo todo lo que necesita",
                "It brings everything that it needs",
            ),
        ),
        Origin::Flatpak => (
            Icon::Package,
            "Flatpak",
            tr(
                "Aislado del resto del sistema",
                "Isolated from the rest of the system",
            ),
        ),
        Origin::AppImage => (
            Icon::Disk,
            "AppImage",
            tr("Un único archivo portable", "A single portable file"),
        ),
        Origin::Local => (
            Icon::System,
            "Local",
            tr(
                "No pertenece a ningún paquete",
                "It does not belong to any package",
            ),
        ),
    }
}

/// Lobes, color and symbol of an application without an icon, always the same for one name.
pub(super) fn monogram(app: &Installed) -> (usize, Color32, String) {
    let seed = app.id.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    let colors = [
        teal(),
        blue(),
        purple(),
        amber(),
        tertiary(),
        purple().lerp_to_gamma(heat(1.), 0.5),
        heat(0.75),
    ];
    let name = app.title();
    let mut words = name
        .split(|c: char| !c.is_alphanumeric())
        .filter_map(|word| word.chars().next());
    let first = words.next().unwrap_or('?');
    let second = words
        .next()
        .or_else(|| name.chars().filter(|c| c.is_alphanumeric()).nth(1));
    (
        [4, 5, 6, 7, 8, 9, 10, 12][seed as usize % 8],
        colors[(seed >> 8) as usize % colors.len()],
        first
            .to_uppercase()
            .chain(second.into_iter().flat_map(char::to_lowercase))
            .collect(),
    )
}

impl Installed {
    pub(super) fn title(&self) -> &str {
        &self.name[usize::from(settings::current().english)]
    }
    pub(super) fn summary(&self) -> &str {
        &self.about[usize::from(settings::current().english)]
    }
    /// Everything that a tile may have to cut.
    pub(super) fn full(&self) -> String {
        let (title, summary) = (self.title(), self.summary());
        if summary.is_empty() || summary == title {
            return title.into();
        }
        format!("{title}\n{summary}")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Order {
    #[default]
    Name,
    Size,
    Recent,
}

impl Order {
    pub const ALL: [Self; 3] = [Self::Name, Self::Size, Self::Recent];

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => tr("De la A a la Z", "A to Z"),
            Self::Size => tr("Más pesadas primero", "Largest first"),
            Self::Recent => tr("Más recientes primero", "Most recent first"),
        }
    }

    /// `apps` arrives sorted by name, and ties keep that order.
    pub fn sort(self, library: &Library, apps: &mut [usize]) {
        let app = |i: &usize| &library.apps[*i];
        match self {
            Self::Name => {}
            Self::Size => apps.sort_by_key(|i| std::cmp::Reverse(app(i).size)),
            Self::Recent => apps.sort_by_key(|i| std::cmp::Reverse(app(i).installed)),
        }
    }
}

/// Lower case without the accents that people skip when they search.
pub(super) fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// Everything the search looks at. The names go first, one per line, and the section last.
pub(super) fn haystack(app: &Installed) -> String {
    let mut text = [&app.name[..], &app.about[..]].concat().join("\n");
    let extras = app.package.iter().chain(&app.programs);
    for extra in extras.chain([&app.keywords, &app.kind.labels().join(" ")]) {
        text.push('\n');
        text.push_str(extra);
    }
    fold(&text)
}

/// Applications with every word of `query`. Those named like it come first, and those that only
/// share the section last.
pub(super) fn search(library: &Library, hay: &[String], query: &str, order: Order) -> Vec<usize> {
    let query = fold(query.trim());
    let mut found: Vec<_> = (0..hay.len())
        .filter(|i| query.split_whitespace().all(|word| hay[*i].contains(word)))
        .collect();
    found.sort_by_cached_key(|i| fold(library.apps[*i].title()));
    order.sort(library, &mut found);
    if order == Order::Name {
        found.sort_by_key(|i| {
            let (own, _) = hay[*i].rsplit_once('\n').unwrap_or_default();
            let mut names = own.lines().take(2);
            if names.clone().any(|name| name.starts_with(&query)) {
                0
            } else if names.any(|name| name.contains(&query)) {
                1
            } else {
                2 + u8::from(!query.split_whitespace().all(|word| own.contains(word)))
            }
        });
    }
    found
}

fn local(at: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(at, 0).single()
}

/// Calendar distance in the largest unit that still says something.
pub(super) fn ago(at: i64, now: i64) -> String {
    let days = match (local(at), local(now)) {
        (Some(at), Some(now)) => (now.date_naive() - at.date_naive()).num_days(),
        _ => (now - at) / 86_400,
    };
    match days {
        ..=0 => tr("Hoy", "Today").into(),
        1 => tr("Ayer", "Yesterday").into(),
        2..=13 => trf!("Hace {days} días", "{days} days ago"),
        14..=59 => trf!("Hace {} semanas", "{} weeks ago", days / 7),
        60..=729 => trf!("Hace {} meses", "{} months ago", days / 30),
        _ => trf!("Hace {} años", "{} years ago", days / 365),
    }
}

pub(super) fn exact(at: i64) -> String {
    let Some(time) = local(at) else {
        return String::new();
    };
    let (day, month) = (time.day(), time.month());
    let (first, second) = if settings::current().english {
        (month, day)
    } else {
        (day, month)
    };
    let hour = time.format(if settings::current().twelve {
        "%I:%M %p"
    } else {
        "%H:%M"
    });
    format!("{first}/{second}/{}  ·  {hour}", time.year())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::app::apps::Folder;

    pub fn app(id: &str, kind: Kind, size: u64, installed: i64) -> Installed {
        Installed {
            id: id.into(),
            name: [id.into(), id.into()],
            about: ["Edición de imágenes".into(), "Image editing".into()],
            keywords: String::new(),
            kind,
            origin: Origin::Repository,
            icon: None,
            package: Some(format!("{id}-bin")),
            version: "1.2.3-1".into(),
            size,
            installed,
            programs: vec![id.to_lowercase()],
        }
    }

    pub fn library(apps: Vec<Installed>) -> Library {
        let folders: Vec<_> = Kind::ALL
            .into_iter()
            .filter_map(|kind| {
                let members: Vec<_> = (0..apps.len()).filter(|i| apps[*i].kind == kind).collect();
                (!members.is_empty()).then(|| Folder {
                    kind,
                    size: members.iter().map(|i| apps[*i].size).sum(),
                    apps: members,
                })
            })
            .collect();
        Library {
            size: folders.iter().map(|f| f.size).sum(),
            folders,
            apps,
        }
    }

    #[test]
    fn search_ignores_accents_and_ranks_names_first() {
        let mut apps = vec![
            app("Zeta", Kind::Office, 9, 1),
            app("Gimp", Kind::Graphics, 5, 3),
            app("Imagen", Kind::Graphics, 1, 2),
        ];
        apps[0].about = ["Planillas".into(), "Sheets".into()];
        let library = library(apps);
        let hay: Vec<_> = library.apps.iter().map(haystack).collect();
        let find = |query, order| search(&library, &hay, query, order);
        assert_eq!(find("IMAGEN", Order::Name), [2, 1]);
        assert_eq!(find("edicion", Order::Size), [1, 2]);
        assert_eq!(find("image editing", Order::Recent), [1, 2]);
        assert_eq!(find("zeta-bin", Order::Name), [0]);
        assert!(find("gimp zeta", Order::Name).is_empty());
    }

    #[test]
    fn search_knows_what_programs_do_and_where_they_are() {
        let mut apps = vec![
            app("Chromium", Kind::Internet, 1, 1),
            app("Sweeper", Kind::Games, 1, 1),
            app("Atlas", Kind::Utilities, 1, 1),
            app("Games Center", Kind::System, 1, 1),
        ];
        apps[0].keywords = "Navegador web Web Browser".into();
        apps[2].keywords = "game;mods;games;".into();
        let library = library(apps);
        let hay: Vec<_> = library.apps.iter().map(haystack).collect();
        let find = |query| search(&library, &hay, query, Order::Name);
        assert_eq!(find("navegador"), [0]);
        assert_eq!(find("juegos"), [1]);
        // Its name, then what it says about itself, then its section.
        assert_eq!(find("games"), [3, 2, 1]);
    }

    #[test]
    fn orders_are_stable_after_the_name() {
        let library = library(vec![
            app("A", Kind::Office, 1, 5),
            app("B", Kind::Office, 7, 5),
            app("C", Kind::Office, 7, 9),
        ]);
        let sorted = |order: Order| {
            let mut apps = vec![0, 1, 2];
            order.sort(&library, &mut apps);
            apps
        };
        assert_eq!(sorted(Order::Name), [0, 1, 2]);
        assert_eq!(sorted(Order::Size), [1, 2, 0]);
        assert_eq!(sorted(Order::Recent), [2, 0, 1]);
    }

    #[test]
    fn dates_use_the_largest_useful_unit() {
        let now = 1_790_000_000;
        let day = 86_400;
        let expected = [
            (-5, "Today"),
            (0, "Today"),
            (1, "Yesterday"),
            (13, "13 days ago"),
            (15, "2 weeks ago"),
            (95, "3 months ago"),
            (800, "2 years ago"),
        ];
        for (days, text) in expected {
            assert_eq!(ago(now - days * day, now), text);
        }
    }

    #[test]
    fn monograms_are_stable_and_short() {
        let named = |name: &str| monogram(&app(name, Kind::Terminal, 0, 0));
        assert_eq!(named("ffmpeg").2, "Ff");
        assert_eq!(named("git-lfs").2, "Gl");
        assert_eq!(named("7").2, "7");
        assert_eq!(named("ripgrep").0, named("ripgrep").0);
    }
}
