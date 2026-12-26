//! Rendering for the two-pane Settings view.

use super::settings::{SettingsCategory, SettingsOption, SettingsState};
use crate::ui::components::buttons::{alpha, hex, toggle};
use crate::ui::components::icons::{emulator_logo, icon, Icon};
use crate::ui::components::steam::page;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, Context, FontWeight};

/// Card under About > License showing what the updater is doing right now.
fn update_card(c: &crate::ui::theme::SemanticColorTokens) -> gpui_kit::AnyElement {
    use crate::updater::UpdateState;

    let st = crate::updater::state();
    let tone = match &st {
        UpdateState::UpToDate { .. } => c.status_success.clone(),
        UpdateState::Failed(_) => c.status_danger.clone(),
        UpdateState::Idle => c.accent_secondary.clone(),
        _ => c.accent_primary.clone(),
    };
    let glyph = match &st {
        UpdateState::UpToDate { .. } => Icon::Check,
        _ => Icon::Download,
    };
    let headline = crate::ui::components::busy::dots(&st.headline());
    let detail = st.detail();
    let progress = st.progress();

    div()
        .id("about-update-card")
        .w_full()
        .p_4()
        .rounded(px(12.))
        .bg(hex(&c.soft()))
        .flex()
        .items_center()
        .gap_4()
        .child(
            div()
                .size(px(42.))
                .flex_none()
                .rounded(px(21.))
                .flex()
                .items_center()
                .justify_center()
                .bg(hex(&alpha(&tone, "26")))
                .child(icon(glyph, 20., &tone)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(gpui_kit::rems(16. / 16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(&c.text_primary))
                        .child(headline),
                )
                .child(
                    div()
                        .text_size(gpui_kit::rems(13. / 16.))
                        .text_color(hex(&c.text_secondary))
                        .child(detail),
                )
                .when_some(progress, |d, fraction| {
                    d.child(
                        div()
                            .mt_2()
                            .w_full()
                            .h(px(6.))
                            .rounded(px(3.))
                            .bg(hex(&c.bg_base))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui_kit::relative(fraction))
                                    .rounded(px(3.))
                                    .bg(hex(&tone)),
                            ),
                    )
                }),
        )
        .into_any_element()
}

fn category_icon(cat: SettingsCategory) -> Icon {
    match cat {
        SettingsCategory::Appearance => Icon::Palette,
        SettingsCategory::Controllers => Icon::Gamepad,
        SettingsCategory::Emulators => Icon::Console,
        SettingsCategory::Cloud => Icon::Cloud,
        SettingsCategory::Discord => Icon::Chat,
        SettingsCategory::RetroAchievements => Icon::Trophy,
        SettingsCategory::Library => Icon::Grid,
        SettingsCategory::About => Icon::Info,
    }
}

/// What sits at the right end of an option row: a switch, the theme picker or plain text.
fn option_value(opt: &SettingsOption, c: &crate::ui::theme::SemanticColorTokens) -> gpui_kit::Div {
    let text = |t: String| {
        div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(gpui_kit::rems(14. / 16.))
            .text_color(hex(&c.text_secondary))
            .child(t)
    };
    if matches!(opt.value.as_str(), "On" | "Off") {
        return toggle(opt.value == "On", c);
    }
    if opt.label != "Theme" {
        return text(opt.value.clone());
    }
    let dot = |color: &str| div().size(px(14.)).rounded(px(7.)).bg(hex(color));
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(34.))
        .px_3()
        .rounded(px(9.))
        .bg(hex(&c.soft_hover()))
        .child(dot(&c.accent_primary))
        .child(dot(&c.accent_secondary))
        .child(text(opt.value.clone()).text_color(hex(&c.text_primary)))
        .child(div().text_color(hex(&c.text_muted)).child("›"))
}

