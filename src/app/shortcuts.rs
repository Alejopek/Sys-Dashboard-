//! Configurable keyboard shortcuts: actions, stored combinations and dispatch.
use super::{App, Page, egui, settings};
use egui::{Event, Key, KeyboardShortcut, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Settings,
    Pause,
    Search,
    Theme,
    Sidebar,
    Previous,
    Next,
    Close,
    Open(Page),
}

pub const COUNT: usize = 16;
/// The name is the SQLite key, so it must not change.
pub const ACTIONS: [(Action, &str); COUNT] = [
    (Action::Settings, "settings"),
    (Action::Pause, "pause"),
    (Action::Search, "search"),
    (Action::Theme, "theme"),
    (Action::Sidebar, "sidebar"),
    (Action::Previous, "previous"),
    (Action::Next, "next"),
    (Action::Close, "close"),
    (Action::Open(Page::General), "general"),
    (Action::Open(Page::Cpu), "cpu"),
    (Action::Open(Page::Gpu), "gpu"),
    (Action::Open(Page::Memory), "memory"),
    (Action::Open(Page::Network), "network"),
    (Action::Open(Page::System), "system"),
    (Action::Open(Page::Processes), "processes"),
    (Action::Open(Page::Apps), "apps"),
];

/// Positions in `ACTIONS`.
const PAGES: usize = 8;
const GPU: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcuts(pub [Option<KeyboardShortcut>; COUNT]);

impl Default for Shortcuts {
    fn default() -> Self {
        Self(
            [
                Key::Comma,
                Key::P,
                Key::F,
                Key::T,
                Key::B,
                Key::PageUp,
                Key::PageDown,
                Key::W,
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
                Key::Num7,
                Key::Num8,
            ]
            .map(|key| Some(KeyboardShortcut::new(Modifiers::CTRL, key))),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    /// A bare letter would fire while typing in the search field.
    NeedsModifier,
    /// Text editing already owns it.
    Reserved,
}

fn is_function(key: Key) -> bool {
    (Key::F1..=Key::F35).contains(&key)
}

/// egui also reports modifiers as ordinary keys.
fn is_modifier(key: Key) -> bool {
    (Key::ShiftLeft..=Key::SuperRight).contains(&key)
}

/// Only the three modifiers that Linux reports, so `command` never causes a mismatch.
fn plain(m: Modifiers) -> Modifiers {
    Modifiers {
        alt: m.alt,
        ctrl: m.ctrl || m.command,
        shift: m.shift,
        ..Modifiers::NONE
    }
}

pub fn validate(modifiers: Modifiers, key: Key) -> Result<KeyboardShortcut, Refusal> {
    let modifiers = plain(modifiers);
    if !(modifiers.ctrl || modifiers.alt || is_function(key)) {
        return Err(Refusal::NeedsModifier);
    }
    let editing = matches!(
        key,
        Key::A | Key::C | Key::V | Key::X | Key::Y | Key::Z | Key::Copy | Key::Cut | Key::Paste
    );
    if (modifiers.ctrl && !modifiers.alt && editing)
        || matches!(key, Key::Escape | Key::Tab | Key::Enter)
        || is_modifier(key)
    {
        return Err(Refusal::Reserved);
    }
    Ok(KeyboardShortcut::new(modifiers, key))
}

impl Shortcuts {
    pub fn get(&self, action: Action) -> Option<KeyboardShortcut> {
        let i = ACTIONS.iter().position(|(a, _)| *a == action)?;
        self.0[i]
    }

    /// Assign a combination. Its previous owner receives the old one, so nothing is lost.
    pub fn assign(&mut self, i: usize, combo: KeyboardShortcut) -> Option<usize> {
        let owner = (0..COUNT).find(|&j| j != i && self.0[j] == Some(combo));
        if let Some(owner) = owner {
            self.0[owner] = self.0[i];
        }
        self.0[i] = Some(combo);
        owner
    }

    /// Close the gap in the page numbers when the GPU page hides, or open it again.
    /// The hidden page keeps the last number, so no combination is lost or repeated.
    pub fn arrange(&mut self, gpu: bool) {
        let mut numbers = Self::default().0[PAGES..].to_vec();
        // Numbers that the user gave to other actions stay where they are.
        numbers.retain(|number| self.0[PAGES..].contains(number));
        let at = |combo: &Option<KeyboardShortcut>| numbers.iter().position(|n| n == combo);
        let Some(from) = at(&self.0[GPU]) else {
            return;
        };
        let to = if gpu {
            self.0[GPU..].iter().filter_map(at).min().unwrap_or(from)
        } else {
            numbers.len() - 1
        };
        let mut moved = numbers.clone();
        if from < to {
            moved[from..=to].rotate_right(1);
        } else {
            moved[to..=from].rotate_left(1);
        }
        for combo in &mut self.0[PAGES..] {
            if let Some(i) = at(combo) {
                *combo = moved[i];
            }
        }
    }

    /// ` · Ctrl + P`, or nothing when the action has no shortcut.
    pub fn hint(&self, action: Action) -> String {
        self.get(action)
            .map(|combo| format!("  ·  {}", caps(combo).join(" + ")))
            .unwrap_or_default()
    }
}

/// Keycap legends in the order people read them.
pub fn caps(combo: KeyboardShortcut) -> Vec<&'static str> {
    let mut caps = modifier_caps(combo.modifiers);
    caps.push(match combo.logical_key {
        Key::PageUp => "PgUp",
        Key::PageDown => "PgDn",
        Key::Comma => ",",
        Key::Period => ".",
        Key::Minus => "-",
        Key::Plus => "+",
        Key::Equals => "=",
        Key::Slash => "/",
        Key::Backslash => "\\",
        Key::Semicolon => ";",
        Key::Colon => ":",
        Key::Quote => "'",
        Key::Backtick => "`",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        key => key.name(),
    });
    caps
}
pub fn modifier_caps(m: Modifiers) -> Vec<&'static str> {
    let m = plain(m);
    [(m.ctrl, "Ctrl"), (m.alt, "Alt"), (m.shift, "Shift")]
        .into_iter()
        .filter_map(|(held, name)| held.then_some(name))
        .collect()
}

