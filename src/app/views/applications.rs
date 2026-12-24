//! Installed applications: a shelf of folders whose icons fly into a grid and into the hero.
mod controls;
mod hero;
mod layout;
mod motion;
mod order;
mod paint;
#[cfg(test)]
mod tests;

use crate::app::{
    App, Cue, Icon, Page, age,
    apps::{Kind, Library, Shelf},
    feedback, muted,
    process_icons::ProcessIcons,
    settings, shapes, spring, tr, with_alpha,
};
use eframe::egui::{self, Painter, Pos2, Rect, Response, Stroke, Ui, pos2, vec2};
use layout::Grid;
use motion::{Entry, Flock, OPEN, Spot, Spring, Sprite};
use order::{Order, look};

const ROUND: f32 = 22.;
/// The margin below the page.
const UNDER: f32 = 22.;

/// What fills the page under the search.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Place {
    #[default]
    Shelf,
    /// Position in `Library::folders`.
    Folder(usize),
    Results,
}

#[derive(Default)]
pub(crate) struct AppsView {
    /// Focus the search on the next frame.
    pub(crate) focus: bool,
    open: Option<Kind>,
    query: String,
    order: Order,
    selected: Option<usize>,
    /// Id of the selected application, to find it again in a refreshed library.
    picked: String,
    tracked: Option<std::time::Instant>,
    cache: Cache,
    motion: Motion,
}

/// Lists that only change with the library, the search or the order.
#[derive(Default)]
struct Cache {
    source: Option<(usize, usize)>,
    hay: Vec<String>,
    /// Members of each folder by relevance, for its cover.
    covers: Vec<Vec<usize>>,
    /// Members of each folder that take the most space, one per package.
    heavy: Vec<Vec<usize>>,
    largest: usize,
    /// What `shown` answers: section, search, order and language.
    list: Option<(Option<Kind>, String, Order, bool)>,
    shown: Vec<usize>,
    /// The largest size among `shown`.
    peak: u64,
    /// Results in each folder.
    hits: Vec<usize>,
}

#[derive(Default)]
struct Motion {
    place: Place,
    before: Place,
    /// When `place` changed.
    since: f64,
    /// When the first library arrived.
    ready: f64,
    clock: f64,
    /// How open each folder is, and the results after them.
    surfaces: Vec<Spring<1>>,
    /// How much the sections and the order have entered the bar.
    bar: Spring<2>,
    /// The last folder, which the bar still shows while it closes.
    section: usize,
    flock: Flock,
    area: Option<Rect>,
    scroll: f32,
    shelf_scroll: f32,
    rewind: bool,
    /// `None` until something is shown, so the first subject does not make an entrance.
    hero: Option<hero::Turn>,
    /// Folder or application under the pointer, in the vessel and in the content.
    hot: [Option<usize>; 2],
    /// A folder or an icon has the keyboard focus.
    keys: bool,
    /// Takes the keyboard focus on the next frame, since what had it is gone.
    heir: Option<egui::Id>,
    /// Where the last click was.
    tapped: Option<Pos2>,
    /// Color, tide and wave of the open surface.
    glass: Option<Spring<6>>,
}

/// What stays still under the icon of a tile.
struct Ground {
    app: usize,
    cell: Rect,
    hover: f32,
    /// Size on disk compared to the largest one, while that is the order.
    level: f32,
    focus: bool,
}

struct Stage<'a> {
    library: &'a Library,
    shelf: &'a Shelf,
    icons: &'a mut ProcessIcons,
    view: &'a mut AppsView,
    now: f64,
    dt: f32,
    /// Seconds since the page or the library appeared.
    elapsed: f32,
    /// The click of this frame only completes a double one.
    again: bool,
    /// Settings or a process are on top.
    covered: bool,
    moving: bool,
}

