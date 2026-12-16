use iced::theme::Palette;
use iced::widget::{button, container, pick_list, scrollable, text, text_editor, text_input};
use iced::{Background, Border, Color, Font, Shadow, Theme, border, color, font};

pub(crate) const SEMIBOLD: Font = Font {
    weight: font::Weight::Semibold,
    ..Font::DEFAULT
};

pub(crate) const MONO_MEDIUM: Font = Font {
    weight: font::Weight::Medium,
    ..Font::MONOSPACE
};

pub(crate) fn default_theme() -> Theme {
    Theme::custom(
        "JetBrains Dark",
        Palette {
            background: color!(0x1e1f22),
            text: color!(0xdfe1e5),
            primary: color!(0x3574f0),
            success: color!(0x57965c),
            warning: color!(0xd69a45),
            danger: color!(0xdb5c5c),
        },
    )
}

pub(crate) fn jetbrains_light_theme() -> Theme {
    Theme::custom(
        "JetBrains Light",
        Palette {
            background: color!(0xf7f8fa),
            text: color!(0x1e1f22),
            primary: color!(0x3574f0),
            success: color!(0x368746),
            warning: color!(0xc27d1a),
            danger: color!(0xc94040),
        },
    )
}

pub(crate) fn available_themes() -> Vec<Theme> {
    let mut list = Vec::with_capacity(Theme::ALL.len() + 2);
    list.push(default_theme());
    list.push(jetbrains_light_theme());
    list.extend_from_slice(Theme::ALL);
    list
}

fn mix(a: Color, b: Color, factor: f32) -> Color {
    let t = factor.clamp(0.0, 1.0);
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

fn surface_color(theme: &Theme) -> Color {
    let ext = theme.extended_palette();
    if ext.is_dark {
        mix(ext.background.base.color, ext.background.weak.color, 0.34)
    } else {
        Color::WHITE
    }
}

fn recessed_color(theme: &Theme) -> Color {
    let ext = theme.extended_palette();
    if ext.is_dark {
        mix(ext.background.base.color, Color::BLACK, 0.24)
    } else {
        mix(ext.background.base.color, ext.background.weak.color, 0.45)
    }
}

fn hairline_color(theme: &Theme) -> Color {
    let ext = theme.extended_palette();
    if ext.is_dark {
        mix(ext.background.base.color, ext.background.base.text, 0.13)
    } else {
        mix(ext.background.base.color, ext.background.base.text, 0.15)
    }
}

fn muted_color(theme: &Theme) -> Color {
    let ext = theme.extended_palette();
    mix(ext.background.base.text, ext.background.base.color, 0.44)
}

pub(crate) fn muted_text(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(muted_color(theme)),
    }
}

pub(crate) fn accent_text(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(theme.extended_palette().primary.strong.color),
    }
}

pub(crate) fn danger_text(theme: &Theme) -> text::Style {
    let ext = theme.extended_palette();
    text::Style {
        color: Some(mix(ext.danger.base.color, ext.background.base.text, 0.22)),
    }
}

