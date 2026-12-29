//! The Settings page's Presets menu and its boxes. Using a preset puts its values on the page, as
//! if each had been changed by hand: Save keeps them, Undo changes drops them. What the page had
//! is kept as a preset too.

use super::ask_boxes::{ask_box, buttons, small, text_line};
use super::deleting::{delete_buttons, take_away};
use super::*;
use crate::settings_presets as presets;

#[derive(Clone)]
pub(super) enum PresetAsk {
    /// Save the page under the name being typed.
    Save(String),
    Use(Box<Using>),
    Delete(String, PathBuf),
}

#[derive(Clone)]
pub(super) struct Using {
    name: String,
    /// Its file: none for the game's defaults.
    file: Option<PathBuf>,
    plan: presets::Plan,
    /// The groups with a change, and whether each is used.
    groups: Vec<(String, bool)>,
}

impl App {
    fn presets_dir(&self) -> Option<PathBuf> {
        Some(self.home.as_ref()?.root.join(presets::DIR))
    }

    pub(super) fn presets_button(&mut self, ui: &mut egui::Ui) {
        toolbar::drop_button(ui, "Presets", |ui| self.presets_menu(ui)).on_hover_text("Keep these settings under a name, use others, or share them.");
    }

    fn presets_menu(&mut self, ui: &mut egui::Ui) {
        let Some(dir) = self.presets_dir() else { return };
        if toolbar::item(ui, true, "Save as a preset…", "Keeps every setting on this page, with your unsaved changes, under a name.") {
            self.box_error = None;
            self.preset_ask = Some(PresetAsk::Save(String::new()));
        }
        ui.separator();
        ui.label(RichText::new("Use").small().color(theme::p().weak));
        for (name, path) in presets::list(&dir) {
            if toolbar::item(ui, true, &format!("{name}…"), "Shows what it would change first.") {
                match presets::load(&path) {
                    Ok(values) => self.ask_use(name, Some(path), &values),
                    Err(e) => self.message = Some((e, true)),
                }
            }
        }
        if toolbar::item(ui, true, "Default settings…", "The game's own. Shows what it would change first.") {
            let values = presets::defaults(&self.rows);
            self.ask_use("Default settings".into(), None, &values);
        }
        ui.separator();
        if cfg!(windows) && toolbar::item(ui, true, "Add a preset file…", "One that someone sent you.") {
            if let Some(file) = pick_file("Add a settings preset") {
                self.add_preset(&dir, &file);
            }
        }
        if toolbar::item(ui, true, "Open the folder", "Each preset is one small file. Send it to a friend, or put theirs here.") {
            let _ = std::fs::create_dir_all(&dir);
            launch::open_folder(&dir);
        }
    }

    fn ask_use(&mut self, name: String, file: Option<PathBuf>, values: &presets::Values) {
        let plan = presets::plan(values, &self.rows, |key| self.current(key), |row, v| self.row_takes(row, v));
        let mut groups: Vec<(String, bool)> = Vec::new();
        for c in &plan.changes {
            if !groups.iter().any(|(g, _)| *g == c.group) {
                groups.push((c.group.clone(), c.group != presets::THIS_PC));
            }
        }
        // The rows of this PC last: they are the ones to think about.
        groups.sort_by_key(|(g, _)| g == presets::THIS_PC);
        self.box_error = None;
        self.preset_ask = Some(PresetAsk::Use(Box::new(Using { name, file, plan, groups })));
    }

    /// Whether row `row` can be set to `v` here: by the game's menu, or by the lists the page
    /// falls back on where the INI's words are not the menu's (`off` for Off).
    fn row_takes(&self, row: &Row, v: &str) -> bool {
        row.kind.as_ref().is_none_or(|kind| menu_fits(kind, v))
            || row.default.as_deref() == Some(v)
            || self.display_choices(&row.key).is_some_and(|c| c.iter().any(|c| c.stored == v))
            || self.lists.get(row.key.as_str()).is_some_and(|l| l.contains(&v))
    }

    /// A row's value in the page's words.
    fn row_says(&self, key: &str, v: &str) -> String {
        if v.is_empty() {
            return "not set".into();
        }
        if let Some(c) = self.display_choices(key).and_then(|c| c.into_iter().find(|c| c.stored == v)) {
            return c.label;
        }
        let switch = self.rows.iter().find(|r| r.key == key).is_some_and(|r| matches!(r.kind, Some(menu::Kind::Switch)) || (r.kind.is_none() && Kind::of_value(v) == Kind::Switch));
        match v {
            "1" if switch => "On".into(),
            "0" if switch => "Off".into(),
            _ => v.to_string(),
        }
    }

