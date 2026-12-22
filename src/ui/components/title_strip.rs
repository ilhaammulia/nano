//! Transparent system bar that replaces the OS title bar: logo and wordmark on the left,
//! the current section name beside them, then sync status, clock and the window buttons on
//! the right. It floats over whatever is behind it (art on Home, the base colour elsewhere)
//! and the empty middle drags the window.

use crate::ui::components::buttons::{alpha, hex};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, img, px, Context, FontWeight, Image, ImageFormat, ObjectFit, SharedString, WindowControlArea};
use std::sync::{Arc, OnceLock};

/// The Nano logo, embedded so the portable exe needs no loose files.
fn logo_image() -> Arc<Image> {
    static LOGO: OnceLock<Arc<Image>> = OnceLock::new();
    LOGO.get_or_init(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../../../assets/icons/nano-256.png").to_vec(),
        ))
    })
    .clone()
}

/// The logo at a square size in pixels.
fn logo(size: f32) -> impl IntoElement {
    img(logo_image()).size(px(size)).flex_none().object_fit(ObjectFit::Contain)
}

pub fn title_strip(
    section: &str,
    active_tab: usize,
    narrow: bool,
    clock: &str,
    sync: &str,
    syncing: bool,
    playing: Option<&str>,
    c: &crate::ui::theme::SemanticColorTokens,
    _cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let button = |id: &'static str, glyph: &'static str, area: WindowControlArea, danger: bool| {
        let hover = if danger { "#E81123".to_string() } else { alpha(&c.text_primary, "1f") };
        div()
            .id(id)
            .window_control_area(area)
            .w(px(46.))
            .h(px(34.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(gpui_kit::rems(15. / 16.))
            .text_color(hex(&alpha(&c.text_secondary, "cc")))
            .cursor_pointer()
            .hover(move |s| s.bg(hex(&hover)).text_color(gpui_kit::white()))
            .child(glyph)
    };
    let dot = if syncing { c.status_warning.clone() } else { c.status_success.clone() };
    div()
        .id("title-strip")
        .w_full()
        .h(px(60.))
        .flex()
        .items_center()
        .child(
            div()
                .h_full()
                .pl_5()
                .pr_4()
                .flex()
                .items_center()
                .gap_3()
                .child(logo(26.))
                .child(
                    div()
                        .text_size(gpui_kit::rems(15. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .child("NANO"),
                )
                .child(div().w(px(1.)).h(px(18.)).bg(hex(&alpha(&c.line(), "cc")))),
        )
        .child(
            div()
                .h_full()
                .flex()
                .items_center()
                .gap_1()
                .children(crate::ui::TABS.iter().enumerate().map(|(i, (label, icon))| {
                    let on = i == active_tab;
                    let hover = alpha(&c.text_primary, "14");
                    div()
                        .id(("nav-tab", i))
                        .h(px(38.))
                        .px_3()
                        .flex()
                        .items_center()
                        .gap_2()
                        .rounded(px(10.))
                        .cursor_pointer()
                        .text_size(gpui_kit::rems(15. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .when(on, |d| {
                            d.bg(hex(&alpha(&c.accent_primary, "33")))
                                .text_color(hex(&c.text_primary))
                                .border_b_2()
                                .border_color(hex(&c.accent_primary))
                        })
                        .when(!on, |d| {
                            d.text_color(hex(&c.text_secondary))
                                .hover(move |s| s.bg(hex(&hover)))
                        })
                        .child(crate::ui::components::icons::icon(
                            *icon,
                            18.,
                            if on { &c.accent_primary } else { &c.text_secondary },
                        ))
                        .when(!narrow, |d| d.child(*label))
                        .on_click(_cx.listener(move |this, _, _, cx| this.goto_tab(i, cx)))
                }))
                .when(!section.is_empty(), |d| {
                    d.child(
                        div()
                            .pl_3()
                            .text_size(gpui_kit::rems(13. / 16.))
                            .text_color(hex(&c.text_muted))
                            .child(SharedString::from(format!("› {section}"))),
                    )
                }),
        )
        .child(
            div()
                .id("title-drag")
                .window_control_area(WindowControlArea::Drag)
                .flex_1()
                .h_full(),
        )
        .child(
            div()
                .h_full()
                .flex()
                .items_center()
                .gap_4()
                .pr_4()
                .when_some(playing, |d, game_title| {
                    let pill_bg = alpha(&c.status_success, "22");
                    let pill_border = alpha(&c.status_success, "66");
                    let pill_hover = alpha(&c.status_success, "36");
                    let label = if narrow {
                        "Playing".to_string()
                    } else {
                        format!("Playing · {game_title}")
                    };
                    d.child(
                        div()
                            .id("header-playing-pill")
                            .h(px(30.))
                            .px_3()
                            .max_w(px(if narrow { 110. } else { 240. }))
                            .rounded(px(15.))
                            .bg(hex(&pill_bg))
                            .border_1()
                            .border_color(hex(&pill_border))
                            .cursor_pointer()
                            .hover(move |s| s.bg(hex(&pill_hover)))
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().size(px(7.)).flex_none().rounded(px(4.)).bg(hex(&c.status_success)))
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(gpui_kit::rems(13. / 16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(hex(&c.text_primary))
                                    .child(SharedString::from(label)),
                            )
                            .on_click(_cx.listener(|this, _, _, cx| {
                                this.open_game_menu(cx);
                            })),
                    )
                })
                .when(!narrow, |d| d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().size(px(7.)).rounded(px(4.)).bg(hex(&dot)))
                        .child(
                            div()
                                .text_size(gpui_kit::rems(13. / 16.))
                                .text_color(hex(&c.text_secondary))
                                .child(SharedString::from(sync.to_string())),
                        ),
                ))
                .child(
                    div()
                        .text_size(gpui_kit::rems(17. / 16.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(clock.to_string())),
                ),
        )
        .child(
            div()
                .h_full()
                .flex()
                .items_center()
                .gap_1()
                .pr_3()
                .child(button("win-min", "—", WindowControlArea::Min, false))
                .child(button("win-max", "☐", WindowControlArea::Max, false))
                .child(button("win-close", "✕", WindowControlArea::Close, true)),
        )
}