impl App {
    pub(crate) fn apps_page(&mut self, ui: &mut Ui) {
        self.apps.load(ui.ctx());
        Self::page_title(
            ui,
            tr("Aplicaciones", "Applications"),
            tr(
                "Todo lo que tenés instalado",
                "Everything you have installed",
            ),
        );
        if ui.is_sizing_pass() {
            return;
        }
        if self.apps.library().is_some() && self.apps_view.tracked != Some(self.last_tick) {
            self.apps.track(&self.process_rows);
            self.apps_view.tracked = Some(self.last_tick);
        }
        let covered = self.panel.visible() || self.process_drawer_open;
        let Some(library) = self.apps.library() else {
            waiting(ui);
            return;
        };
        if library.apps.is_empty() {
            let height = ui.available_height().min(260.);
            shapes::placeholder(
                ui,
                height,
                Icon::Apps,
                tr(
                    "Todavía no hay aplicaciones instaladas",
                    "No applications installed yet",
                ),
            );
            return;
        }
        let icons = &mut self.process_icons;
        let before = self.apps_view.open;
        let processes = self.apps_view.show(ui, library, &self.apps, icons, covered);
        if before != self.apps_view.open && self.sound {
            feedback::play(match (before, self.apps_view.open) {
                (None, _) => Cue::Open,
                (_, None) => Cue::Close,
                _ => Cue::Navigate,
            });
        }
        if let Some(i) = processes {
            let app = &library.apps[i];
            // The program that is running, since a package may bring several.
            let running = app.programs.iter().find(|program| {
                self.process_rows
                    .iter()
                    .any(|row| row.name.eq_ignore_ascii_case(program))
            });
            self.process_filter = running
                .or(app.programs.first())
                .unwrap_or(&app.name[0])
                .clone();
            self.process_category = Default::default();
            self.page = Page::Processes;
        }
    }
}

/// Escape and the back button of the mouse walk back one step.
fn back_requested(ui: &Ui) -> bool {
    ui.input(|i| {
        i.key_pressed(egui::Key::Escape) || i.pointer.button_pressed(egui::PointerButton::Extra1)
    })
}

/// Cookies that appear one by one while the first scan runs.
fn waiting(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
    let elapsed = age(ui);
    let p = ui.painter();
    for i in 0..5 {
        let t = spring((elapsed - 0.09 * i as f32) / 0.45);
        // Then they roll one after another. One lobe later a cookie looks the same again.
        let roll = (((elapsed - 0.9).max(0.) % 4.4 - 0.6 * i as f32) / 1.6).clamp(0., 1.);
        let roll = roll * roll * (3. - 2. * roll) * std::f32::consts::TAU / (5 + i) as f32;
        let at = r.center() + vec2((i as f32 - 2.) * 62., -20.);
        let color = look(Kind::ALL[i]).2;
        shapes::cookie(
            p,
            at,
            21. * t,
            5 + i,
            (1. - t) * 2. + roll,
            with_alpha(color, (40. * t) as u8),
            with_alpha(color, (90. * t) as u8),
        );
    }
    p.text(
        r.center() + vec2(0., 32.),
        egui::Align2::CENTER_CENTER,
        tr("Buscando tus aplicaciones", "Looking for your applications"),
        egui::FontId::proportional(13.),
        muted(),
    );
    if !settings::current().reduce {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }
}

impl AppsView {
    /// Returns the application whose processes the user wants to see.
    fn show(
        &mut self,
        ui: &mut Ui,
        library: &Library,
        shelf: &Shelf,
        icons: &mut ProcessIcons,
        covered: bool,
    ) -> Option<usize> {
        let now = ui.input(|i| i.time);
        if !covered && back_requested(ui) {
            self.back();
        }
        self.sync(library, now);
        let dt = (now - self.motion.clock).clamp(0., 1. / 30.) as f32;
        self.motion.clock = now;
        let elapsed = if settings::current().reduce {
            1.
        } else {
            age(ui).min((now - self.motion.ready) as f32)
        };
        let again = self.motion.again(ui);
        let mut stage = Stage {
            library,
            shelf,
            icons,
            view: self,
            now,
            dt,
            elapsed,
            again,
            covered,
            moving: false,
        };
        stage.show(ui)
    }

