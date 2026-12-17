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

/// The top bar: search box on the left (opens the Library search), then sync status, the
/// clock and the window buttons on the right. Only the empty middle drags the window, so the
/// search box stays clickable. No battery readout.
pub fn title_strip(
    clock: &str,
    sync: &str,
    query: &str,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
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
    // Magnifier drawn from two shapes (no icon font needed).
    let icon_color = hex(&c.text_primary);
    let magnifier = div()
        .relative()
        .size(px(30.))
        .flex_none()
        .child(div().size(px(20.)).rounded(px(10.)).border_2().border_color(icon_color))
        .child(div().absolute().left(px(19.)).top(px(19.)).w(px(9.)).h(px(4.)).rounded(px(2.)).bg(icon_color));
    let (text, color) = if query.is_empty() {
        ("Search for games and profiles…".to_string(), hex(&c.text_muted))
    } else {
        (query.to_string(), hex(&c.text_primary))
    };
    div()
        .id("title-strip")
        .w_full()
        .h(px(64.))
        .flex()
        .items_center()
        .bg(hex(&zone_top(c)))
        .child(
            div()
                .id("top-search")
                .h_full()
                .w(px(560.))
                .px_6()
                .flex()
                .items_center()
                .gap_4()
                .cursor_pointer()
                .child(magnifier)
                .child(
                    div()
                        .text_size(gpui_kit::rems(22. / 16.))
                        .text_color(color)
                        .overflow_hidden()
                        .child(SharedString::from(text)),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_search(cx);
                })),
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
                .child(
                    div()
                        .size(px(40.))
                        .rounded(px(4.))
                        .bg(hex(&c.accent_primary))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(logo(28.)),
                ),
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