/// Render the two-pane settings view.
pub fn settings_view(
    state: &SettingsState,
    win_w: f32,
    text_scale: f32,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let options = state.options();
    let current_cat = state.current_category();
    let clear = alpha(&c.bg_base, "00");

    // Left: the sections. The open one keeps a soft fill; the ring shows where focus is.
    let categories: Vec<_> = state
        .categories
        .iter()
        .enumerate()
        .map(|(i, cat)| {
            let active = state.category_focused == i;
            let focused = active && !state.in_category;
            let hover = c.soft();
            div()
                .id(("set-cat", i))
                .w_full()
                .h(px(44.))
                .flex_none()
                .px_3()
                .flex()
                .items_center()
                .gap_3()
                .rounded(px(10.))
                .border_2()
                .border_color(hex(if focused { &c.focus_ring } else { &clear }))
                .cursor_pointer()
                .text_size(gpui_kit::rems(15. / 16.))
                .font_weight(FontWeight::MEDIUM)
                .when(active, |d| d.bg(hex(&c.soft_hover())).text_color(hex(&c.text_primary)))
                .when(!active, |d| {
                    d.text_color(hex(&c.text_secondary)).hover(move |s| s.bg(hex(&hover)))
                })
                .child(icon(category_icon(*cat), 18., if active { &c.accent_secondary } else { &c.text_muted }))
                .child(cat.label())
                .on_click(cx.listener(move |this, _, _, cx| this.settings_category_click(i, cx)))
                .into_any_element()
        })
        .collect();

    // Right: one card holding the section's options.
    let mut option_rows: Vec<_> = options
        .iter()
        .enumerate()
        .map(|(i, opt)| {
            let focused = state.option_focused == i && state.in_category;
            let hover = c.soft();
            let hint = super::settings::option_hint(&opt.label);
            let emulator = match opt.label.as_str() {
                "PCSX2 path" => Some("pcsx2"),
                "PPSSPP path" => Some("ppsspp"),
                "Azahar path" => Some("azahar"),
                "DuckStation path" => Some("duckstation"),
                "Dolphin path" => Some("dolphin"),
                _ => None,
            };
            div()
                .id(("set-opt", i))
                .w_full()
                .min_h(gpui_kit::rems(60. / 16.))
                .flex_none()
                .px_4()
                .py_2()
                .flex()
                .items_center()
                .gap_4()
                .rounded(px(10.))
                .border_2()
                .border_color(hex(if focused { &c.focus_ring } else { &clear }))
                .cursor_pointer()
                .when(focused, |d| d.bg(hex(&c.focus_fill())))
                .when(!focused, |d| d.hover(move |s| s.bg(hex(&hover))))
                .when_some(emulator, |d, id| d.child(emulator_logo(id, 28.)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(150.))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(gpui_kit::rems(16. / 16.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(hex(&c.text_primary))
                                .child(opt.label.clone()),
                        )
                        .when(!hint.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_size(gpui_kit::rems(13. / 16.))
                                    .text_color(hex(&c.text_muted))
                                    .child(hint),
                            )
                        }),
                )
                .child(option_value(opt, c))
                .on_click(cx.listener(move |this, _, _, cx| this.settings_option_click(i, cx)))
                .into_any_element()
        })
        .collect();

    // Settings > About: live update status under the rows, so checking, downloading
    // and installing are visible at a glance (and on the controller without reading).
    if current_cat == Some(SettingsCategory::About) {
        option_rows.push(div().w_full().flex_none().p_2().child(update_card(c)).into_any_element());
    }

    let left = div()
        .id("settings-cat-list")
        .track_scroll(&crate::ui::components::motion::follow_scroll("settings-cats", state.category_focused))
        .w(px(if win_w < 1000.0 { (216. * text_scale).min(252.) } else { 248. * text_scale.max(1.0) }))
        .h_full()
        .flex_none()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1()
        .children(categories);

    let right = div()
        .flex_1()
        .min_w_0()
        .max_w(px(920.))
        .h_full()
        .flex()
        .flex_col()
        .gap_3()
        .when_some(current_cat, |d, cat| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .px_1()
                    .child(
                        div()
                            .text_size(gpui_kit::rems(18. / 16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(&c.text_primary))
                            .child(cat.label()),
                    )
                    .child(
                        div()
                            .text_size(gpui_kit::rems(14. / 16.))
                            .text_color(hex(&c.text_muted))
                            .child(cat.description()),
                    ),
            )
            .child(
                div()
                    .id("settings-opt-list")
                    .track_scroll(&crate::ui::components::motion::follow_scroll("settings-opts", state.option_focused))
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_1p5()
                    .rounded(px(14.))
                    .bg(hex(&c.bg_surface))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(option_rows),
            )
        });

    page(
        "Settings",
        &state.status,
        div().flex_1().min_h_0().pb_4().flex().gap_8().child(left).child(right),
        c,
        cx,
    )
    .into_any_element()
}
