//! Updates of the app: the notice in the status bar and the row in the settings.

use eframe::egui::{self, Align, Color32, Frame, Layout, Margin, RichText, Ui};

use crate::app::App;
use crate::settings::Settings;
use crate::theme::{self, pal};
use crate::update::{CURRENT, State, Updates};
use crate::widgets;

const INSTALL: &str = "Close and install";
const INSTALL_TIP: &str = "AfterSight closes, and opens again with the same repositories";

fn small(text: impl Into<String>, color: Color32) -> RichText {
    RichText::new(text).font(theme::ui_font(11.5)).color(color)
}

fn link(ui: &mut Ui, text: &str, tip: &str) -> bool {
    let label = egui::Label::new(small(text, pal().accent)).selectable(false).sense(egui::Sense::click());
    ui.add(label).on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// In the status bar, when there is something to say. Returns whether there was.
pub fn notice(app: &App, updates: &mut Updates, ui: &mut Ui) -> bool {
    match updates.state.clone() {
        State::Available(release) => {
            let tip = format!("Download version {}. It is installed later, when you say so.", release.version);
            if link(ui, &format!("Update to {}", release.version), &tip) {
                updates.download();
            }
            if link(ui, "What's new", &release.page) {
                ui.ctx().open_url(egui::OpenUrl::new_tab(release.page));
            }
        }
        State::Downloading(release) => {
            ui.label(small(format!("Downloading {}…", release.version), pal().muted));
        }
        State::Ready(release) => {
            ui.label(small(format!("{} is downloaded", release.version), pal().muted));
            let button = egui::Button::new(small(INSTALL, pal().on_accent)).fill(pal().accent).min_size(egui::vec2(0.0, 20.0));
            if ui.add(button).on_hover_text(INSTALL_TIP).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                updates.install();
            }
        }
        State::Installing(release) => {
            ui.label(small(format!("Installing {}…", release.version), pal().muted));
        }
        State::Installed(_) if app.comment.is_some() => {
            ui.label(small("Restarts to update when you finish the comment", pal().muted));
        }
        State::Installed(_) => {
            ui.label(small("Restarting…", pal().muted));
        }
        State::Failed(error, Some(release)) => {
            let tip = format!("{error}\n\nClick to download it by hand.");
            if link(ui, &format!("Could not update to {}", release.version), &tip) {
                ui.ctx().open_url(egui::OpenUrl::new_tab(release.page));
                updates.state = State::Idle;
            }
        }
        State::Updated => {
            // Their MCP servers are still the old version.
            let text = format!("Updated to {CURRENT}: restart your open coding agents");
            if link(ui, &text, "Click to dismiss") {
                updates.state = State::Idle;
            }
        }
        State::Idle | State::Checking | State::UpToDate | State::Failed(_, None) => return false,
    }
    true
}

/// The version, whether to look for updates, and looking now.
pub fn settings_row(ui: &mut Ui, settings: &mut Settings, updates: &mut Updates, pad: f32) {
    Frame::new().inner_margin(Margin::symmetric(pad as i8, 10)).show(ui, |ui| {
        // As tall as the buttons, so the text is centered with them.
        ui.spacing_mut().interact_size.y = 30.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            let text = |t: String, c| RichText::new(t).font(theme::ui_font(12.5)).color(c);
            ui.label(text(format!("AfterSight {CURRENT}"), pal().text));
            ui.checkbox(&mut settings.check_updates, text("Check for updates automatically".into(), pal().text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if !updates.possible() {
                    ui.label(text("Only the installed app updates itself".into(), pal().muted));
                    return;
                }
                let status = match &updates.state {
                    State::Available(release) => {
                        let label = format!("Update to {}", release.version);
                        if widgets::button(ui, None, &label, None, true).clicked() {
                            updates.download();
                        }
                        return;
                    }
                    State::Ready(release) => {
                        let status = format!("{} is downloaded", release.version);
                        if widgets::button(ui, None, INSTALL, None, true).on_hover_text(INSTALL_TIP).clicked() {
                            updates.install();
                        }
                        ui.label(text(status, pal().muted));
                        return;
                    }
                    State::Checking => "Checking…".to_owned(),
                    State::Downloading(release) => format!("Downloading {}…", release.version),
                    State::Installing(release) => format!("Installing {}…", release.version),
                    State::Installed(_) => "Restarting…".to_owned(),
                    State::UpToDate => "You have the latest version".to_owned(),
                    State::Failed(error, _) => error.clone(),
                    State::Idle | State::Updated => String::new(),
                };
                let busy = matches!(updates.state, State::Checking | State::Downloading(_) | State::Installing(_) | State::Installed(_));
                if !busy && widgets::button(ui, None, "Check now", None, false).clicked() {
                    updates.check(true);
                }
                let label = egui::Label::new(text(status.clone(), pal().muted)).truncate();
                if !status.is_empty() {
                    ui.add(label).on_hover_text(status);
                }
            });
        });
    });
}