/// `ctrl+shift+F5`. An empty string means that the user removed the shortcut.
pub fn encode(combo: Option<KeyboardShortcut>) -> String {
    let Some(combo) = combo else {
        return String::new();
    };
    let m = combo.modifiers;
    let mut out = String::new();
    for (held, name) in [(m.ctrl, "ctrl+"), (m.alt, "alt+"), (m.shift, "shift+")] {
        if held {
            out.push_str(name);
        }
    }
    out + combo.logical_key.name()
}

/// `None` when the stored text is not a valid combination.
pub fn decode(text: &str) -> Option<Option<KeyboardShortcut>> {
    if text.is_empty() {
        return Some(None);
    }
    let mut modifiers = Modifiers::NONE;
    let mut rest = text;
    loop {
        rest = if let Some(rest) = rest.strip_prefix("ctrl+") {
            modifiers.ctrl = true;
            rest
        } else if let Some(rest) = rest.strip_prefix("alt+") {
            modifiers.alt = true;
            rest
        } else if let Some(rest) = rest.strip_prefix("shift+") {
            modifiers.shift = true;
            rest
        } else {
            break;
        };
    }
    validate(modifiers, Key::from_name(rest)?).ok().map(Some)
}

/// What a recording row receives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Capture {
    Combo(KeyboardShortcut),
    Refused(Refusal),
    Clear,
    Cancel,
}

/// Take the next key press away from the rest of the interface.
pub fn capture(ctx: &egui::Context) -> Option<Capture> {
    ctx.input_mut(|input| {
        let mut result = None;
        input.events.retain(|event| {
            let next = match event {
                Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } => {
                    if *repeat || is_modifier(*key) {
                        return false;
                    }
                    match (*key, plain(*modifiers) == Modifiers::NONE) {
                        (Key::Escape, _) => Capture::Cancel,
                        (Key::Backspace | Key::Delete, true) => Capture::Clear,
                        (key, _) => {
                            validate(*modifiers, key).map_or_else(Capture::Refused, Capture::Combo)
                        }
                    }
                }
                // egui reports these combinations as clipboard events, not as keys.
                Event::Copy | Event::Cut | Event::Paste(_) => Capture::Refused(Refusal::Reserved),
                Event::Text(_) => return false,
                _ => return true,
            };
            result.get_or_insert(next);
            false
        });
        result
    })
}

fn pressed(ctx: &egui::Context, combo: KeyboardShortcut) -> bool {
    ctx.input_mut(|input| {
        let found = input.events.iter().position(|event| {
            // Compare exactly: Ctrl+Shift+P must not run what Ctrl+P does.
            matches!(event, Event::Key { key, pressed: true, repeat: false, modifiers, .. }
                if *key == combo.logical_key && plain(*modifiers) == combo.modifiers)
        });
        found.map(|i| input.events.remove(i)).is_some()
    })
}