pub(crate) fn panel_card(theme: &Theme) -> container::Style {
    container::Style {
        text_color: Some(theme.extended_palette().background.base.text),
        background: Some(Background::Color(surface_color(theme))),
        border: Border {
            color: hairline_color(theme),
            width: 1.0,
            radius: border::radius(10),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub(crate) fn toolbar_bar(theme: &Theme) -> container::Style {
    container::Style {
        text_color: Some(theme.extended_palette().background.base.text),
        background: Some(Background::Color(surface_color(theme))),
        border: Border {
            color: hairline_color(theme),
            width: 1.0,
            radius: border::radius(9),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub(crate) fn terminal_well(theme: &Theme) -> container::Style {
    container::Style {
        text_color: Some(theme.extended_palette().background.base.text),
        background: Some(Background::Color(recessed_color(theme))),
        border: Border {
            color: hairline_color(theme),
            width: 1.0,
            radius: border::radius(7),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub(crate) fn path_chip(theme: &Theme) -> container::Style {
    container::Style {
        text_color: Some(muted_color(theme)),
        background: Some(Background::Color(recessed_color(theme))),
        border: Border {
            color: hairline_color(theme),
            width: 1.0,
            radius: border::radius(6),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub(crate) fn count_pill(theme: &Theme) -> container::Style {
    let ext = theme.extended_palette();
    container::Style {
        text_color: Some(muted_color(theme)),
        background: Some(Background::Color(with_alpha(
            ext.background.base.text,
            0.08,
        ))),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: border::radius(99),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub(crate) fn error_pill(theme: &Theme) -> container::Style {
    let ext = theme.extended_palette();
    let danger = ext.danger.base.color;
    container::Style {
        text_color: Some(mix(danger, ext.background.base.text, 0.22)),
        background: Some(Background::Color(with_alpha(danger, 0.15))),
        border: Border {
            color: with_alpha(danger, 0.35),
            width: 1.0,
            radius: border::radius(99),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub(crate) fn error_card(theme: &Theme) -> container::Style {
    let ext = theme.extended_palette();
    let danger = ext.danger.base.color;
    container::Style {
        text_color: Some(ext.background.base.text),
        background: Some(Background::Color(with_alpha(danger, 0.10))),
        border: Border {
            color: with_alpha(danger, 0.32),
            width: 1.0,
            radius: border::radius(7),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub(crate) fn type_pill(theme: &Theme) -> container::Style {
    let primary = theme.extended_palette().primary.base.color;
    container::Style {
        text_color: Some(mix(
            primary,
            theme.extended_palette().background.base.text,
            0.35,
        )),
        background: Some(Background::Color(with_alpha(primary, 0.13))),
        border: Border {
            color: with_alpha(primary, 0.28),
            width: 1.0,
            radius: border::radius(5),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub(crate) fn sidebar_row(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme: &Theme, status: button::Status| {
        let ext = theme.extended_palette();
        let primary = ext.primary.base.color;

        if selected {
            let bg_alpha = match status {
                button::Status::Hovered => 0.25,
                button::Status::Pressed => 0.30,
                _ => 0.18,
            };
            return button::Style {
                background: Some(Background::Color(with_alpha(primary, bg_alpha))),
                text_color: ext.background.base.text,
                border: Border {
                    color: with_alpha(primary, 0.55),
                    width: 1.0,
                    radius: border::radius(7),
                },
                shadow: Shadow::default(),
                snap: true,
            };
        }

        let background = match status {
            button::Status::Hovered => {
                Some(Background::Color(with_alpha(ext.background.base.text, 0.07)))
            }
            button::Status::Pressed => {
                Some(Background::Color(with_alpha(ext.background.base.text, 0.11)))
            }
            _ => Some(Background::Color(Color::TRANSPARENT)),
        };

        button::Style {
            background,
            text_color: ext.background.base.text,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: border::radius(7),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub(crate) fn toolbar_button(theme: &Theme, status: button::Status) -> button::Style {
    let ext = theme.extended_palette();
    let base_bg = recessed_color(theme);
    let (bg, text_color, border_color) = match status {
        button::Status::Active => (base_bg, ext.background.base.text, hairline_color(theme)),
        button::Status::Hovered => (
            mix(base_bg, ext.background.base.text, 0.08),
            ext.background.base.text,
            mix(hairline_color(theme), ext.background.base.text, 0.20),
        ),
        button::Status::Pressed => (
            mix(base_bg, ext.background.base.text, 0.13),
            ext.background.base.text,
            ext.primary.base.color,
        ),
        button::Status::Disabled => (
            with_alpha(base_bg, 0.5),
            with_alpha(muted_color(theme), 0.5),
            with_alpha(hairline_color(theme), 0.5),
        ),
    };

    button::Style {
        background: Some(Background::Color(bg)),
        text_color,
        border: Border {
            color: border_color,
            width: 1.0,
            radius: border::radius(6),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub(crate) fn ghost_button(theme: &Theme, status: button::Status) -> button::Style {
    let ext = theme.extended_palette();
    let (background, text_color) = match status {
        button::Status::Active => (Color::TRANSPARENT, muted_color(theme)),
        button::Status::Hovered => (
            with_alpha(ext.background.base.text, 0.09),
            ext.background.base.text,
        ),
        button::Status::Pressed => (
            with_alpha(ext.background.base.text, 0.14),
            ext.background.base.text,
        ),
        button::Status::Disabled => (Color::TRANSPARENT, with_alpha(muted_color(theme), 0.38)),
    };

    button::Style {
        background: Some(Background::Color(background)),
        text_color,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: border::radius(5),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub(crate) fn primary_action(theme: &Theme, status: button::Status) -> button::Style {
    let ext = theme.extended_palette();
    let base = ext.primary.base.color;
    let bg = match status {
        button::Status::Active => base,
        button::Status::Hovered => mix(base, Color::WHITE, 0.12),
        button::Status::Pressed => mix(base, Color::BLACK, 0.14),
        button::Status::Disabled => with_alpha(base, 0.45),
    };

    button::Style {
        background: Some(Background::Color(bg)),
        text_color: ext.primary.base.text,
        border: Border {
            color: with_alpha(Color::WHITE, 0.10),
            width: 1.0,
            radius: border::radius(7),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub(crate) fn danger_action(theme: &Theme, status: button::Status) -> button::Style {
    let ext = theme.extended_palette();
    let base = ext.danger.base.color;
    let bg = match status {
        button::Status::Active => base,
        button::Status::Hovered => mix(base, Color::WHITE, 0.12),
        button::Status::Pressed => mix(base, Color::BLACK, 0.14),
        button::Status::Disabled => with_alpha(base, 0.45),
    };

    button::Style {
        background: Some(Background::Color(bg)),
        text_color: ext.danger.base.text,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: border::radius(7),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub(crate) fn clean_input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let ext = theme.extended_palette();
    let (border_color, border_width, value_color) = match status {
        text_input::Status::Active => (hairline_color(theme), 1.0, ext.background.base.text),
        text_input::Status::Hovered => (
            mix(hairline_color(theme), ext.background.base.text, 0.22),
            1.0,
            ext.background.base.text,
        ),
        text_input::Status::Focused { .. } => {
            (ext.primary.base.color, 1.5, ext.background.base.text)
        }
        text_input::Status::Disabled => (
            with_alpha(hairline_color(theme), 0.45),
            1.0,
            with_alpha(muted_color(theme), 0.55),
        ),
    };

    text_input::Style {
        background: Background::Color(recessed_color(theme)),
        border: Border {
            color: border_color,
            width: border_width,
            radius: border::radius(6),
        },
        icon: muted_color(theme),
        placeholder: with_alpha(muted_color(theme), 0.75),
        value: value_color,
        selection: with_alpha(ext.primary.base.color, 0.32),
    }
}

pub(crate) fn borderless_editor(
    theme: &Theme,
    _status: text_editor::Status,
) -> text_editor::Style {
    let ext = theme.extended_palette();
    text_editor::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder: with_alpha(muted_color(theme), 0.72),
        value: ext.background.base.text,
        selection: with_alpha(ext.primary.base.color, 0.32),
    }
}

pub(crate) fn clean_pick_list(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let ext = theme.extended_palette();
    let border_color = match status {
        pick_list::Status::Active => hairline_color(theme),
        pick_list::Status::Hovered => mix(hairline_color(theme), ext.background.base.text, 0.22),
        pick_list::Status::Opened { .. } => ext.primary.base.color,
    };

    pick_list::Style {
        text_color: ext.background.base.text,
        placeholder_color: muted_color(theme),
        handle_color: muted_color(theme),
        background: Background::Color(recessed_color(theme)),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: border::radius(6),
        },
    }
}

pub(crate) fn slim_scrollable(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let ext = theme.extended_palette();
    let thumb_alpha = match status {
        scrollable::Status::Active { .. } => 0.20,
        scrollable::Status::Hovered { .. } => 0.36,
        scrollable::Status::Dragged { .. } => 0.52,
    };

    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: Background::Color(with_alpha(ext.background.base.text, thumb_alpha)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: border::radius(99),
            },
        },
    };

    let mut base = scrollable::default(theme, status);
    base.container = container::Style::default();
    base.vertical_rail = rail;
    base.horizontal_rail = rail;
    base
}

pub(crate) fn slim_vertical_direction() -> scrollable::Direction {
    scrollable::Direction::Vertical(
        scrollable::Scrollbar::new()
            .width(5)
            .scroller_width(5)
            .margin(2),
    )
}
