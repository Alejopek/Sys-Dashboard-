use super::{Color32, HashMap, catalog::THEMES, egui, theme};

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub(super) primary: Color32,
    pub(super) secondary: Color32,
    pub(super) tertiary: Color32,
}

impl Palette {
    pub(super) const FALLBACK: Self = Self {
        primary: Color32::from_rgb(29, 32, 33),
        secondary: Color32::from_rgb(176, 162, 123),
        tertiary: Color32::from_rgb(118, 173, 188),
    };
}

pub(super) fn resolve(scheme: Option<Palette>, index: usize, light: bool) -> Palette {
    match index {
        0 => scheme.unwrap_or(Palette::FALLBACK).for_mode(light),
        1 => Palette::FALLBACK.for_mode(light),
        MATERIAL => GENERATED.get()[usize::from(light)].0,
        _ => THEMES[index - 2].palette(light),
    }
}

pub(super) const fn rgb(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

const DARK_ACCENTS: [Color32; 4] = [rgb(0x59e5bc), rgb(0x85baff), rgb(0xc2a3ff), rgb(0xffca78)];
const LIGHT_ACCENTS: [Color32; 4] = [rgb(0x006854), rgb(0x1557ae), rgb(0x6936ae), rgb(0x884900)];

pub(super) fn accents_for(index: usize, light: bool) -> [Color32; 4] {
    match index {
        0 | 1 if light => LIGHT_ACCENTS,
        0 | 1 => DARK_ACCENTS,
        MATERIAL => GENERATED.get()[usize::from(light)].1,
        _ => THEMES[index - 2].accents(light),
    }
}

/// Persisted id of the generated palette, far from the catalog so both can grow.
pub(super) const MATERIAL: usize = 1000;

type Look = (Palette, [Color32; 4]);

// Dark and light variants of the generated palette.
thread_local! {
    static GENERATED: std::cell::Cell<[Look; 2]> = const {
        std::cell::Cell::new([
            (Palette::FALLBACK, DARK_ACCENTS),
            (Palette::FALLBACK, LIGHT_ACCENTS),
        ])
    };
}
pub(super) fn install_material(looks: [Look; 2]) {
    GENERATED.set(looks);
}

// Install the surface and semantic accents together, only when the theme changes.
thread_local! {
    static ACTIVE_PALETTE: std::cell::Cell<Look> =
        const { std::cell::Cell::new((Palette::FALLBACK, DARK_ACCENTS)) };
}

pub(super) fn palette() -> Palette {
    ACTIVE_PALETTE.get().0
}
pub(super) fn primary() -> Color32 {
    palette().primary
}
pub(super) fn secondary() -> Color32 {
    palette().secondary
}
pub(super) fn tertiary() -> Color32 {
    palette().tertiary
}
pub(super) fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}
pub(super) fn glass() -> Color32 {
    with_alpha(primary(), 174)
}
pub(super) fn glass_strong() -> Color32 {
    with_alpha(primary(), 222)
}
pub(super) fn glass_border() -> Color32 {
    with_alpha(secondary(), 47)
}
pub(super) fn muted() -> Color32 {
    with_alpha(secondary(), 196)
}
pub(super) fn accent(light: u32, dark: u32) -> Color32 {
    rgb(if theme::light() { dark } else { light })
}
pub(super) fn heat(level: f32) -> Color32 {
    let colors = [
        accent(0x57e6a1, 0x00643b),
        accent(0xbade63, 0x4d6600),
        amber(),
        accent(0xff9859, 0xa43f05),
        accent(0xff676f, 0xb5142a),
    ];
    let t = level.clamp(0., 1.) * 4.;
    let i = (t as usize).min(3);
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * (t - i as f32)).round() as u8;
    let (a, b) = (colors[i], colors[i + 1]);
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}
pub(super) fn teal() -> Color32 {
    ACTIVE_PALETTE.get().1[0]
}
pub(super) fn blue() -> Color32 {
    ACTIVE_PALETTE.get().1[1]
}
pub(super) fn purple() -> Color32 {
    ACTIVE_PALETTE.get().1[2]
}
pub(super) fn amber() -> Color32 {
    ACTIVE_PALETTE.get().1[3]
}

pub(super) fn install_palette(next: Palette, index: usize) {
    ACTIVE_PALETTE.set((next, accents_for(index, next.is_light())));
}

