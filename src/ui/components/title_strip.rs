//! Slim custom title strip that replaces the OS caption: drag area plus window buttons.
//! The window controls use GPUI's control areas, so Windows handles the clicks natively
//! (including snap layouts on the maximize button).

use crate::ui::components::buttons::hex;
use gpui_kit::prelude::*;
use gpui_kit::{div, img, px, Image, ImageFormat, ObjectFit, WindowControlArea};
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

/// The top bar: logo, then the clock and sync status (no battery), then the window buttons.
pub fn title_strip(clock: &str, sync: &str, c: &crate::ui::theme::SemanticColorTokens) -> impl IntoElement {
    let button = |id: &'static str, glyph: &'static str, area: WindowControlArea, danger: bool| {
        let hover = if danger { "#E81123".to_string() } else { c.bg_surface.clone() };
        div()
            .id(id)
            .window_control_area(area)
            .w(px(46.))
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
        .window_control_area(WindowControlArea::Drag)
        .w_full()
        .h(px(32.))
        .flex()
        .items_center()
        .justify_between()
        .bg(hex(&c.bg_base))
        .border_b_1()
        .border_color(hex(&c.line()))
        .child(
            div()
                .px_3()
                .flex()
                .items_center()
                .gap_2()
                .text_color(hex(&c.text_secondary))
                .child(logo(18.)),
        )
        .child(
            div()
                .h_full()
                .flex()
                .items_center()
                .child(
                    div()
                        .px_3()
                        .flex()
                        .items_center()
                        .gap_3()
                        .text_xs()
                        .text_color(hex(&c.text_secondary))
                        .child(sync.to_string())
                        .child(div().text_color(hex(&c.text_primary)).child(clock.to_string())),
                )
                .child(button("win-min", "—", WindowControlArea::Min, false))
                .child(button("win-max", "☐", WindowControlArea::Max, false))
                .child(button("win-close", "✕", WindowControlArea::Close, true)),
        )
}
