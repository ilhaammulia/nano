//! Slim custom title strip that replaces the OS caption: drag area plus window buttons.
//! The window controls use GPUI's control areas, so Windows handles the clicks natively
//! (including snap layouts on the maximize button).

use crate::ui::components::buttons::{hex, zone_top};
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

/// The top bar: logo on the left, then sync status, the clock and the window buttons on
/// the right. The empty middle drags the window. The search button lives in the Library
/// header next to the filter tabs. No battery readout.
pub fn title_strip(
    clock: &str,
    sync: &str,
    _query: &str,
    c: &crate::ui::theme::SemanticColorTokens,
    _cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let button = |id: &'static str, glyph: &'static str, area: WindowControlArea, danger: bool| {
        let hover = if danger { "#E81123".to_string() } else { c.bg_elevated.clone() };
        div()
            .id(id)
            .window_control_area(area)
            .w(px(52.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(hex(&c.text_secondary))
            .hover(move |s| s.bg(hex(&hover)).text_color(gpui_kit::white()))
            .child(glyph)
    };
    div()
        .id("title-strip")
        .w_full()
        .h(px(64.))
        .flex()
        .items_center()
        .bg(hex(&zone_top(c)))
        .child(div().h_full().pl_6().pr_4().flex().items_center().child(logo(40.)))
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
                .gap_6()
                .pr_4()
                .text_size(gpui_kit::rems(20. / 16.))
                .text_color(hex(&c.text_secondary))
                .child(SharedString::from(sync.to_string()))
                .child(
                    div()
                        .text_color(hex(&c.text_primary))
                        .font_weight(FontWeight::MEDIUM)
                        .child(SharedString::from(clock.to_string())),
                )
        )
        .child(
            div()
                .h_full()
                .flex()
                .child(button("win-min", "—", WindowControlArea::Min, false))
                .child(button("win-max", "☐", WindowControlArea::Max, false))
                .child(button("win-close", "✕", WindowControlArea::Close, true)),
        )
}
