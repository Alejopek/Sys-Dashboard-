//! Drives the whole page without a window.
use super::{order::tests, *};
use eframe::egui::{Context, Event, Key, Modifiers, PointerButton, RawInput, Vec2, ViewportId};

fn library(apps: usize, kinds: usize) -> Library {
    let apps = (0..apps).map(|i| {
        let size = (i as u64 % 13) << 20;
        tests::app(&format!("App {i}"), Kind::ALL[i % kinds], size, i as i64)
    });
    tests::library(apps.collect())
}

struct Page {
    ctx: Context,
    library: Library,
    shelf: Shelf,
    icons: ProcessIcons,
    view: AppsView,
    size: Vec2,
    time: f64,
    covered: bool,
}

impl Page {
    fn new(size: Vec2) -> Self {
        Self {
            ctx: Context::default(),
            library: library(90, 7),
            shelf: Shelf::default(),
            icons: ProcessIcons::default(),
            view: AppsView::default(),
            size,
            time: 1.,
            covered: false,
        }
    }

    /// One frame. Returns whether the page wants another one right away.
    fn frame(&mut self, events: Vec<Event>) -> bool {
        self.time += 1. / 60.;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut output = self.ctx.clone().run_ui(input, |ui| {
            let page = ui.max_rect().shrink(20.).with_min_y(80.);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(page));
            self.view.show(
                &mut child,
                &self.library,
                &self.shelf,
                &mut self.icons,
                self.covered,
            );
        });
        output.textures_delta.clear();
        for shape in self.ctx.tessellate(output.shapes, 1.) {
            if let egui::epaint::Primitive::Mesh(mesh) = shape.primitive {
                assert!(mesh.vertices.iter().all(|v| v.pos.is_finite()));
            }
        }
        output.viewport_output[&ViewportId::ROOT]
            .repaint_delay
            .is_zero()
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.frame(Vec::new());
        }
    }

    fn rest(&mut self) {
        let frames = (0..240).take_while(|_| self.frame(Vec::new())).count();
        assert!(frames < 240, "the page never rests");
    }

    fn click(&mut self, part: &str, i: usize) {
        let target = match part {
            "app" => self.app(i),
            _ => id(part, i),
        };
        let r = self.ctx.read_response(target).unwrap().rect;
        let pos = r.center();
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
    }

    fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }
    }

    fn app(&self, i: usize) -> egui::Id {
        id("app", &self.library.apps[i].id)
    }

    fn place(&self) -> Place {
        self.view.motion.place
    }
}

#[test]
fn a_folder_opens_shows_an_application_and_closes() {
    let mut page = Page::new(vec2(760., 600.));
    page.rest();
    page.click("folder", 1);
    page.rest();
    assert_eq!(page.place(), Place::Folder(1));
    assert_eq!(page.view.motion.surfaces[1].at, [1.]);

    let app = page.view.cache.shown[2];
    page.click("app", app);
    page.rest();
    assert_eq!(page.view.selected, Some(app));
    // The icon sits in the header, above the grid.
    let area = page.view.motion.area.unwrap();
    assert!(page.view.motion.flock.0[&app].center().y < area.top());

    page.key(Key::Escape);
    page.rest();
    assert_eq!((page.view.selected, page.place()), (None, Place::Folder(1)));
    assert!(area.contains(page.view.motion.flock.0[&app].center()));

    page.click("back", 0);
    page.rest();
    assert_eq!(page.place(), Place::Shelf);
    assert!(page.view.motion.surfaces.iter().all(|s| s.at == [0.]));
}

#[test]
fn the_keyboard_keeps_its_place() {
    let mut page = Page::new(vec2(760., 600.));
    page.rest();
    let folder = id("folder", 1);
    page.ctx.memory_mut(|m| m.request_focus(folder));
    page.frames(1);
    page.key(Key::Enter);
    page.rest();
    assert_eq!(page.place(), Place::Folder(1));
    let first = page.view.cache.shown[0];
    let focused = |page: &Page| page.ctx.memory(|m| m.focused());
    assert_eq!(focused(&page), Some(page.app(first)));
    page.key(Key::Enter);
    page.rest();
    assert_eq!(page.view.selected, Some(first));
    page.key(Key::Escape);
    page.rest();
    assert_eq!(focused(&page), Some(page.app(first)));
    page.key(Key::Escape);
    page.rest();
    assert_eq!((page.place(), focused(&page)), (Place::Shelf, Some(folder)));
}

#[test]
fn a_transition_turns_back_from_where_it_is() {
    let mut page = Page::new(vec2(1100., 820.));
    page.rest();
    page.click("folder", 0);
    page.frames(5);
    let open = page.view.motion.surfaces[0].at[0];
    assert!(open > 0.05 && open < 0.95, "{open}");
    page.key(Key::Escape);
    assert_eq!(page.place(), Place::Shelf);
    let after = page.view.motion.surfaces[0].at[0];
    assert!((after - open).abs() < 0.3, "{open} {after}");
    // And once more, before it finishes.
    page.click("folder", 2);
    page.rest();
    assert_eq!(page.place(), Place::Folder(2));
    assert_eq!(page.view.motion.surfaces[0].at, [0.]);
}

