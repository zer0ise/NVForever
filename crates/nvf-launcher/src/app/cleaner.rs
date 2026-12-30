//! The Saves tab's Save Cleaner: a box that looks through a save, says what could go, and makes a
//! cleaned copy (`crate::save_cleaner`). Reading and writing run on a thread.

use super::ask_boxes::{ask_box, small};
use super::*;
use crate::save_cleaner::{self, Cleaned, Found, Want};

type Read = Result<Found, String>;

pub(super) struct Cleaner {
    path: PathBuf,
    looking: Option<Receiver<Read>>,
    /// Shared with the thread that cleans.
    found: Option<Arc<Found>>,
    want: Want,
    /// The warning about scripts is on the screen.
    warned: bool,
    cleaning: Option<Receiver<Result<Cleaned, String>>>,
}

/// A save's file name, as the game's own list shows it.
pub(super) fn stem(path: &Path) -> String {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("save").to_string()
}

impl App {
    pub(super) fn open_cleaner(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.box_error = None;
        let now: Vec<(String, Option<PathBuf>)> = self.mods.iter().flat_map(|l| &l.entries).filter(|e| e.active).map(|e| (e.name.clone(), self.plugin_file(&e.name))).collect();
        let (tx, rx) = channel();
        let (theirs, c) = (path.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(save_cleaner::look(&theirs, &now));
            c.request_repaint();
        });
        self.cleaner = Some(Cleaner { path, looking: Some(rx), found: None, want: Want { copies: true, old: true, ..Want::default() }, warned: false, cleaning: None });
    }

    fn poll_cleaner(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let Some(c) = &mut self.cleaner else { return };
        const STOPPED: &str = "It stopped unexpectedly. Your save is as it was.";
        let looked = c.looking.as_ref().and_then(|rx| match rx.try_recv() {
            Err(TryRecvError::Empty) => None,
            other => Some(other.unwrap_or_else(|_| Err(STOPPED.into()))),
        });
        if let Some(found) = looked {
            c.looking = None;
            match found {
                Ok(found) => {
                    c.want.copies = found.copies > 0;
                    c.want.old = found.old_count() > 0;
                    c.found = Some(Arc::new(found));
                }
                Err(e) => self.box_error = Some(e),
            }
        }
        let cleaned = c.cleaning.as_ref().and_then(|rx| match rx.try_recv() {
            Err(TryRecvError::Empty) => None,
            other => Some(other.unwrap_or_else(|_| Err(STOPPED.into()))),
        });
        match cleaned {
            Some(Ok(done)) => {
                let (from, dir) = (stem(&c.path), c.path.parent().map(Path::to_path_buf).unwrap_or_default());
                self.cleaner = None;
                self.log_mod(&format!("cleaned the save {from} into {}: {} to {}", done.name, byte_size(done.before), byte_size(done.after)));
                self.message = Some((format!("Made {}: {}, down from {}. Continue now loads it. {from} hasn't changed.", done.name, byte_size(done.after), byte_size(done.before)), false));
                self.find_newest_save();
                // The one to play next.
                let new = dir.join(format!("{}.{}", done.name, fnv_save::EXTENSION));
                if let Some(save) = self.saves.iter().find(|s| s.path == new) {
                    self.newest = Some(save.clone());
                }
            }
            Some(Err(e)) => {
                c.cleaning = None;
                self.box_error = Some(e);
            }
            None => {}
        }
    }

    pub(super) fn cleaner_box(&mut self, ctx: &egui::Context) {
        self.poll_cleaner();
        let Some(mut c) = self.cleaner.take() else { return };
        if c.warned {
            self.scripts_warning(ctx, c);
            return;
        }
        let busy = c.cleaning.is_some();
        let mut other = None;
        let (mut yes, mut no) = (false, false);
        let escape = ask_box(ctx, "box-cleaner", "Save Cleaner", 560.0, |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                egui::ComboBox::from_id_salt("cleaner-save").width(ui.available_width() - 8.0).selected_text(stem(&c.path)).show_ui(ui, |ui| {
                    for save in &self.saves {
                        if ui.add(theme::selectable(theme::Kind::Regular, save.path == c.path, format!("{} · {}", stem(&save.path), save.detail))).clicked() {
                            other = Some(save.path.clone());
                        }
                    }
                });
            });
            ui.add_space(8.0);
            if let Some(found) = &c.found {
                ui.add_enabled_ui(!busy, |ui| Self::cleaner_choices(ui, found, &mut c.want));
            } else if c.looking.is_some() {
                ui.label("Looking through the save…");
            }
            self.box_error_line(ui);
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                no = ui.add_enabled(!busy, theme::button(theme::Kind::Regular, if c.found.is_some() { "Cancel" } else { "Close" })).clicked();
                let any = c.found.is_some() && (c.want.copies || c.want.old || !c.want.scripts.is_empty());
                if c.found.is_some() {
                    yes = ui.add_enabled(any && !busy, gold_button(if busy { "Cleaning…" } else { "Make a cleaned copy" }, any && !busy)).clicked();
                }
            });
        });
        if let Some(path) = other {
            self.open_cleaner(path, ctx);
        } else if yes && !c.want.scripts.is_empty() {
            self.box_error = None;
            c.warned = true;
            self.cleaner = Some(c);
        } else if yes {
            self.start_clean(c, ctx);
        } else if !(no || escape && !busy) {
            self.cleaner = Some(c);
        }
    }

    fn cleaner_choices(ui: &mut egui::Ui, found: &Found, want: &mut Want) {
        let line = |ui: &mut egui::Ui, on: &mut bool, can: bool, text: String, why: &str| {
            ui.add_enabled(can, egui::Checkbox::new(on, text));
            ui.indent(why, |ui| ui.add(egui::Label::new(small(why)).wrap()));
            ui.add_space(6.0);
        };
        let copies = if found.copies == 0 { "Unused script copies: none".to_string() } else { format!("Unused script copies: {} ({})", found.copies, byte_size(found.copies_size)) };
        line(ui, &mut want.copies, found.copies > 0, copies, "The game saves another copy of some mods' scripts each time you load, and never uses the old ones again. Safe to remove.");
        let n = found.old_count();
        let old = if n == 0 { "Old references: none".to_string() } else { format!("Old references: {n}") };
        line(ui, &mut want.old, n > 0, old, "Things that a mod you still have used to add, but doesn't any more.");
        if n > 0 {
            let from: Vec<String> = found.old.iter().map(|(name, n)| format!("{name} ({n})")).collect();
            ui.indent("old-from", |ui| ui.add(egui::Label::new(small(format!("From {}.", from.join(", ")))).wrap()));
            ui.add_space(6.0);
        }
        if !found.gone.is_empty() {
            let names = found.gone.join(", ");
            ui.add(egui::Label::new(small(format!("Plugins that are off or gone: {names}. The game removes what they left when you load this save, so there's nothing to do here."))).wrap());
            ui.add_space(6.0);
        }
        egui::CollapsingHeader::new("Remove a mod's scripts").id_salt("cleaner-scripts").show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new("Can break a mod you still use. Only for one that's stuck, or that you're about to remove.").small().color(theme::p().bad)).wrap());
            if found.scripts.is_empty() {
                ui.label(small("No mod has any in this save."));
            }
            egui::ScrollArea::vertical().max_height(170.0).auto_shrink([false, true]).show(ui, |ui| {
                for (name, n) in &found.scripts {
                    let mut on = want.scripts.contains(name);
                    if ui.checkbox(&mut on, RichText::new(format!("{name} ({n})")).small()).changed() {
                        if on {
                            want.scripts.insert(name.clone());
                        } else {
                            want.scripts.remove(name);
                        }
                    }
                }
            });
        });
        ui.add_space(8.0);
        let left = found.size.saturating_sub(if want.copies { found.copies_size } else { 0 });
        ui.add(egui::Label::new(format!("{} now, about {} after. Your save isn't changed: the cleaned one is a new save beside it.", byte_size(found.size), byte_size(left))).wrap());
    }

    /// Before scripts go: what that does, by name.
    fn scripts_warning(&mut self, ctx: &egui::Context, mut c: Cleaner) {
        let (mut yes, mut no) = (false, false);
        let names: Vec<&str> = c.want.scripts.iter().map(String::as_str).collect();
        let title = if names.len() == 1 { "Remove this mod's scripts?".to_string() } else { format!("Remove the scripts of {} mods?", names.len()) };
        let escape = ask_box(ctx, "box-cleaner-scripts", &title, 480.0, |ui| {
            ui.add(egui::Label::new(RichText::new(names.join(", ")).strong()).wrap());
            ui.add_space(6.0);
            ui.add(egui::Label::new("Their scripts forget everything and start again. Quests, companions, menus and settings from these mods can break, get stuck or start over. If the mod is still on, its scripts come back with their starting values.").wrap());
            ui.add_space(6.0);
            ui.add(egui::Label::new("Your save isn't changed, so go back to it if something is wrong. Play the copy for a while before you delete the old one.").wrap());
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                no = ui.add(theme::button(theme::Kind::Regular, "Go back")).clicked();
                yes = ui.add(gold_button("Remove them", true)).clicked();
            });
        });
        if yes {
            c.warned = false;
            self.start_clean(c, ctx);
        } else {
            c.warned = !(no || escape);
            self.cleaner = Some(c);
        }
    }

    fn start_clean(&mut self, mut c: Cleaner, ctx: &egui::Context) {
        self.box_error = None;
        let ready = guard_write(&c.path, self.game().as_ref()).map_err(|e| e.to_string());
        match (ready, &c.found) {
            (Ok(_), Some(found)) => {
                let (tx, rx) = channel();
                let (path, found, want, repaint) = (c.path.clone(), found.clone(), c.want.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(save_cleaner::clean(&path, &found, &want));
                    repaint.request_repaint();
                });
                c.cleaning = Some(rx);
            }
            (Err(e), _) => self.box_error = Some(e),
            _ => {}
        }
        self.cleaner = Some(c);
    }
}
