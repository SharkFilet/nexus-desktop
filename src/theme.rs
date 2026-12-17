use egui::{Color32, Rounding, Stroke, Style, Visuals};

pub const LCARS_VOID: Color32 = Color32::from_rgb(0, 0, 0);
pub const LCARS_CARD: Color32 = Color32::from_rgb(11, 11, 18);
pub const LCARS_ORANGE: Color32 = Color32::from_rgb(255, 153, 0);
pub const LCARS_PEACH: Color32 = Color32::from_rgb(255, 153, 102);
pub const LCARS_GOLD: Color32 = Color32::from_rgb(255, 204, 102);
pub const LCARS_LAVENDER: Color32 = Color32::from_rgb(204, 153, 204);
pub const LCARS_PERIWINKLE: Color32 = Color32::from_rgb(153, 153, 255);
pub const LCARS_ICE: Color32 = Color32::from_rgb(153, 204, 255);
pub const LCARS_RED: Color32 = Color32::from_rgb(204, 102, 102);
pub const LCARS_CREAM: Color32 = Color32::from_rgb(255, 238, 221);
pub const LCARS_MINT: Color32 = Color32::from_rgb(120, 220, 210);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    NightMirror,
    TngLcars,
}

impl ThemeMode {
    pub fn from_key(key: &str) -> Self {
        match key {
            "night_mirror" | "night-mirror" => ThemeMode::NightMirror,
            "lcars" | "tng_lcars" => ThemeMode::TngLcars,
            _ => ThemeMode::Dark,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ThemeMode::Dark => "dark",
            ThemeMode::NightMirror => "night_mirror",
            ThemeMode::TngLcars => "lcars",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Dark => "Dark",
            ThemeMode::NightMirror => "Night-Mirror",
            ThemeMode::TngLcars => "TNG LCARS",
        }
    }

    pub fn accent(self) -> Color32 {
        match self {
            ThemeMode::Dark => Color32::from_rgb(56, 189, 248),
            ThemeMode::NightMirror => Color32::from_rgb(125, 160, 210),
            ThemeMode::TngLcars => LCARS_ORANGE,
        }
    }

    pub fn secondary(self) -> Color32 {
        match self {
            ThemeMode::Dark => Color32::from_rgb(34, 211, 238),
            ThemeMode::NightMirror => Color32::from_rgb(100, 120, 165),
            ThemeMode::TngLcars => LCARS_GOLD,
        }
    }

    pub fn card_bg(self) -> Color32 {
        match self {
            ThemeMode::Dark => Color32::from_rgb(22, 28, 40),
            ThemeMode::NightMirror => Color32::from_rgb(14, 17, 24),
            ThemeMode::TngLcars => LCARS_CARD,
        }
    }

    pub fn apply(self, ctx: &egui::Context) {
        let mut style = Style::default();
        let mut visuals = Visuals::dark();
        match self {
            ThemeMode::Dark => {
                visuals.panel_fill = Color32::from_rgb(13, 17, 26);
                visuals.window_fill = Color32::from_rgb(17, 22, 33);
                visuals.extreme_bg_color = Color32::from_rgb(9, 12, 19);
                visuals.widgets.inactive.bg_fill = Color32::from_rgb(30, 38, 54);
                visuals.widgets.hovered.bg_fill = Color32::from_rgb(44, 56, 80);
                visuals.widgets.active.bg_fill = Color32::from_rgb(56, 189, 248);
                visuals.selection.bg_fill = Color32::from_rgb(28, 92, 130);
            }
            ThemeMode::NightMirror => {
                visuals.panel_fill = Color32::from_rgb(8, 10, 15);
                visuals.window_fill = Color32::from_rgb(10, 13, 19);
                visuals.extreme_bg_color = Color32::from_rgb(5, 6, 10);
                visuals.widgets.inactive.bg_fill = Color32::from_rgb(20, 24, 34);
                visuals.widgets.hovered.bg_fill = Color32::from_rgb(32, 40, 56);
                visuals.widgets.active.bg_fill = Color32::from_rgb(80, 110, 155);
                visuals.selection.bg_fill = Color32::from_rgb(35, 52, 82);
            }
            ThemeMode::TngLcars => {
                visuals.panel_fill = LCARS_VOID;
                visuals.window_fill = LCARS_VOID;
                visuals.extreme_bg_color = LCARS_VOID;
                visuals.faint_bg_color = LCARS_CARD;
                visuals.override_text_color = Some(LCARS_CREAM);
                visuals.widgets.noninteractive.bg_fill = LCARS_VOID;
                visuals.widgets.noninteractive.bg_stroke =
                    Stroke::new(1.0_f32, Color32::from_rgb(110, 68, 12));
                visuals.widgets.inactive.bg_fill = Color32::from_rgb(20, 18, 28);
                visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LCARS_ORANGE);
                visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, LCARS_GOLD);
                visuals.widgets.hovered.bg_fill = LCARS_LAVENDER;
                visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, Color32::BLACK);
                visuals.widgets.active.bg_fill = LCARS_ORANGE;
                visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, Color32::BLACK);
                visuals.selection.bg_fill = LCARS_ORANGE;
                visuals.selection.stroke = Stroke::new(1.0_f32, Color32::BLACK);
                visuals.slider_trailing_fill = true;
            }
        }
        let radius = if self == ThemeMode::TngLcars { 14.0 } else { 8.0 };
        visuals.widgets.inactive.rounding = Rounding::same(radius);
        visuals.widgets.hovered.rounding = Rounding::same(radius);
        visuals.widgets.active.rounding = Rounding::same(radius);
        visuals.window_rounding = Rounding::same(10.0);
        style.visuals = visuals;
        style.spacing.button_padding = egui::vec2(11.0, 7.0);
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        ctx.set_style(style);
    }
}