pub(super) fn system_scheme_path() -> Option<std::path::PathBuf> {
    let config = dirs::config_dir()?.join("hypr");
    let lua_config = config.join("hyprland.lua").is_file();
    let extension = if lua_config { "lua" } else { "conf" };
    Some(config.join("scheme").join(format!("current.{extension}")))
}

pub(super) fn parse_system_palette(path: &std::path::Path) -> Option<Palette> {
    let contents = std::fs::read_to_string(path).ok()?;
    let mut colors = HashMap::<&str, Color32>::new();
    for line in contents.lines() {
        let line = line.trim();
        let Some((key, value)) = line.strip_prefix('$').unwrap_or(line).split_once('=') else {
            continue;
        };
        let value = value
            .trim()
            .trim_end_matches(',')
            .trim()
            .trim_matches('"')
            .trim_start_matches('#');
        if value.len() != 6 {
            continue;
        }
        let Ok(rgb) = u32::from_str_radix(value, 16) else {
            continue;
        };
        colors.insert(
            key.trim(),
            Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8),
        );
    }
    Some(Palette {
        primary: *colors.get("surface")?,
        secondary: *colors.get("onSurface")?,
        tertiary: *colors.get("primary")?,
    })
}

pub(super) fn apply_egui_palette(ctx: &egui::Context) {
    let mut visuals = if theme::light() {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    let accent = tertiary();
    let foreground = secondary();
    let border = glass_border();
    visuals.override_text_color = Some(foreground);
    visuals.weak_text_color = Some(muted());
    visuals.hyperlink_color = accent;
    visuals.selection.bg_fill = with_alpha(accent, 70);
    visuals.selection.stroke.color = foreground;
    visuals.panel_fill = primary();
    visuals.window_fill = glass_strong();
    visuals.window_stroke.color = border;
    visuals.extreme_bg_color = primary();
    visuals.faint_bg_color = with_alpha(secondary(), 20);
    visuals.code_bg_color = glass();
    visuals.text_edit_bg_color = Some(glass_strong());
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.fg_stroke.color = foreground;
        widget.bg_stroke.color = border;
    }
    visuals.widgets.hovered.bg_fill = with_alpha(accent, 50);
    visuals.widgets.active.bg_fill = with_alpha(accent, 86);
    ctx.set_visuals(visuals);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::HashSet;
    #[test]
    fn process_heat_has_distinct_endpoints_and_midpoint() {
        assert_eq!(heat(-1.), heat(0.));
        assert_eq!(heat(2.), heat(1.));
        assert_eq!(heat(0.5), amber());
        assert!(heat(0.).g() > heat(0.).r());
        assert!(heat(1.).r() > heat(1.).g());
    }

    #[test]
    fn only_caelestia_tracks_the_external_palette() {
        let scheme = Palette {
            tertiary: rgb(0xc4a7e7),
            ..Palette::FALLBACK
        };
        for light in [false, true] {
            let fallback = Palette::FALLBACK.for_mode(light);
            assert_eq!(resolve(None, 0, light).tertiary, fallback.tertiary);
            assert_eq!(
                resolve(Some(scheme), 0, light).tertiary,
                scheme.for_mode(light).tertiary
            );
            assert_eq!(resolve(Some(scheme), 1, light).tertiary, fallback.tertiary);
        }
    }

    #[test]
    fn named_palettes_keep_their_own_variants_and_accents() {
        let initial = ACTIVE_PALETTE.get();
        for (i, theme) in THEMES.iter().enumerate() {
            for light in [true, false] {
                let index = i + 2;
                let selected = resolve(Some(Palette::FALLBACK), index, light);
                assert_eq!(selected.primary, theme.palette(light).primary);
                install_palette(selected, index);
                assert_eq!([teal(), blue(), purple(), amber()], theme.accents(light));
            }
        }
        ACTIVE_PALETTE.set(initial);
    }

    #[test]
    fn accents_respond_to_scheme_brightness() {
        let initial = ACTIVE_PALETTE.get();
        for bg in [Color32::BLACK, Color32::WHITE] {
            install_palette(
                Palette {
                    primary: bg,
                    ..initial.0
                },
                0,
            );
            let colors = [teal(), blue(), purple(), amber()];
            assert_eq!(colors.into_iter().collect::<HashSet<_>>().len(), 4);
            for c in colors {
                assert_eq!(c.g() > 128, bg == Color32::BLACK);
            }
        }
        ACTIVE_PALETTE.set(initial);
    }
}
