//! Reusable GPUI widgets built from the theme tokens.

use std::path::PathBuf;

use gpui::{
    BoxShadow, Div, ElementId, FontWeight, ObjectFit, Stateful, StyledImage, div, img, linear_color_stop,
    linear_gradient, prelude::*, px, rgba, white,
};

use crate::icons::{self, Icon};
use crate::theme::{Theme, with_alpha};

/// Base card: filled surface, hairline border, 14 px radius, crisp subtle shadow.
pub fn card(theme: &Theme) -> Div {
    div()
        .bg(theme.card())
        .border_1()
        .border_color(theme.border())
        .rounded(px(14.))
        .shadow(theme.card_shadow())
}

/// Centered max-width container for reading / settings / tool pages so copy
/// never stretches awkwardly across ultrawide screens.
pub fn page_wrap(max_width: f32) -> Div {
    div().w_full().max_w(px(max_width)).mx_auto().flex().flex_col().gap(px(14.))
}

/// Small rounded label ("LIVE", "演示数据", "胜", queue tags…).
pub fn badge(id: impl Into<ElementId>, label: impl Into<String>, bg: gpui::Rgba, fg: gpui::Rgba) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(22.))
        .px(px(8.))
        .rounded(px(999.))
        .bg(bg)
        .text_color(fg)
        .text_size(px(11.5))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .child(label.into())
}

/// Sidebar navigation row with crisp vector icon and optional trailing status pill.
pub fn nav_item(
    theme: &Theme,
    id: impl Into<ElementId>,
    icon_kind: Icon,
    label: &'static str,
    active: bool,
) -> Stateful<Div> {
    nav_item_with_badge(theme, id, icon_kind, label, active, None)
}

/// Sidebar navigation row with optional trailing badge `(text, color_hex)`.
pub fn nav_item_with_badge(
    theme: &Theme,
    id: impl Into<ElementId>,
    icon_kind: Icon,
    label: &'static str,
    active: bool,
    status: Option<(&str, u32)>,
) -> Stateful<Div> {
    let theme = *theme;
    let bg = if active { theme.accent_soft() } else { rgba(0x00000000) };
    let border = if active { theme.accent_line() } else { rgba(0x00000000) };
    let fg = if active { theme.text() } else { theme.text_muted() };
    let icon_color = if active { theme.accent() } else { theme.text_subtle() };
    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .gap(px(10.))
        .h(px(40.))
        .px(px(11.))
        .rounded(px(10.))
        .border_1()
        .border_color(border)
        .bg(bg)
        .cursor_pointer()
        .hover(move |s| if active { s } else { s.bg(theme.wash()) })
        .active(move |s| s.bg(theme.wash_strong()))
        .children(active.then(|| {
            div()
                .absolute()
                .left(px(0.))
                .top(px(9.))
                .bottom(px(9.))
                .w(px(3.))
                .rounded(px(999.))
                .bg(theme.accent())
        }))
        .child(icons::icon(icon_kind, 16., icon_color))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_size(px(13.5))
                .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                .text_color(fg)
                .child(label),
        )
        .children(status.map(|(text, hex)| {
            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.))
                .h(px(19.))
                .px(px(6.))
                .rounded(px(999.))
                .bg(with_alpha(hex, if theme.dark { 0.2 } else { 0.13 }))
                .child(div().size(px(6.)).rounded(px(999.)).bg(with_alpha(hex, 1.0)))
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(with_alpha(hex, 1.0))
                        .whitespace_nowrap()
                        .child(text.to_owned()),
                )
        }))
}

/// Filter / segmented chip.
pub fn chip(theme: &Theme, id: impl Into<ElementId>, label: impl Into<String>, active: bool) -> Stateful<Div> {
    let theme = *theme;
    let fg = if active { theme.on_accent() } else { theme.text_muted() };
    let bg = if active { theme.accent() } else { rgba(0x00000000) };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(30.))
        .px(px(14.))
        .rounded(px(999.))
        .border_1()
        .border_color(if active { rgba(0x00000000) } else { theme.border() })
        .bg(bg)
        .text_size(px(13.))
        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| if active { s.bg(theme.accent_hover()) } else { s.bg(theme.wash()) })
        .active(move |s| s.opacity(0.88))
        .child(label.into())
}

