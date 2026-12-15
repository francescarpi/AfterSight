//! Fonts: the built-in Inter / Fira Code, plus any font installed on the system.
//!
//! The system fonts are listed on a background thread with `fontdb`, which only reads
//! their metadata; a font's file is read when it is chosen or shown in the settings.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, mpsc};

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

pub const BUILTIN_UI: &str = "Inter";
pub const BUILTIN_CODE: &str = "Fira Code";

static INTER: &[u8] = include_bytes!("../assets/fonts/Inter-Variable.ttf");
static FIRA_CODE: &[u8] = include_bytes!("../assets/fonts/FiraCode-Variable.ttf");

/// Fonts bigger than this are not loaded just to draw their name in a list
/// (some CJK fonts are tens of MB).
const PREVIEW_MAX_BYTES: u64 = 8 * 1024 * 1024;

pub struct Family {
    pub name: String,
    pub monospaced: bool,
}

pub struct Fonts {
    scan: Option<mpsc::Receiver<fontdb::Database>>,
    db: Option<fontdb::Database>,
    /// Installed families, sorted by name (hidden system families left out).
    pub families: Vec<Family>,
    /// Font files read so far, by family (`None`: not found or not loadable).
    data: HashMap<String, Option<Arc<FontData>>>,
    /// Families registered in egui under their own name, to draw them in the lists.
    previews: BTreeSet<String>,
    /// Families asked for this frame that are not registered yet.
    wanted: BTreeSet<String>,
    /// The (interface, code) choice currently installed in egui.
    installed: Option<(Option<String>, Option<String>)>,
}

impl Fonts {
    /// Start listing the system fonts in the background.
    pub fn new(ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("font-scan".into())
            .spawn(move || {
                let mut db = fontdb::Database::new();
                db.load_system_fonts();
                let _ = tx.send(db);
                ctx.request_repaint();
            })
            .expect("spawn font-scan thread");
        Self {
            scan: Some(rx),
            db: None,
            families: Vec::new(),
            data: HashMap::new(),
            previews: BTreeSet::new(),
            wanted: BTreeSet::new(),
            installed: None,
        }
    }

    /// Whether the system fonts have been listed.
    pub fn ready(&self) -> bool {
        self.db.is_some()
    }

    /// Family to draw `name` in its own face, once it has been loaded. The first
    /// call only asks for it (it is loaded at the end of the frame).
    pub fn preview(&mut self, name: &str) -> Option<FontFamily> {
        if name == BUILTIN_UI || name == BUILTIN_CODE || self.previews.contains(name) {
            return Some(FontFamily::Name(name.into()));
        }
        if self.data.get(name).is_some_and(Option::is_none) {
            return None; // tried already: not loadable
        }
        self.wanted.insert(name.to_owned());
        None
    }

    /// Call once per frame, after drawing: picks up the font list when it is ready
    /// and installs the chosen fonts (and any newly wanted previews) in egui.
    pub fn update(&mut self, ctx: &egui::Context, ui_font: Option<&str>, code_font: Option<&str>) {
        if let Some(rx) = &self.scan {
            if let Ok(db) = rx.try_recv() {
                self.families = list_families(&db);
                self.db = Some(db);
                self.scan = None;
                self.installed = None; // a chosen system font may now be found
            }
        }

        let choice = (ui_font.map(str::to_owned), code_font.map(str::to_owned));
        let mut changed = self.installed.as_ref() != Some(&choice);

        let wanted = std::mem::take(&mut self.wanted);
        if self.db.is_some() {
            for name in wanted {
                if self.load(&name, true).is_some() {
                    self.previews.insert(name);
                    changed = true;
                }
            }
        }
        if !changed {
            return;
        }

        let ui = choice.0.as_deref().and_then(|n| self.load(n, false).map(|d| (n.to_owned(), d)));
        let code = choice.1.as_deref().and_then(|n| self.load(n, false).map(|d| (n.to_owned(), d)));
        let previews: Vec<(String, Arc<FontData>)> =
            self.previews.iter().filter_map(|n| self.data.get(n)?.clone().map(|d| (n.clone(), d))).collect();
        ctx.set_fonts(definitions(ui, code, previews));
        // Until the font list arrives a chosen system font cannot be found yet:
        // keep trying instead of remembering the fallback as installed.
        if self.db.is_some() || (choice.0.is_none() && choice.1.is_none()) {
            self.installed = Some(choice);
        }
    }

