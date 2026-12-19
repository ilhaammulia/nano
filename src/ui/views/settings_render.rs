//! Rendering for the two-pane Settings view.

use super::settings::{SettingsCategory, SettingsState};
use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::page;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, Context, FontWeight};

/// Card under About > License showing what the updater is doing right now.
fn update_card(c: &crate::ui::theme::SemanticColorTokens) -> gpui_kit::AnyElement {
    use crate::ui::components::buttons::alpha;
    use crate::ui::components::icons::{self, Icon};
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
        .bg(hex(&alpha(&c.bg_surface, "e6")))
        .border_1()
        .border_color(hex(&alpha(&c.line(), "99")))
        .flex()
        .items_center()
        .gap_4()
        .child(
            div()
                .size(px(46.))
                .flex_none()
                .rounded(px(23.))
                .flex()
                .items_center()
                .justify_center()
                .bg(hex(&alpha(&tone, "26")))
                .child(icons::icon(glyph, 24., &tone)),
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
                        .text_size(gpui_kit::rems(18. / 16.))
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

/// Render the two-pane settings view.
pub fn settings_view(
    state: &SettingsState,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let options = state.options();
    let current_cat = state.current_category();

    // Left pane: category list.
    let categories: Vec<_> = state
        .categories
        .iter()
        .enumerate()
        .map(|(i, cat)| {
            let focused = state.category_focused == i && !state.in_category;
            row_button(
                "settings-cats",
                i,
                ("set-cat", i),
                cat.label().to_string(),
                "",
                focused,
                c,
                cx,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings_category_click(i, cx);
            }))
            .into_any_element()
        })
        .collect();

    // Right pane: options for the focused category (always previewed, highlighted when in_category).
    let mut option_rows: Vec<_> = options
        .iter()
        .enumerate()
        .map(|(i, opt)| {
            let focused = state.option_focused == i && state.in_category;
            let is_pill = matches!(opt.value.as_str(), "On" | "Off") || opt.label == "Theme";
            let is_on = opt.value == "On";
            let row: gpui_kit::AnyElement = if is_pill {
                let value_text = if opt.label == "Theme" {
                    format!("‹  {}  ›", opt.value)
                } else {
                    opt.value.clone()
                };
                div()
                    .id(("set-opt", i))
                    .w_full()
                    .h(px(64.))
                    .px_4()
                    .rounded(px(10.))
                    .cursor_pointer()
                    .bg(hex(&if focused { c.bg_elevated.clone() } else { c.bg_surface.clone() }))
                    .border_3()
                    .border_color(hex(&if focused { c.focus_ring.clone() } else { c.line() }))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings_option_click(i, cx);
                    }))
                    .child(
                        div()
                            .text_size(gpui_kit::rems(24. / 16.))
                            .text_color(hex(&c.text_primary))
                            .font_weight(FontWeight::MEDIUM)
                            .child(opt.label.clone()),
                    )
                    .child(
                        div()
                            .px_3()
                            .py_1()
                            .rounded(px(999.))
                            .bg(hex(&if is_on || opt.label == "Theme" {
                                c.accent_primary.clone()
                            } else {
                                c.bg_base.clone()
                            }))
                            .border_1()
                            .border_color(hex(&if is_on || opt.label == "Theme" {
                                c.accent_primary.clone()
                            } else {
                                c.line()
                            }))
                            .text_size(gpui_kit::rems(1.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(&if is_on || opt.label == "Theme" {
                                c.bg_base.clone()
                            } else {
                                c.text_secondary.clone()
                            }))
                            .child(value_text),
                    )
                    .into_any_element()
            } else {
                row_button(
                    "settings-opts",
                    i,
                    ("set-opt", i),
                    opt.label.clone(),
                    opt.value.clone(),
                    focused,
                    c,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_option_click(i, cx);
                }))
                .into_any_element()
            };
            // Emulator rows carry the emulator's icon.
            let emu = match opt.label.as_str() {
                "PCSX2 path" => Some("pcsx2"),
                "PPSSPP path" => Some("ppsspp"),
                "Azahar path" => Some("azahar"),
                "DuckStation path" => Some("duckstation"),
                "Dolphin path" => Some("dolphin"),
                _ => None,
            };
            match emu {
                Some(id) => div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .size(px(48.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(10.))
                            .bg(hex(&c.bg_surface))
                            .child(crate::ui::components::icons::emulator_logo(id, 28.)),
                    )
                    .child(div().flex_1().min_w_0().child(row))
                    .into_any_element(),
                None => row,
            }
        })
        .collect();

    // Settings > About: live update status under the rows, so checking, downloading
    // and installing are visible at a glance (and on the controller without reading).
    if current_cat == Some(SettingsCategory::About) {
        option_rows.push(
            div()
                .w_full()
                .px(px(8.))
                .pt_2()
                .pb_1()
                .child(update_card(c))
                .into_any_element(),
        );
    }

    let left = div()
        .id("settings-categories")
        .w(px(300.))
        .flex_none()
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(hex(&c.line()))
        .bg(hex(&c.bg_surface))
        .pt_2()
        .child(
            div()
                .id("settings-cat-list")
                .track_scroll(&crate::ui::components::motion::follow_scroll("settings-cats", state.category_focused))
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_1()
                .children(categories),
        );

    let right = if let Some(cat) = current_cat {
        div()
            .id("settings-options")
            .flex_1()
            .flex()
            .flex_col()
            .bg(hex(&c.bg_base))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .py_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(gpui_kit::rems(20. / 16.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(&c.text_primary))
                                    .child(cat.label()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(hex(&c.text_muted))
                                    .child(cat.description()),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(hex(&c.text_muted))
                            .child(if state.in_category {
                                "Press ← for categories"
                            } else {
                                "Press → to edit"
                            }),
                    ),
            )
            .child(
                div()
                    .id("settings-opt-list")
                    .track_scroll(&crate::ui::components::motion::follow_scroll("settings-opts", state.option_focused))
                    .flex_1()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .px_2()
                    .children(option_rows),
            )
            .into_any_element()
    } else {
        div().into_any_element()
    };

    page(
        "Settings",
        &state.status,
        div().flex_1().min_h_0().flex().gap_6().child(left).child(right),
        c,
        cx,
    )
    .into_any_element()
}