/// Outlined or filled action button.
pub fn button(theme: &Theme, id: impl Into<ElementId>, label: impl Into<String>, primary: bool) -> Stateful<Div> {
    let theme = *theme;
    let (bg, fg, border) = if primary {
        (theme.accent(), theme.on_accent(), rgba(0x00000000))
    } else {
        (theme.card_raised(), theme.text(), theme.border_strong())
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(34.))
        .px(px(15.))
        .rounded(px(9.))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_color(fg)
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(move |s| if primary { s.bg(theme.accent_hover()) } else { s.bg(theme.wash()) })
        .active(move |s| s.opacity(0.88))
        .child(label.into())
}

/// Circular gradient avatar with an initial (and an optional level pill drawn by the caller).
pub fn avatar(theme: &Theme, initial: &str, size: f32) -> Div {
    let to = theme.secondary;
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(999.))
        .border_2()
        .border_color(with_alpha(0xFFFFFF, if theme.dark { 0.22 } else { 0.55 }))
        .bg(linear_gradient(
            135.,
            linear_color_stop(with_alpha(theme.accent, 1.0), 0.),
            linear_color_stop(with_alpha(to, 1.0), 1.),
        ))
        .shadow(theme.glow_shadow(theme.accent))
        .text_color(white())
        .text_size(px(size * 0.4))
        .font_weight(FontWeight::BOLD)
        .child(initial.to_uppercase())
}

/// Avatar that prefers a real icon (champion / profile icon) and falls back
/// to the gradient initial while the image is missing or still loading.
pub fn avatar_icon(theme: &Theme, image: Option<PathBuf>, initial: &str, size: f32) -> Div {
    let Some(path) = image else {
        return avatar(theme, initial, size);
    };
    let theme_copy = *theme;
    let fallback_initial = initial.to_uppercase();
    let ring = with_alpha(0xFFFFFF, if theme.dark { 0.22 } else { 0.55 });
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(size / 2.0))
        .overflow_hidden()
        .border_2()
        .border_color(ring)
        .shadow(theme.glow_shadow(theme.accent))
        .child(
            img(path)
                .size(px(size))
                .rounded(px(size / 2.0))
                .object_fit(ObjectFit::Cover)
                .with_fallback(move || {
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(size))
                        .rounded(px(999.))
                        .bg(linear_gradient(
                            135.,
                            linear_color_stop(theme_copy.accent(), 0.),
                            linear_color_stop(theme_copy.secondary(), 1.),
                        ))
                        .text_color(white())
                        .text_size(px(size * 0.4))
                        .font_weight(FontWeight::BOLD)
                        .child(fallback_initial.clone())
                        .into_any_element()
                }),
        )
}

/// Rounded-square champion icon with a coloured border (match-card style).
pub fn square_icon(theme: &Theme, image: Option<PathBuf>, initial: &str, size: f32, border: gpui::Rgba) -> Div {
    let radius = (size * 0.22).max(6.0);
    let Some(path) = image else {
        return div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(size))
            .rounded(px(radius))
            .border_2()
            .border_color(border)
            .bg(linear_gradient(
                135.,
                linear_color_stop(theme.accent(), 0.),
                linear_color_stop(theme.secondary(), 1.),
            ))
            .text_color(white())
            .text_size(px(size * 0.4))
            .font_weight(FontWeight::BOLD)
            .child(initial.to_uppercase());
    };
    let theme_copy = *theme;
    let fallback_initial = initial.to_uppercase();
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(radius))
        .overflow_hidden()
        .border_2()
        .border_color(border)
        .child(
            img(path)
                .size(px(size))
                .object_fit(ObjectFit::Cover)
                .with_fallback(move || {
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(size))
                        .bg(linear_gradient(
                            135.,
                            linear_color_stop(theme_copy.accent(), 0.),
                            linear_color_stop(theme_copy.secondary(), 1.),
                        ))
                        .text_color(white())
                        .text_size(px(size * 0.4))
                        .font_weight(FontWeight::BOLD)
                        .child(fallback_initial.clone())
                        .into_any_element()
                }),
        )
}

/// Compact chip used by dense filter columns (height 26 instead of 30).
pub fn mini_chip(theme: &Theme, id: impl Into<ElementId>, label: impl Into<String>, active: bool) -> Stateful<Div> {
    let theme = *theme;
    let fg = if active { theme.accent() } else { theme.text_muted() };
    let bg = if active { theme.accent_soft() } else { rgba(0x00000000) };
    let border = if active { theme.accent_line() } else { theme.border() };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(26.))
        .px(px(10.))
        .rounded(px(999.))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_size(px(12.5))
        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
        .text_color(fg)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |s| if active { s } else { s.bg(theme.wash()) })
        .active(move |s| s.opacity(0.86))
        .child(label.into())
}

