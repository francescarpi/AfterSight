mod git;

use std::path::{Path, PathBuf};

use eframe::egui;
use git::FileChange;

fn main() -> eframe::Result {
    let initial_path = std::env::args_os().nth(1).map(PathBuf::from);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("what-ia-did")
            .with_inner_size([1200.0, 800.0]),
        ..Default::default()
    };

    eframe::run_native(
        "what-ia-did",
        options,
        Box::new(move |_cc| Ok(Box::new(App::new(initial_path)))),
    )
}

#[derive(Default)]
struct App {
    /// Root of the opened repository.
    repo: Option<PathBuf>,
    files: Vec<FileChange>,
    selected: Option<usize>,
    diff: String,
    error: Option<String>,
    /// Ask for a folder on the first frame (when no path was given).
    pick_on_start: bool,
}

impl App {
    fn new(initial_path: Option<PathBuf>) -> Self {
        let mut app = App::default();
        match initial_path {
            Some(path) => app.open(&path),
            None => app.pick_on_start = true,
        }
        app
    }

    fn open(&mut self, path: &Path) {
        self.selected = None;
        self.diff.clear();
        self.files.clear();
        match git::repo_root(path) {
            Ok(root) => {
                self.repo = Some(root);
                self.error = None;
                self.refresh();
            }
            Err(e) => {
                self.repo = None;
                self.error = Some(format!("{} no es un repositorio git: {e}", path.display()));
            }
        }
    }

    fn pick_folder(&mut self) {
        if let Some(path) = rfd::FileDialog::new().pick_folder() {
            self.open(&path);
        }
    }

    fn refresh(&mut self) {
        let Some(root) = self.repo.clone() else { return };
        let selected_path = self.selected.map(|i| self.files[i].path.clone());
        match git::changed_files(&root) {
            Ok(files) => {
                self.files = files;
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
        // Keep the same file selected if it is still changed.
        self.selected = selected_path.and_then(|p| self.files.iter().position(|f| f.path == p));
        self.load_diff();
    }

    fn select(&mut self, index: usize) {
        self.selected = Some(index);
        self.load_diff();
    }

    fn load_diff(&mut self) {
        self.diff.clear();
        let (Some(root), Some(i)) = (&self.repo, self.selected) else { return };
        match git::file_diff(root, &self.files[i]) {
            Ok(d) => self.diff = d,
            Err(e) => self.error = Some(e),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.pick_on_start {
            self.pick_on_start = false;
            self.pick_folder();
        }

        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Abrir carpeta…").clicked() {
                    self.pick_folder();
                }
                if ui
                    .add_enabled(self.repo.is_some(), egui::Button::new("Refrescar"))
                    .clicked()
                {
                    self.refresh();
                }
                if let Some(root) = &self.repo {
                    ui.label(root.display().to_string());
                }
            });
            if let Some(err) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, err);
            }
        });

        egui::Panel::left("files")
            .resizable(true)
            .default_size(300.0)
            .show(ui, |ui| {
                ui.heading(format!("Ficheros ({})", self.files.len()));
                ui.separator();
                let mut clicked = None;
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (i, f) in self.files.iter().enumerate() {
                        let text = egui::RichText::new(format!("{}  {}", f.status, f.path))
                            .monospace()
                            .color(status_color(&f.status));
                        if ui.selectable_label(self.selected == Some(i), text).clicked() {
                            clicked = Some(i);
                        }
                    }
                });
                if let Some(i) = clicked {
                    self.select(i);
                }
            });

        egui::CentralPanel::default_margins().show(ui, |ui| {
            if self.repo.is_none() {
                ui.centered_and_justified(|ui| ui.label("Abre una carpeta con un repositorio git."));
                return;
            }
            if self.selected.is_none() {
                let msg = if self.files.is_empty() { "Sin cambios." } else { "Selecciona un fichero." };
                ui.centered_and_justified(|ui| ui.label(msg));
                return;
            }
            egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                for line in self.diff.lines() {
                    ui.label(
                        egui::RichText::new(line)
                            .monospace()
                            .color(line_color(line, ui.visuals())),
                    );
                }
            });
        });
    }
}

fn status_color(status: &str) -> egui::Color32 {
    if status == "??" || status.contains('A') {
        egui::Color32::from_rgb(80, 180, 80)
    } else if status.contains('D') {
        egui::Color32::from_rgb(220, 80, 80)
    } else {
        egui::Color32::from_rgb(220, 170, 60)
    }
}

fn line_color(line: &str, visuals: &egui::Visuals) -> egui::Color32 {
    if line.starts_with("+++") || line.starts_with("---") {
        visuals.strong_text_color()
    } else if line.starts_with('+') {
        egui::Color32::from_rgb(80, 180, 80)
    } else if line.starts_with('-') {
        egui::Color32::from_rgb(220, 80, 80)
    } else if line.starts_with("@@") {
        egui::Color32::from_rgb(90, 150, 220)
    } else {
        visuals.text_color()
    }
}
