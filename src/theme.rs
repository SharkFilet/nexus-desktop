use egui::{Color32, Rounding, Stroke, Style, Visuals};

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
            ThemeMode::TngLcars => Color32::from_rgb(255, 153, 0),
        }
    }

    pub fn secondary(self) -> Color32 {
        match self {
            ThemeMode::Dark => Color32::from_rgb(34, 211, 238),
            ThemeMode::NightMirror => Color32::from_rgb(100, 120, 165),
            ThemeMode::TngLcars => Color32::from_rgb(153, 153, 255),
        }
    }

    pub fn card_bg(self) -> Color32 {
        match self {
            ThemeMode::Dark => Color32::from_rgb(22, 28, 40),
            ThemeMode::NightMirror => Color32::from_rgb(14, 17, 24),
            ThemeMode::TngLcars => Color32::from_rgb(18, 14, 26),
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
                visuals.panel_fill = Color32::from_rgb(4, 4, 8);
                visuals.window_fill = Color32::from_rgb(10, 8, 16);
                visuals.extreme_bg_color = Color32::from_rgb(0, 0, 2);
                visuals.widgets.inactive.bg_fill = Color32::from_rgb(34, 24, 42);
                visuals.widgets.hovered.bg_fill = Color32::from_rgb(204, 102, 153);
                visuals.widgets.active.bg_fill = Color32::from_rgb(255, 153, 0);
                visuals.widgets.inactive.fg_stroke =
                    Stroke::new(1.0_f32, Color32::from_rgb(255, 204, 153));
                visuals.selection.bg_fill = Color32::from_rgb(255, 153, 0);
                visuals.selection.stroke = Stroke::new(1.0_f32, Color32::BLACK);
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