#[test]
fn search_takes_the_focus_and_escape_clears_it() {
    let mut page = Page::new(vec2(760., 600.));
    page.rest();
    page.view.focus = true;
    page.frames(2);
    assert!(!page.view.focus);
    page.frame(vec![Event::Text("app 1".into())]);
    page.rest();
    assert_eq!(page.place(), Place::Results);
    assert!(page.view.cache.shown.len() >= 11);
    page.frame(vec![Event::Text("zzz".into())]);
    page.rest();
    assert!(page.view.cache.shown.is_empty());
    page.key(Key::Escape);
    page.rest();
    assert_eq!((page.place(), &*page.view.query), (Place::Shelf, ""));
}

#[test]
fn a_double_click_only_counts_once() {
    let mut page = Page::new(vec2(760., 600.));
    page.rest();
    page.click("folder", 1);
    // The second click lands on whatever is under the pointer by then.
    let pos = page.ctx.pointer_latest_pos().unwrap();
    for _ in 0..2 {
        for pressed in [true, false] {
            page.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
    }
    page.rest();
    assert_eq!((page.place(), page.view.selected), (Place::Folder(1), None));
    let app = page.view.cache.shown[0];
    page.frames(20);
    page.click("app", app);
    page.click("app", app);
    page.rest();
    assert_eq!(page.view.selected, Some(app));
}

#[test]
fn a_rescan_with_the_same_content_is_invisible() {
    let mut page = Page::new(vec2(760., 600.));
    page.library = library(300, 2);
    page.rest();
    page.click("folder", 1);
    page.rest();
    let area = page.view.motion.area.unwrap();
    page.frame(vec![
        Event::PointerMoved(area.center()),
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -400.),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        },
    ]);
    page.rest();
    let app = *page.view.motion.flock.0.keys().nth(12).unwrap();
    page.click("app", app);
    page.rest();
    let look = |page: &Page| {
        let icons = page.view.motion.flock.0.iter();
        let icons = icons.map(|(app, s)| (*app, s.center(), s.size(), s.ink(), s.fade));
        (
            page.view.motion.scroll,
            page.view.selected,
            icons.collect::<Vec<_>>(),
        )
    };
    let before = look(&page);
    assert!(before.0 > 100., "{}", before.0);
    // Kept alive, like the real one until the new one replaces it.
    let _old = std::mem::replace(&mut page.library, library(300, 2));
    page.frame(Vec::new());
    assert_eq!(look(&page), before);
    assert_eq!(page.view.motion.surfaces[1].at, [1.]);
    page.rest();
    assert_eq!(look(&page), before);
}

#[test]
fn a_rescan_keeps_the_keyboard_on_the_same_application() {
    let mut page = Page::new(vec2(1100., 820.));
    page.rest();
    page.click("folder", 1);
    page.rest();
    let app = page.app(page.view.cache.shown[2]);
    page.ctx.memory_mut(|m| m.request_focus(app));
    page.frames(2);
    let mut apps = page.library.apps.clone();
    apps.remove(0);
    let _old = std::mem::replace(&mut page.library, tests::library(apps));
    page.rest();
    page.key(Key::Enter);
    let selected = page.view.selected.map(|i| page.app(i));
    assert_eq!(selected, Some(app));
}

#[test]
fn a_rescan_may_remove_what_is_open_and_flying() {
    for frames in [2, 60] {
        let mut page = Page::new(vec2(1100., 820.));
        page.rest();
        page.click("folder", 6);
        page.rest();
        let app = page.view.cache.shown[3];
        page.click("app", app);
        page.frames(frames);
        let _old = std::mem::replace(&mut page.library, library(5, 2));
        page.rest();
        assert_eq!((page.place(), page.view.selected), (Place::Shelf, None));
        // The bar still remembers the last section when another one opens.
        page.click("folder", 1);
        page.rest();
        assert_eq!(page.place(), Place::Folder(1));
        let _old = std::mem::replace(&mut page.library, library(1, 1));
        page.rest();
        assert_eq!(page.place(), Place::Shelf);
    }
}

#[test]
fn what_is_on_top_keeps_its_keys() {
    let mut page = Page::new(vec2(760., 600.));
    page.view.query = "app".into();
    page.rest();
    page.covered = true;
    page.key(Key::Enter);
    page.key(Key::Escape);
    assert_eq!((page.place(), page.view.selected), (Place::Results, None));
    page.covered = false;
    page.key(Key::Enter);
    assert_eq!(page.view.selected, page.view.cache.shown.first().copied());
}

#[test]
fn a_window_smaller_than_the_minimum_still_paints() {
    for width in [90., 300., 420., 560.] {
        let mut page = Page::new(vec2(width, 420.));
        page.rest();
        page.view.open = Some(Kind::ALL[1]);
        page.rest();
        page.view.query = "app".into();
        page.rest();
    }
}

#[test]
fn waiting_never_repaints_faster_than_ten_times_a_second() {
    let ctx = Context::default();
    let mut delay = std::time::Duration::ZERO;
    // egui settles during the first ones.
    for _ in 0..5 {
        let mut output = ctx.run_ui(RawInput::default(), waiting);
        output.textures_delta.clear();
        delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
    }
    assert!(delay >= std::time::Duration::from_millis(80), "{delay:?}");
}
