//! What ties the window to a waiting agent: the bar that says so (and sends it the
//! comments), and the panel to write a comment on a file.

use eframe::egui::{self, Align, Color32, CornerRadius, Frame, Key, Layout, Margin, Modifiers, RichText, Sense, Stroke, Ui, vec2};

use crate::app::App;
use crate::icons::Icon;
use crate::theme::{self, pal};
use crate::widgets::{self, SHORTCUT_MOD};

const WIDTH: f32 = 560.0;

/// The comment being written.
pub struct CommentEditor {
    path: String,
    text: String,
    /// Frames shown. The text box takes the keyboard on the second one, so the `c` that
    /// opened the panel is not typed into it.
    frames: u32,
}

impl CommentEditor {
    pub fn new(path: String, text: String) -> Self {
        CommentEditor { path, text, frames: 0 }
    }
}

fn comments(n: usize) -> String {
    format!("{n} {}", if n == 1 { "comment" } else { "comments" })
}

/// Title and detail of the bar, if there is anything to say.
fn bar_text(app: &App) -> Option<(String, String)> {
    let h = &app.handoff;
    let all_reviewed = app.all_reviewed();
    if let Some(summary) = &h.request {
        let title = match (all_reviewed, h.drafts.len()) {
            (true, 0) => "All reviewed, letting the agent know…",
            (true, _) => "All reviewed: send your comments, or delete them to approve",
            _ => "An agent is waiting for your review",
        };
        return Some((title.into(), summary.split_whitespace().collect::<Vec<_>>().join(" ")));
    }
    if h.approved.is_some() && h.drafts.is_empty() {
        return Some((
            "Review complete, and the agent knows".into(),
            "This window closes when the changes are committed".into(),
        ));
    }
    if h.undelivered > 0 {
        return Some((
            format!("{} sent", comments(h.undelivered)),
            "No agent is waiting: it gets them when it next asks for a review".into(),
        ));
    }
    (!h.drafts.is_empty()).then(|| (format!("{} not sent yet", comments(h.drafts.len())), String::new()))
}

pub fn bar(app: &mut App, ui: &mut Ui) {
    let Some((title, detail)) = bar_text(app) else { return };
    egui::Panel::top("handoff")
        .exact_size(44.0)
        .frame(Frame::new().fill(pal().accent.gamma_multiply(0.14)).inner_margin(Margin::symmetric(20, 0)))
        .show(ui, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if !app.handoff.drafts.is_empty() {
                    let label = format!("Send {}", comments(app.handoff.drafts.len()));
                    let files: Vec<&str> = app.handoff.drafts.iter().map(|c| c.path.as_str()).collect();
                    if widgets::button(ui, None, &label, None, true).on_hover_text(files.join("\n")).clicked() {
                        app.send_comments();
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.0, pal().accent);
                    let line = |text: String, color| {
                        egui::Label::new(RichText::new(text).font(theme::ui_font(12.5)).color(color)).truncate()
                    };
                    ui.add(line(title, pal().text));
                    ui.add(line(detail, pal().muted));
                });
            });
        });
}

/// The panel to write a comment. Closing it in any way keeps the text as a draft.
pub fn editor(app: &mut App, ctx: &egui::Context) {
    let Some(mut editor) = app.comment.take() else { return };
    let p = pal();
    let mut close = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
    let response = egui::Modal::new(egui::Id::unique("comment"))
        .backdrop_color(Color32::from_black_alpha(if p.dark { 150 } else { 90 }))
        .frame(
            Frame::new()
                .fill(p.panel)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(20)),
        )
        .show(ctx, |ui| {
            ui.set_width(WIDTH);
            ui.spacing_mut().item_spacing = vec2(8.0, 12.0);
            ui.label(RichText::new("Request changes").font(theme::ui_font(15.5)).color(p.text).strong());
            let (dirs, name) = editor.path.rsplit_once('/').unwrap_or(("", &editor.path));
            let dirs: Vec<&str> = dirs.split('/').filter(|d| !d.is_empty()).collect();
            let fmt = |color| egui::TextFormat { font_id: theme::mono(12.0), color, ..Default::default() };
            let (path, _) = widgets::path_galley(ui, &dirs, name, "/", &fmt(p.muted), &fmt(p.text), ui.available_width());
            let (rect, _) = ui.allocate_exact_size(path.size(), Sense::hover());
            ui.painter().galley(rect.min, path, p.text);
            let text = ui.add(
                egui::TextEdit::multiline(&mut editor.text)
                    .hint_text("What should the agent change in this file?")
                    .font(theme::ui_font(13.0))
                    .desired_width(f32::INFINITY)
                    .desired_rows(6)
                    .margin(Margin::same(10)),
            );
            if editor.frames == 1 {
                text.request_focus();
            }
            ui.horizontal(|ui| {
                let hint = "Kept as a draft until you send your comments";
                ui.label(RichText::new(hint).font(theme::ui_font(11.5)).color(p.muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close |= widgets::button(ui, None, "Done", Some(&format!("{SHORTCUT_MOD}↵")), false).clicked();
                    if app.handoff.draft(&editor.path).is_some()
                        && widgets::icon_button(ui, Icon::Close, "Delete comment", true).clicked()
                    {
                        editor.text.clear();
                        close = true;
                    }
                });
            });
        });
    if close || response.should_close() {
        app.save_comment(&editor.path, &editor.text);
    } else {
        if editor.frames == 0 {
            ctx.request_repaint();
        }
        editor.frames += 1;
        app.comment = Some(editor);
    }
}