    fn place(&self, library: &Library) -> Place {
        if !self.query.trim().is_empty() {
            return Place::Results;
        }
        self.open
            .and_then(|kind| library.folders.iter().position(|f| f.kind == kind))
            .map_or(Place::Shelf, Place::Folder)
    }

    /// Undo the last step: the selection, the search and then the folder.
    fn back(&mut self) {
        let mut heir = id("folder", self.motion.section);
        if let Some(app) = self.selected.take() {
            heir = id("app", app);
        } else if self.query.is_empty() {
            self.open = None;
        } else {
            self.query.clear();
        }
        self.motion.heir = self.motion.keys.then_some(heir);
    }

    /// Refresh the lists after a change. An idle frame only compares.
    fn sync(&mut self, library: &Library, now: f64) {
        let cache = &mut self.cache;
        // A new library cannot share its address with the one that it replaces.
        let source = (library.apps.as_ptr() as usize, library.apps.len());
        let scanned = cache.source != Some(source);
        if scanned {
            // The first one makes an entrance. The next ones replace it in place.
            self.motion.since = 0.;
            if cache.source.is_none() {
                self.motion.ready = now;
                self.motion.since = now;
            }
            let apps = &library.apps;
            *cache = Cache {
                source: Some(source),
                hay: apps.iter().map(order::haystack).collect(),
                covers: library
                    .folders
                    .iter()
                    .map(|folder| {
                        let mut cover = folder.apps.clone();
                        cover.sort_by_key(|i| std::cmp::Reverse(apps[*i].size));
                        // A suite may repeat one icon, which would make a dull cover.
                        let mut seen = std::collections::HashSet::new();
                        cover.sort_by_cached_key(|i| match &apps[*i].icon {
                            Some(icon) => u8::from(!seen.insert(icon)),
                            None => 2,
                        });
                        cover
                    })
                    .collect(),
                heavy: library
                    .folders
                    .iter()
                    .map(|folder| {
                        let mut heavy = folder.apps.clone();
                        heavy.retain(|i| apps[*i].size > 0);
                        heavy.sort_by_key(|i| std::cmp::Reverse(apps[*i].size));
                        let mut seen = std::collections::HashSet::new();
                        heavy.retain(|i| apps[*i].package.as_ref().is_none_or(|p| seen.insert(p)));
                        heavy.truncate(12);
                        heavy
                    })
                    .collect(),
                largest: (0..apps.len()).max_by_key(|i| apps[*i].size).unwrap_or(0),
                list: cache.list.take(),
                ..Default::default()
            };
            self.selected = self
                .selected
                .and_then(|_| apps.iter().position(|app| app.id == self.picked));
            let kept = |kind: &Kind| library.folders.iter().any(|f| f.kind == *kind);
            self.open = self.open.filter(kept);
            // Every position in the old library is void.
            let place = self.place(library);
            let motion = &mut self.motion;
            (motion.flock, motion.hero, motion.heir) = Default::default();
            (motion.place, motion.before) = (place, place);
            motion.section = 0;
            if let Place::Folder(i) = place {
                motion.section = i;
            }
            motion.surfaces = vec![Default::default(); library.folders.len() + 1];
            if let Some(i) = place.surface(library) {
                motion.surfaces[i] = Spring::rest([1.]);
            }
        }
        let place = self.place(library);
        let english = settings::current().english;
        let cache = &mut self.cache;
        let last = cache.list.as_ref();
        let same = last.is_some_and(|(k, q, ..)| (*k, q) == (self.open, &self.query));
        let sorted = last.is_some_and(|(.., o, e)| (*o, *e) == (self.order, english));
        if same && sorted && !scanned {
            return;
        }
        cache.list = Some((self.open, self.query.clone(), self.order, english));
        // The shelf keeps the last list, which its icons still use to fly back.
        if place != Place::Shelf {
            cache.shown = match place {
                Place::Folder(i) => {
                    let mut apps = library.folders[i].apps.clone();
                    // The names change with the language.
                    apps.sort_by_cached_key(|i| order::fold(library.apps[*i].title()));
                    self.order.sort(library, &mut apps);
                    apps
                }
                _ => order::search(library, &cache.hay, &self.query, self.order),
            };
            let sizes = cache.shown.iter().map(|i| library.apps[*i].size);
            cache.peak = sizes.max().unwrap_or(0);
            let kinds = library.folders.iter().map(|folder| {
                let found = cache.shown.iter();
                found
                    .filter(|i| library.apps[**i].kind == folder.kind)
                    .count()
            });
            cache.hits = kinds.collect();
        }
        if same && sorted {
            return;
        }
        if !same {
            self.selected = None;
            if self.motion.keys && place != Place::Shelf {
                self.motion.heir = self.cache.shown.first().map(|i| id("app", *i));
            }
        }
        self.motion.enter(place, library, now);
        self.motion.rewind = place != Place::Shelf;
    }
}