impl App {
    pub(super) fn run_shortcuts(&mut self, ctx: &egui::Context) {
        let hidden = !self.gpu_visible();
        if self.prefs.gpu_parked != hidden {
            self.prefs.gpu_parked = hidden;
            self.prefs.shortcuts.arrange(!hidden);
        }
        if self.record_shortcut(ctx) {
            return;
        }
        for (i, (action, _)) in ACTIONS.into_iter().enumerate() {
            if self.prefs.shortcuts.0[i].is_some_and(|combo| pressed(ctx, combo)) {
                self.run_action(ctx, action);
            }
        }
    }

    fn run_action(&mut self, ctx: &egui::Context, action: Action) {
        // Pages stay put behind the settings panel.
        let covered = self.panel.visible();
        match action {
            Action::Settings => self.toggle_settings(ctx),
            Action::Pause => self.paused = !self.paused,
            Action::Theme => {
                let center = ctx
                    .pointer_latest_pos()
                    .unwrap_or_else(|| ctx.content_rect().center());
                self.set_light(ctx, !self.light, center);
            }
            Action::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            _ if covered => {}
            Action::Sidebar => {
                self.sidebar_collapsed = Some(!self.sidebar_collapsed.unwrap_or(false));
            }
            Action::Search if self.page == Page::Apps => {
                self.process_drawer_open = false;
                self.apps_view.focus = true;
            }
            Action::Search => {
                self.process_drawer_open = false;
                self.page = Page::Processes;
                self.search_requested = true;
            }
            Action::Open(page) => {
                if page != Page::Gpu || self.gpu_visible() {
                    self.page = page;
                }
            }
            Action::Previous | Action::Next => {
                let gpu = self.gpu_visible();
                let pages: Vec<_> = settings::pages()
                    .into_iter()
                    .map(|(page, ..)| page)
                    .filter(|page| *page != Page::Gpu || gpu)
                    .collect();
                let at = pages.iter().position(|p| *p == self.page).unwrap_or(0);
                let step = if action == Action::Next {
                    1
                } else {
                    pages.len() - 1
                };
                self.page = pages[(at + step) % pages.len()];
            }
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }
    fn frame(ctx: &egui::Context, events: Vec<Event>, run: impl FnMut(&mut egui::Ui)) {
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            run,
        );
        out.textures_delta.clear();
    }

