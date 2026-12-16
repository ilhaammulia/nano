//! Emulator manager: one-click install, reinstall and remove for PCSX2 and PPSSPP.

use crate::emulator::installer::{self, InstallState};
use crate::emulator::registry;
use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::{footer, screen_header, status_line};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::Context;
use gpui_kit::{div, px};

/// What a row does when activated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmuAction {
    Install(String),
    Remove(String),
    /// A running install: nothing to do but wait.
    Busy,
    /// No build exists for this computer.
    Unsupported,
    Back,
}

/// One visible row: what it does, its title and its detail line.
pub struct EmuRow {
    pub action: EmuAction,
    pub label: String,
    pub detail: String,
}

/// Rows for the current install state. Shared by the renderer and the key handler so
/// the row you see is always the row that runs.
pub fn rows() -> Vec<EmuRow> {
    let mut rows = Vec::new();
    for e in registry::default_profiles() {
        if !installer::is_supported(&e.id) {
            rows.push(EmuRow {
                action: EmuAction::Unsupported,
                label: format!("{}  ({})", e.name, e.platform),
                detail: format!("No download for this computer ({} {})", std::env::consts::OS, std::env::consts::ARCH),
            });
            continue;
        }
        let state = installer::state(&e.id);
        match &state {
            s if s.is_busy() => rows.push(EmuRow {
                action: EmuAction::Busy,
                label: format!("{}  ({})", e.name, e.platform),
                detail: s.label(),
            }),
            InstallState::Installed => {
                rows.push(EmuRow {
                    action: EmuAction::Install(e.id.clone()),
                    label: format!("Reinstall {}  ({})", e.name, e.platform),
                    detail: "Installed. Download the latest version again".into(),
                });
                rows.push(EmuRow {
                    action: EmuAction::Remove(e.id.clone()),
                    label: format!("Remove {}", e.name),
                    detail: "Delete the installed copy".into(),
                });
            }
            other => rows.push(EmuRow {
                action: EmuAction::Install(e.id.clone()),
                label: format!("Install {}  ({})", e.name, e.platform),
                detail: match other {
                    InstallState::Failed(_) => format!("{}  -  press to retry", other.label()),
                    _ => "One click: downloads and sets it up for you".into(),
                },
            }),
        }
    }
    rows.push(EmuRow { action: EmuAction::Back, label: "Back".into(), detail: String::new() });
    rows
}

/// View state.
#[derive(Debug, Clone, Default)]
pub struct EmulatorsState {
    pub focused: usize,
    pub status: String,
}

impl EmulatorsState {
    pub fn move_focus(&mut self, delta: isize) {
        let n = rows().len() as isize;
        if n > 0 {
            self.focused = (self.focused as isize + delta).rem_euclid(n) as usize;
        }
    }
}

pub fn emulators_view(
    state: &EmulatorsState,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let rows: Vec<_> = rows()
        .into_iter()
        .enumerate()
        .map(|(i, row)| {
            row_button(("emu-row", i), row.label, row.detail, i == state.focused, c, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.emulator_click(i, cx)))
        })
        .collect();

    div()
        .size_full()
        .bg(hex(&c.bg_base))
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .px_8()
                .pt_6()
                .child(screen_header("Emulators", c, cx))
                .child(
                    div()
                        .w(px(760.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(rows),
                )
                .child(
                    div()
                        .pt_4()
                        .text_color(hex(&c.text_secondary))
                        .child("Emulators are saved in data/emulators. Nano uses them automatically."),
                )
                .child(status_line(&state.status, c)),
        )
        .child(footer(&[("A", "Select"), ("B", "Back"), ("↑↓", "Navigate")], c))
}