impl Place {
    /// Its position in `Motion::surfaces`.
    fn surface(self, library: &Library) -> Option<usize> {
        match self {
            Self::Shelf => None,
            Self::Folder(i) => Some(i),
            Self::Results => Some(library.folders.len()),
        }
    }
}

impl Motion {
    /// The second click of a double one would land on whatever the first one brought.
    fn again(&mut self, ui: &Ui) -> bool {
        let click = ui.input(|i| {
            let (p, button) = (&i.pointer, egui::PointerButton::Primary);
            let again = p.button_double_clicked(button) || p.button_triple_clicked(button);
            p.button_clicked(button).then(|| (p.interact_pos(), again))
        });
        let Some((at, again)) = click else {
            return false;
        };
        let last = std::mem::replace(&mut self.tapped, at);
        again && at.zip(last).is_some_and(|(a, b)| a.distance(b) < 12.)
    }

    fn enter(&mut self, place: Place, library: &Library, now: f64) {
        self.since = now;
        self.before = self.place;
        if place == self.place {
            return;
        }
        if let Place::Folder(i) = place {
            self.section = i;
        }
        // Between two open surfaces nothing goes back to the shelf.
        if let (Some(from), Some(to)) = (self.place.surface(library), place.surface(library)) {
            self.surfaces.swap(from, to);
        }
        self.place = place;
    }
}

fn section(library: &Library, app: usize) -> usize {
    let kind = library.apps[app].kind;
    let found = library.folders.iter().position(|f| f.kind == kind);
    found.unwrap_or(0)
}

fn id(part: &str, i: usize) -> egui::Id {
    egui::Id::unique("applications").with(egui::IdSalt::new((part, i)))
}

/// Opacity of something that leaves the window, so nothing is cut by a hard line. It is gone
/// when only the fraction `least` is inside.
fn edge(r: Rect, window: Rect, least: f32) -> f32 {
    let inside = (r.bottom() - window.top()).min(window.bottom() - r.top());
    ((inside / r.height() - least) / 0.55).clamp(0., 1.)
}

/// Announce a button and return how much it is hovered.
fn touch(ui: &Ui, resp: &Response, name: &str, hot: bool) -> f32 {
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let on = hot || resp.hovered() || resp.has_focus();
    if settings::current().reduce {
        return u8::from(on) as f32;
    }
    ui.ctx()
        .animate_bool_with_time(resp.id.with(egui::IdSalt::new("hot")), on, 0.2)
}