    #[test]
    fn defaults_are_valid_unique_and_survive_storage() {
        let keys = Shortcuts::default().0;
        for (i, combo) in keys.into_iter().enumerate() {
            let combo = combo.unwrap();
            assert_eq!(validate(combo.modifiers, combo.logical_key), Ok(combo));
            assert_eq!(decode(&encode(Some(combo))), Some(Some(combo)));
            assert!(!keys[..i].contains(&Some(combo)));
        }
        for key in Key::ALL {
            if let Ok(combo) = validate(Modifiers::CTRL | Modifiers::SHIFT, *key) {
                assert_eq!(decode(&encode(Some(combo))), Some(Some(combo)), "{key:?}");
            }
        }
        assert_eq!(decode(""), Some(None));
        for key in [
            Key::ShiftLeft,
            Key::ControlRight,
            Key::AltLeft,
            Key::SuperRight,
        ] {
            assert!(validate(Modifiers::CTRL, key).is_err());
        }
        for bad in [
            "P",
            "ctrl+",
            "ctrl+C",
            "ctrl+Nope",
            "shift+A",
            "Escape",
            "7",
        ] {
            assert_eq!(decode(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_taken_combination_swaps_owners() {
        let mut keys = Shortcuts::default();
        let (settings, pause) = (keys.0[0], keys.0[1]);
        assert_eq!(keys.assign(0, pause.unwrap()), Some(1));
        assert_eq!((keys.0[0], keys.0[1]), (pause, settings));
        assert_eq!(keys.assign(0, pause.unwrap()), None);
        assert_eq!(keys.hint(Action::Settings), "  ·  Ctrl + P");
        keys.0[0] = None;
        assert_eq!(keys.hint(Action::Settings), "");
    }

    #[test]
    fn page_numbers_close_the_gap_of_a_hidden_gpu() {
        let number = |key| Some(KeyboardShortcut::new(Modifiers::CTRL, key));
        assert_eq!(ACTIONS[PAGES].0, Action::Open(Page::General));
        assert_eq!(ACTIONS[GPU].0, Action::Open(Page::Gpu));
        let mut keys = Shortcuts::default();
        keys.arrange(false);
        assert_eq!(keys.0[GPU + 1], number(Key::Num3));
        assert_eq!(ACTIONS[COUNT - 2].0, Action::Open(Page::Processes));
        assert_eq!(keys.0[COUNT - 2], number(Key::Num6));
        assert_eq!(keys.0[COUNT - 1], number(Key::Num7));
        assert_eq!(keys.0[GPU], number(Key::Num8));
        keys.arrange(true);
        assert_eq!(keys, Shortcuts::default());

        // Custom choices survive: Pause owns Ctrl+5 and Network has its own keys.
        let custom = decode("alt+N").unwrap();
        keys.0[1] = number(Key::Num5);
        keys.0[GPU + 2] = custom;
        let before = keys;
        keys.arrange(false);
        assert_eq!((keys.0[1], keys.0[GPU + 2]), (number(Key::Num5), custom));
        assert_eq!(keys.0[GPU + 3], number(Key::Num4));
        keys.arrange(true);
        assert_eq!(keys, before);
    }

    #[test]
    fn dispatch_is_exact_and_respects_the_panel() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx);
        app.sound = false;
        app.prefs.reduce = true;
        app.prefs.gpu = true;
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        let run = |app: &mut App, key, modifiers| {
            // Without the release, the next press would count as a repetition.
            let mut release = press(key, modifiers);
            if let Event::Key { pressed, .. } = &mut release {
                *pressed = false;
            }
            frame(&ctx, vec![press(key, modifiers), release], |_| {
                app.run_shortcuts(&ctx)
            });
        };
        run(&mut app, Key::P, ctrl);
        assert!(app.paused);
        run(&mut app, Key::P, ctrl | Modifiers::SHIFT);
        assert!(app.paused);
        run(&mut app, Key::Num4, ctrl);
        assert_eq!(app.page, Page::Memory);
        run(&mut app, Key::PageDown, ctrl);
        assert_eq!(app.page, Page::Network);
        run(&mut app, Key::Num1, ctrl);
        run(&mut app, Key::PageUp, ctrl);
        assert_eq!(app.page, Page::Apps);
        run(&mut app, Key::F, ctrl);
        assert!(app.page == Page::Apps && app.apps_view.focus && !app.search_requested);
        run(&mut app, Key::Num1, ctrl);
        run(&mut app, Key::F, ctrl);
        assert!(app.page == Page::Processes && app.search_requested);
        app.prefs.gpu = false;
        app.gpus.cards.clear();
        run(&mut app, Key::Num3, ctrl);
        assert_eq!(app.page, Page::Memory);
        run(&mut app, Key::Num8, ctrl);
        assert_eq!(app.page, Page::Memory);
        run(&mut app, Key::Num7, ctrl);
        assert_eq!(app.page, Page::Apps);
        run(&mut app, Key::Num6, ctrl);
        assert_eq!(app.page, Page::Processes);
        run(&mut app, Key::Comma, ctrl);
        assert!(app.panel.visible());
        run(&mut app, Key::Num1, ctrl);
        assert_eq!(app.page, Page::Processes);
    }

    #[test]
    fn recording_takes_keys_and_explains_refusals() {
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        for (event, expected) in [
            (
                press(Key::K, ctrl),
                Capture::Combo(KeyboardShortcut::new(Modifiers::CTRL, Key::K)),
            ),
            (
                press(Key::F5, Modifiers::NONE),
                Capture::Combo(KeyboardShortcut::new(Modifiers::NONE, Key::F5)),
            ),
            (
                press(Key::K, Modifiers::NONE),
                Capture::Refused(Refusal::NeedsModifier),
            ),
            (Event::Copy, Capture::Refused(Refusal::Reserved)),
            (press(Key::Delete, Modifiers::NONE), Capture::Clear),
            (press(Key::Escape, Modifiers::NONE), Capture::Cancel),
        ] {
            let ctx = egui::Context::default();
            let mut found = None;
            // Holding the modifier must not end the recording.
            frame(&ctx, vec![press(Key::ControlLeft, ctrl), event], |_| {
                found = found.or_else(|| capture(&ctx));
                assert!(!ctx.input(|i| i.key_pressed(Key::Escape)));
            });
            assert_eq!(found, Some(expected));
        }
    }
}