    /// Read a family's regular face (cached).
    fn load(&mut self, name: &str, preview: bool) -> Option<Arc<FontData>> {
        if name == BUILTIN_UI || name == BUILTIN_CODE {
            return None; // always installed
        }
        if let Some(d) = self.data.get(name) {
            return d.clone();
        }
        let db = self.db.as_ref()?;
        let query = fontdb::Query { families: &[fontdb::Family::Name(name)], ..Default::default() };
        let loaded = db.query(&query).and_then(|id| {
            if preview {
                let path = match &db.face(id)?.source {
                    fontdb::Source::File(p) | fontdb::Source::SharedFile(p, _) => Some(p.clone()),
                    fontdb::Source::Binary(_) => None,
                };
                if path.and_then(|p| std::fs::metadata(p).ok()).is_some_and(|m| m.len() > PREVIEW_MAX_BYTES) {
                    return None;
                }
            }
            db.with_face_data(id, |bytes, index| {
                usable(bytes, index).then(|| {
                    let mut data = FontData::from_owned(bytes.to_vec());
                    data.index = index;
                    Arc::new(data)
                })
            })
            .flatten()
        });
        self.data.insert(name.to_owned(), loaded.clone());
        loaded
    }
}

/// Whether egui can draw this face. Some system fonts are bitmap-only or report 0
/// units per em, which makes egui's glyph scale infinite (it panics).
fn usable(bytes: &[u8], index: u32) -> bool {
    use skrifa::MetadataProvider;
    let Ok(font) = skrifa::FontRef::from_index(bytes, index) else { return false };
    let metrics = font.metrics(skrifa::instance::Size::unscaled(), skrifa::instance::LocationRef::default());
    metrics.units_per_em > 0 && font.outline_glyphs().iter().next().is_some()
}

fn list_families(db: &fontdb::Database) -> Vec<Family> {
    let mut by_name: HashMap<String, bool> = HashMap::new();
    for face in db.faces() {
        let Some((name, _)) = face.families.first() else { continue };
        if name.starts_with('.') || name.is_empty() {
            continue; // hidden system fonts (".SF NS", …)
        }
        *by_name.entry(name.clone()).or_default() |= face.monospaced;
    }
    let mut families: Vec<Family> = by_name
        .into_iter()
        .filter(|(name, _)| name != BUILTIN_UI && name != BUILTIN_CODE)
        .map(|(name, monospaced)| Family { name, monospaced })
        .collect();
    families.sort_by_key(|f| f.name.to_lowercase());
    families
}

/// egui's font setup: the chosen fonts first, the built-in ones behind them (and egui's
/// own as the last fallback for glyphs none of them have).
fn definitions(
    ui: Option<(String, Arc<FontData>)>,
    code: Option<(String, Arc<FontData>)>,
    previews: Vec<(String, Arc<FontData>)>,
) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(BUILTIN_UI.to_owned(), Arc::new(FontData::from_static(INTER)));
    fonts.font_data.insert(BUILTIN_CODE.to_owned(), Arc::new(FontData::from_static(FIRA_CODE)));
    for (family, builtin, chosen) in
        [(FontFamily::Proportional, BUILTIN_UI, &ui), (FontFamily::Monospace, BUILTIN_CODE, &code)]
    {
        let list = fonts.families.entry(family).or_default();
        list.insert(0, builtin.to_owned());
        if let Some((name, _)) = chosen {
            list.insert(0, name.clone());
        }
    }
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (name, data) in ui.into_iter().chain(code).chain(previews) {
        fonts.font_data.insert(name.clone(), data);
        let mut list = vec![name.clone()];
        list.extend(fallback.iter().filter(|f| **f != name).cloned());
        fonts.families.insert(FontFamily::Name(name.into()), list);
    }
    // The built-in fonts can be previewed by name too.
    for builtin in [BUILTIN_UI, BUILTIN_CODE] {
        let mut list = vec![builtin.to_owned()];
        list.extend(fallback.iter().filter(|f| *f != builtin).cloned());
        fonts.families.insert(FontFamily::Name(builtin.into()), list);
    }
    fonts
}