    fn write_preset(&self, name: &str, values: &presets::Values) -> Result<PathBuf, String> {
        let path = self.presets_dir().ok_or("no home folder")?.join(format!("{name}.ini"));
        guard_write(&path, self.game().as_ref()).map_err(|e| e.to_string())?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        write_whole(&path, presets::text(values, version()).as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path)
    }

    /// Copies a preset in, under its own name or the next free one, and asks whether to use it.
    fn add_preset(&mut self, dir: &Path, file: &Path) {
        let values = match presets::load(file) {
            Ok(values) => values,
            Err(e) => return self.message = Some((e, true)),
        };
        let stem = file.file_stem().and_then(|s| s.to_str()).and_then(|s| Self::one_name(s).ok()).unwrap_or_else(|| "Preset".into());
        let mut name = stem.clone();
        for n in 2.. {
            if !dir.join(format!("{name}.ini")).exists() {
                break;
            }
            name = format!("{stem} {n}");
        }
        match self.write_preset(&name, &values) {
            Ok(path) => self.ask_use(name, Some(path), &values),
            Err(e) => self.message = Some((e, true)),
        }
    }

    pub(super) fn preset_box(&mut self, ctx: &egui::Context) {
        match self.preset_ask.clone() {
            Some(PresetAsk::Save(typed)) => self.save_preset_box(ctx, typed),
            Some(PresetAsk::Use(using)) => self.use_preset_box(ctx, using),
            Some(PresetAsk::Delete(name, path)) => self.delete_preset_box(ctx, &name, &path),
            None => {}
        }
    }

    fn save_preset_box(&mut self, ctx: &egui::Context, mut typed: String) {
        let there = self.presets_dir().is_some_and(|d| !typed.trim().is_empty() && d.join(format!("{}.ini", typed.trim())).is_file());
        let mut answer = (false, false);
        let escape = ask_box(ctx, "box-preset-save", "Save as a preset", 420.0, |ui| {
            ui.add(egui::Label::new("Every setting on this page, with the changes you haven't saved yet. Your key bindings aren't part of it.").wrap());
            ui.add_space(6.0);
            let enter = text_line(ui, "box-preset-name", &mut typed, "Its name", f32::INFINITY);
            // Always a line, so the box keeps its height.
            ui.label(small(if there { "There is one by that name. Saving replaces it." } else { " " }));
            self.box_error_line(ui);
            answer = buttons(ui, if there { "Replace" } else { "Save" }, "Cancel");
            answer.0 |= enter;
        });
        if answer.0 {
            let values = presets::of_page(&self.rows, |key| self.current(key));
            match Self::one_name(&typed).and_then(|name| self.write_preset(&name, &values).map(|_| name)) {
                Ok(name) => {
                    self.preset_ask = None;
                    self.message = Some((format!("Saved the preset {name}."), false));
                    return;
                }
                Err(e) => self.box_error = Some(e),
            }
        }
        self.preset_ask = (!answer.1 && !escape).then_some(PresetAsk::Save(typed));
    }