/// Pill-shaped switch. Attach `.on_click(listener)` in the app.
pub fn toggle(theme: &Theme, id: impl Into<ElementId>, on: bool) -> Stateful<Div> {
    let theme = *theme;
    div()
        .id(id)
        .flex()
        .items_center()
        .w(px(42.))
        .h(px(24.))
        .px(px(3.))
        .rounded(px(999.))
        .flex_none()
        .bg(if on { theme.accent() } else { with_alpha(theme.text, 0.16) })
        .cursor_pointer()
        .hover(move |s| s.opacity(0.9))
        .child(
            div()
                .size(px(18.))
                .ml(if on { px(18.) } else { px(0.) })
                .rounded(px(999.))
                .bg(white())
                .shadow(vec![BoxShadow::new(px(0.), px(1.), with_alpha(0x000000, 0.25).into())]),
        )
}

/// Overview stat card: label, large value and a hint line.
pub fn stat_card(
    theme: &Theme,
    label: &'static str,
    value: String,
    hint: String,
    tint: gpui::Rgba,
    glyph: &'static str,
) -> Div {
    let theme = *theme;
    card(&theme)
        .flex_1()
        .flex()
        .flex_col()
        .gap(px(8.))
        .p(px(16.))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(div().text_size(px(12.)).text_color(theme.text_muted()).child(label))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(26.))
                        .rounded(px(8.))
                        .bg(with_alpha(theme.text, 0.05))
                        .text_size(px(14.))
                        .text_color(tint)
                        .child(glyph),
                ),
        )
        .child(
            div()
                .text_size(px(24.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text())
                .child(value),
        )
        .child(div().text_size(px(12.)).text_color(theme.text_subtle()).child(hint))
}

/// Horizontal progress bar (0..=1).
pub fn progress_bar(theme: &Theme, fraction: f32, color: gpui::Rgba) -> Div {
    let fraction = fraction.clamp(0.0, 1.0);
    let track = with_alpha(theme.text, 0.08);
    div()
        .w_full()
        .h(px(6.))
        .rounded(px(999.))
        .bg(track)
        .child(
            div()
                .h(px(6.))
                .w(gpui::relative(fraction))
                .rounded(px(999.))
                .bg(color),
        )
}

/// Miniature window drawn with a theme's own colors, used by the theme picker.
pub fn theme_preview(theme: &Theme) -> Div {
    let theme = *theme;
    let dot = |c: gpui::Rgba, w: f32| div().h(px(4.)).w(px(w)).rounded(px(999.)).bg(c);
    div()
        .w_full()
        .h(px(88.))
        .rounded(px(10.))
        .border_1()
        .border_color(theme.border())
        .bg(theme.bg())
        .overflow_hidden()
        .flex()
        .flex_row()
        .child(
            div()
                .w(px(34.))
                .h_full()
                .bg(theme.sidebar())
                .border_r_1()
                .border_color(theme.border())
                .flex()
                .flex_col()
                .gap(px(6.))
                .p(px(7.))
                .child(dot(theme.accent(), 14.))
                .child(dot(theme.text_subtle(), 18.))
                .child(dot(theme.text_subtle(), 14.))
                .child(dot(theme.text_subtle(), 16.)),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(6.))
                .p(px(8.))
                .child(
                    div()
                        .h(px(26.))
                        .w_full()
                        .rounded(px(6.))
                        .bg(linear_gradient(
                            120.,
                            linear_color_stop(theme.hero_from(), 0.),
                            linear_color_stop(theme.hero_to(), 1.),
                        ))
                        .flex()
                        .items_center()
                        .px(px(6.))
                        .child(dot(with_alpha(theme.accent, 0.9), 12.)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex_1()
                                .h(px(22.))
                                .rounded(px(5.))
                                .bg(theme.card())
                                .border_1()
                                .border_color(theme.border()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h(px(22.))
                                .rounded(px(5.))
                                .bg(theme.card())
                                .border_1()
                                .border_color(theme.border()),
                        ),
                ),
        )
}

/// A thin divider line.
pub fn divider(theme: &Theme) -> Div {
    div().h(px(1.)).w_full().bg(theme.border())
}

/// Glow blob used as decoration inside the hero (absolute positioned by caller).
pub fn glow_blob(color: gpui::Rgba, size: f32) -> Div {
    div().size(px(size)).rounded(px(999.)).bg(color)
}

/// Floating shadow for accent-filled primary button-like elements.
pub fn glow(theme: &Theme, hex: u32) -> Vec<BoxShadow> {
    theme.glow_shadow(hex)
}