impl Stage<'_> {
    fn chosen(&self, resp: &Response) -> bool {
        resp.clicked() && !self.again
    }

    fn show(&mut self, ui: &mut Ui) -> Option<usize> {
        let page = ui.available_rect_before_wrap();
        ui.allocate_rect(page, egui::Sense::hover());
        let tall = page.height() > 520.;
        let top = page.with_max_y(page.top() + if tall { 148. } else { 128. });
        let bar = Rect::from_min_size(top.left_bottom() + vec2(0., 14.), vec2(page.width(), 36.));
        let area = page.with_min_y(bar.bottom() + 10.);
        if area.height() < 40. {
            return None;
        }
        let before = (self.view.open, self.view.selected);
        let processes = self.hero(ui, top);
        let search = self.toolbar(ui, bar);
        self.content(ui, area, search, hero::seat(top));
        if let Some(i) = self.view.selected {
            self.view.picked.clone_from(&self.library.apps[i].id);
        }
        if self.moving || self.elapsed < 0.9 || before != (self.view.open, self.view.selected) {
            ui.ctx().request_repaint();
        }
        processes
    }

    fn content(&mut self, ui: &mut Ui, area: Rect, search: Rect, seat: (Pos2, f32)) {
        let shelf = self.view.motion.place == Place::Shelf;
        self.view.motion.keys = false;
        if let Some(heir) = self.view.motion.heir.take() {
            ui.memory_mut(|m| m.request_focus(heir));
        }
        // The shelf runs under the frame of the window. A folder scrolls inside its own border.
        let window = if shelf {
            area.with_max_y(area.bottom() + UNDER)
        } else {
            area.shrink2(vec2(4., 1.5))
        };
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(window));
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(shelf)
            .auto_shrink([false, false]);
        if shelf {
            scroll =
                scroll.scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        }
        if std::mem::take(&mut self.view.motion.rewind) {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        let over = ui.painter().clone();
        scroll.show_viewport(&mut child, |ui, seen| {
            self.scene(ui, &over, area, search, seat, seen.top());
        });
    }

    /// Lay out, move and paint the folders and the grid.
    fn scene(
        &mut self,
        ui: &mut Ui,
        over: &Painter,
        area: Rect,
        search: Rect,
        seat: (Pos2, f32),
        top: f32,
    ) {
        let place = self.view.motion.place;
        let folders = self.library.folders.len();
        let counts: Vec<_> = self.view.cache.covers.iter().map(Vec::len).collect();
        let mut cards = layout::shelf(&counts, area.size() - vec2(0., 8.));
        let grid = Grid::new(area.width());
        let height = match place {
            Place::Shelf => cards.last().map_or(0., |r| r.bottom()) + 8. + UNDER,
            _ => grid.height(self.view.cache.shown.len()),
        };
        ui.allocate_space(vec2(area.width(), height));

        let motion = &mut self.view.motion;
        if place == Place::Shelf {
            motion.shelf_scroll = top;
        }
        // Icons at rest follow the window and the wheel exactly. Only a change of place flies.
        let last = motion.area.replace(area).unwrap_or(area);
        motion.flock.shift(area.min - last.min);
        if motion.since < self.now {
            motion.flock.scroll(motion.scroll - top, self.view.selected);
        }
        motion.scroll = top;
        for card in &mut cards {
            *card = card.translate(area.min.to_vec2() + vec2(0., 5. - motion.shelf_scroll));
        }
        let target = place.surface(self.library);
        for (i, surface) in motion.surfaces.iter_mut().enumerate() {
            let open = f32::from(target == Some(i));
            self.moving |= surface.advance([open], self.dt, OPEN);
        }
        let open: Vec<_> = motion.surfaces.iter().map(|s| s.at[0].max(0.)).collect();
        let front = (0..=folders).max_by(|a, b| open[*a].total_cmp(&open[*b]));
        let front = front.filter(|i| open[*i] > 0.);
        let cover = front.map_or(0., |i| open[i]);

        let mut spots = Vec::new();
        self.view.motion.hot[1] = None;
        for (i, card) in cards.iter().enumerate() {
            let hover = if place == Place::Shelf {
                self.folder(ui, i, *card, &mut spots)
            } else {
                0.
            };
            let fade = (1. - 1.7 * cover).max(0.) * edge(*card, ui.clip_rect(), 0.);
            if open[i] == 0. && fade > 0. && ui.is_rect_visible(*card) {
                let mut p = ui.painter().clone();
                p.multiply_opacity(fade);
                self.card(&p, i, *card, hover);
            }
        }
        let grounds = if place == Place::Shelf {
            Vec::new()
        } else {
            self.tiles(ui, grid, area, &mut spots)
        };
        if let Some(i) = self.view.selected {
            spots.retain(|spot| spot.app != i);
            spots.push(Spot {
                app: i,
                center: seat.0,
                size: seat.1,
                cell: None,
                hover: 0.,
                pressed: false,
                fade: 1.,
            });
        }

        let mut flock = std::mem::take(&mut self.view.motion.flock);
        let (since, before) = (self.view.motion.since, self.view.motion.before);
        let library = self.library;
        let tray = |app: usize| {
            let card = cards[section(library, app)];
            (pos2(card.right() - 40., card.top() + 40.), 8.)
        };
        self.moving |= flock.fly(
            &spots,
            self.now,
            self.dt,
            |i, spot| {
                if self.now - since > 0.3 {
                    return None;
                }
                Some(match (before, place) {
                    (Place::Shelf, Place::Folder(_)) => {
                        let (center, size) = tray(spot.app);
                        Entry {
                            center,
                            size,
                            wait: (i as f32 * 0.007).min(0.13),
                        }
                    }
                    (Place::Folder(a), Place::Folder(b)) if a != b => Entry {
                        center: spot.center + vec2(if b > a { 90. } else { -90. }, 0.),
                        size: spot.size * 0.8,
                        wait: (i as f32 * 0.006).min(0.12),
                    },
                    // They only wait under the folder that closes.
                    (Place::Folder(_), Place::Shelf) => return None,
                    _ => Entry {
                        center: spot.center,
                        size: spot.size * 0.5,
                        wait: (i as f32 * 0.012).min(0.42),
                    },
                })
            },
            |app, center| match (before, place) {
                (_, Place::Shelf) => Some(tray(app)),
                (Place::Folder(a), Place::Folder(b)) if a != b => {
                    let away = if b > a { -60. } else { 60. };
                    Some((center + vec2(away, 0.), grid.icon * 0.8))
                }
                _ => None,
            },
        );
        if last.size() != area.size() {
            flock.land();
        }
        // Folders that stay on the shelf keep their icons under the one that opens.
        let shelved = place == Place::Shelf || before == Place::Shelf;
        if front.is_none() {
            self.view.motion.glass = None;
        }
        let behind = |app: usize, sprite: &Sprite| {
            shelved
                && sprite.spot.is_none_or(|spot| spot.cell.is_none())
                && front.is_some_and(|f| f < folders && section(library, app) != f)
                && self.view.selected != Some(app)
        };
        let split = flock.0.iter_mut().map(|(app, sprite)| {
            let landed = sprite.spot.is_some() && sprite.away() < 1.;
            sprite.aloft = self.view.selected == Some(*app) || sprite.aloft && !landed;
            match sprite.aloft {
                true => 2,
                false => usize::from(!behind(*app, sprite)),
            }
        });
        let split: Vec<_> = split.collect();
        for layer in 0..3 {
            if layer == 1
                && let Some(i) = front
            {
                let home = if i < folders { cards[i] } else { search };
                let p = over.with_clip_rect(area.expand(2.));
                self.surface(&p, i, home, area, open[i]);
                if i < folders {
                    self.flying_badge(over, i, home, seat, open[i]);
                }
                for tile in &grounds {
                    self.ground(ui.painter(), tile, area, grid.icon);
                }
            }
            // The scroll area only clips vertically.
            let clip = ui
                .clip_rect()
                .intersect(area.expand(if shelved { 40. } else { 0. }));
            let mut below = ui.painter().with_clip_rect(clip);
            if layer == 0 {
                below.multiply_opacity(1. - 1.7 * cover);
            }
            if layer == 2 && place == Place::Shelf {
                self.veil(&below, area, (top / 26.).min(1.) * (1. - cover).max(0.));
            }
            for ((app, sprite), on) in flock.0.iter_mut().zip(&split) {
                if *on == layer {
                    self.icon(ui, if layer == 2 { over } else { &below }, *app, sprite);
                }
            }
        }
        self.view.motion.flock = flock;
        if place == Place::Results && self.view.cache.shown.is_empty() {
            self.nothing(ui.painter(), area, cover);
        }
    }

    /// The response of a folder on the shelf, and the spots of its icons.
    fn folder(&mut self, ui: &Ui, i: usize, card: Rect, spots: &mut Vec<Spot>) -> f32 {
        let folder = &self.library.folders[i];
        let resp = ui
            .interact(card, id("folder", i), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let hot = self.view.motion.hot[0] == Some(i);
        let hover = touch(ui, &resp, folder.kind.label(), hot);
        if resp.gained_focus() {
            ui.scroll_to_rect(card, None);
        }
        if resp.hovered() || resp.has_focus() {
            self.view.motion.hot[1] = Some(i);
        }
        if self.chosen(&resp) {
            self.view.open = Some(folder.kind);
        }
        if resp.has_focus() {
            self.view.motion.keys = true;
            let color = look(folder.kind).2;
            ui.painter().rect_stroke(
                card.expand(2.),
                ROUND + 2.,
                Stroke::new(2., color),
                egui::StrokeKind::Inside,
            );
        }
        if ui.is_rect_visible(card) {
            let cover = &self.view.cache.covers[i];
            let rise = self.entrance(i);
            for (j, (center, size)) in layout::cluster(card, cover.len()).0.into_iter().enumerate()
            {
                // The icons ripple under the pointer instead of jumping together.
                let wave = (hover * std::f32::consts::PI * 1.5 - j as f32 * 0.5)
                    .sin()
                    .max(0.);
                spots.push(Spot {
                    app: cover[j],
                    center: center + vec2(0., rise - 3. * hover * (0.4 + 0.6 * wave)),
                    size,
                    cell: None,
                    hover: 0.,
                    pressed: resp.is_pointer_button_down_on(),
                    fade: edge(card, ui.clip_rect(), 0.),
                });
            }
        }
        hover
    }

    /// How far below its place a folder still is while the page opens.
    fn entrance(&self, i: usize) -> f32 {
        (1. - spring((self.elapsed - 0.035 * i as f32) / 0.5)) * 18.
    }

    /// The visible part of the grid.
    fn tiles(&mut self, ui: &Ui, grid: Grid, area: Rect, spots: &mut Vec<Spot>) -> Vec<Ground> {
        let mut grounds = Vec::new();
        let top = self.view.motion.scroll;
        let count = self.view.cache.shown.len();
        // Sorted by size, every tile fills up to its share of the largest one.
        let sized = if self.view.order != Order::Size {
            0.
        } else if settings::current().reduce {
            1.
        } else {
            ((self.now - self.view.motion.since) / 0.6).min(1.) as f32
        };
        self.moving |= sized > 0. && sized < 1.;
        let sized = 1. - (1. - sized).powi(3);
        let peak = self.view.cache.peak.max(1);
        for i in grid.visible(top, top + area.height(), count) {
            let app = self.view.cache.shown[i];
            let info = &self.library.apps[app];
            let cell = grid.rect(i).translate(area.min.to_vec2() - vec2(0., top));
            let resp = ui
                .interact(cell.shrink(2.), id("app", app), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let hot = self.view.motion.hot[0] == Some(app);
            let hover = touch(ui, &resp, info.title(), hot);
            if self.chosen(&resp) {
                self.view.selected = (self.view.selected != Some(app)).then_some(app);
            }
            if resp.gained_focus() {
                ui.scroll_to_rect(cell, None);
            }
            if resp.hovered() || resp.has_focus() {
                self.view.motion.hot[1] = Some(app);
            }
            self.view.motion.keys |= resp.has_focus();
            grounds.push(Ground {
                app,
                cell,
                hover,
                level: info.size as f32 / peak as f32 * sized,
                focus: resp.has_focus(),
            });
            spots.push(Spot {
                app,
                center: cell.center_top() + vec2(0., 13. + grid.icon / 2.),
                size: grid.icon,
                cell: Some(cell),
                hover,
                pressed: resp.is_pointer_button_down_on(),
                fade: edge(cell, area, 0.45),
            });
            resp.on_hover_text(info.full());
        }
        grounds
    }
}