    fn use_preset_box(&mut self, ctx: &egui::Context, mut using: Box<Using>) {
        let used = |using: &Using, group: &str| using.groups.iter().any(|(g, on)| g == group && *on);
        let n = using.plan.changes.iter().filter(|c| used(&using, &c.group)).count();
        let (mut yes, mut no, mut delete) = (false, false, false);
        let title = if using.plan.changes.is_empty() { format!("\"{}\": nothing to change", using.name) } else { format!("Use \"{}\"?", using.name) };
        let labels: HashMap<String, String> = self.tabs.iter().cloned().zip(self.tab_labels.iter().cloned()).collect();
        let escape = ask_box(ctx, "box-preset-use", &title, 600.0, |ui| {
            if using.plan.changes.is_empty() {
                ui.label("Your settings are the same already.");
            }
            ui.horizontal_wrapped(|ui| {
                for (group, on) in &mut using.groups {
                    let count = using.plan.changes.iter().filter(|c| c.group == *group).count();
                    let tip = if group == presets::THIS_PC { "Your screen, graphics card, language and co-op. Best left off for a preset from another PC." } else { "Untick it to keep yours." };
                    ui.checkbox(on, format!("{} ({count})", labels.get(group).unwrap_or(group))).on_hover_text(tip);
                }
            });
            ui.add_space(4.0);
            let shown: Vec<&presets::Change> = using.plan.changes.iter().filter(|c| using.groups.iter().any(|(g, on)| *g == c.group && *on)).collect();
            if !shown.is_empty() {
                egui::ScrollArea::vertical().max_height((fit_to_screen(ctx).y - 380.0).clamp(90.0, 320.0)).auto_shrink([false, true]).show_rows(ui, 18.0, shown.len(), |ui, rows| {
                    for c in &shown[rows] {
                        ui.horizontal(|ui| {
                            ui.set_height(18.0);
                            let half = ui.available_width() * 0.5;
                            mod_cell(ui, half, |ui| ui.add(egui::Label::new(RichText::new(&c.label).small()).truncate()));
                            let (from, to) = (self.row_says(&c.key, &c.from), self.row_says(&c.key, &c.to));
                            ui.add(egui::Label::new(RichText::new(format!("{from}  to  {to}")).small().color(theme::p().weak)).truncate());
                        });
                    }
                });
            }
            if !using.plan.not_here.is_empty() {
                ui.add_space(4.0);
                let what: Vec<String> = using.plan.not_here.iter().map(|(label, value)| format!("{label}: {value}")).collect();
                ui.add(egui::Label::new(RichText::new(format!("Not on this PC, so left as they are: {}.", what.join(", "))).small().color(theme::p().bad)).wrap());
            }
            if using.plan.unknown > 0 {
                ui.label(small(format!("{} of its settings aren't in this version.", using.plan.unknown)));
            }
            if !using.plan.changes.is_empty() {
                ui.add_space(4.0);
                ui.add(egui::Label::new(small(format!("They go on the page, and Save there keeps them. What you have now is kept as \"{}\".", presets::BEFORE))).wrap());
            }
            self.box_error_line(ui);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if using.file.is_some() {
                    delete = ui.add(theme::button(theme::Kind::Regular, "Delete…")).clicked();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    no = ui.add(theme::button(theme::Kind::Regular, if using.plan.changes.is_empty() { "Close" } else { "Cancel" })).clicked();
                    if !using.plan.changes.is_empty() {
                        yes = ui.add_enabled(n > 0, gold_button(&format!("Use {n}"), n > 0)).clicked();
                    }
                });
            });
        });
        if delete {
            self.box_error = None;
            self.preset_ask = using.file.clone().map(|f| PresetAsk::Delete(using.name.clone(), f));
        } else if yes {
            match self.use_preset(&using) {
                Ok(()) => self.preset_ask = None,
                Err(e) => {
                    self.box_error = Some(e);
                    self.preset_ask = Some(PresetAsk::Use(using));
                }
            }
        } else {
            self.preset_ask = (!no && !escape).then_some(PresetAsk::Use(using));
        }
    }

    fn use_preset(&mut self, using: &Using) -> Result<(), String> {
        let before = presets::of_page(&self.rows, |key| self.current(key));
        self.write_preset(presets::BEFORE, &before).map_err(|e| format!("Your settings as they are could not be kept, so nothing was changed: {e}"))?;
        let mut n = 0;
        for c in using.plan.changes.iter().filter(|c| using.groups.iter().any(|(g, on)| *g == c.group && *on)) {
            let default = self.rows.iter().find(|r| r.key == c.key).and_then(|r| r.start_value()).map(str::to_string);
            catalog::take_edit(&mut self.edits, &self.stored, default.as_deref(), &c.key, c.to.clone());
            n += 1;
        }
        let what = if n == 1 { "1 setting".to_string() } else { format!("{n} settings") };
        self.message = Some((format!("{}: {what} changed on the page. Save keeps them.", using.name), false));
        Ok(())
    }

    fn delete_preset_box(&mut self, ctx: &egui::Context, name: &str, path: &Path) {
        let mut answer = (None, false);
        let escape = ask_box(ctx, "box-preset-delete", "Delete this preset?", 460.0, |ui| {
            ui.add(egui::Label::new(format!("{name}. Your settings stay as they are.")).wrap());
            self.box_error_line(ui);
            answer = delete_buttons(ui);
        });
        if let Some(how) = answer.0 {
            match guard_write(path, self.game().as_ref()).map_err(|e| e.to_string()).and_then(|_| take_away(&[path.to_path_buf()], how)) {
                Ok(()) => {
                    self.preset_ask = None;
                    self.message = Some((how.said(&format!("the preset {name}")), false));
                }
                Err(e) => self.box_error = Some(e),
            }
        } else if answer.1 || escape {
            self.preset_ask = None;
        }
    }
}
