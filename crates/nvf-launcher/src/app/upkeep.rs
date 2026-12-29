//! Two jobs of the Mods page that look after what is around the mods: clearing the game's shader
//! cache, which is offered after a crash inside the graphics driver, and making a mod from files
//! that something left in the game's `Data` folder (`crate::new_files`).

use super::ask_boxes::{ask_box, buttons, small, text_line};
use super::*;
use crate::new_files;

/// The settings file's key for the last crash that the cache was offered for.
const OFFERED_FOR: &str = "ShadersOfferedFor";

/// Shaders the game made, kept so that it need not make them again.
fn shader_dir(home: &EngineHome) -> PathBuf {
    home.cache().join("pipelines")
}

#[derive(Default)]
pub(super) struct Upkeep {
    /// The box is open; the module a crash was in, when that is why.
    shaders: Option<Option<String>>,
    /// Files new in Data, since when, and the name of the mod to be.
    found: Option<(Vec<String>, String, String)>,
    copying: Option<Receiver<Result<(), String>>>,
}

impl Upkeep {
    pub(super) fn asks(&self) -> bool {
        self.shaders.is_some() || self.found.is_some()
    }
}

impl App {
    pub(super) fn shaders_button(&mut self, ui: &mut egui::Ui) {
        let running = self.running();
        let tip = "Throws away the shaders the game keeps, so it makes them again. Try it after a graphics driver crash, or when something is drawn wrong.";
        let button = ui.add_enabled(!running, theme::button(theme::Kind::Regular, RichText::new("Clear shader cache").small()));
        if button.on_hover_text(tip).on_disabled_hover_text("The game is running.").clicked() {
            self.upkeep.shaders = Some(None);
        }
    }

    /// Offers to clear the cache when the newest crash was inside the graphics driver. Once a crash.
    pub(super) fn offer_shaders(&mut self) {
        let Some(home) = &self.home else { return };
        let Ok(read) = std::fs::read_dir(home.logs()) else { return };
        let names = read.flatten().filter_map(|e| e.file_name().into_string().ok());
        let Some(newest) = names.filter(|n| n.starts_with("crash-") && n.ends_with(".dmp")).max() else { return };
        if ini_get(&self.ini_text, LAUNCHER, OFFERED_FOR).as_deref() == Some(newest.as_str()) {
            return;
        }
        let at = home.logs().join(&newest);
        // A cache made after the crash is not the one it was in.
        let made = |p: &Path| std::fs::metadata(p).ok()?.created().ok();
        let since = made(&shader_dir(home)).zip(made(&at)).is_some_and(|(cache, crash)| cache > crash);
        let module = std::fs::read(&at).ok().and_then(|bytes| crate::minidump::module_of_crash(&bytes));
        if let Some(module) = module.filter(|m| !since && crate::minidump::is_graphics_driver(m)) {
            self.upkeep.shaders = Some(Some(module));
        }
        self.set_launcher_key(OFFERED_FOR, &newest);
    }

    /// The list of what is in Data, when there is none yet: off the page's thread.
    pub(super) fn note_data_files(&self) {
        let (Some(home), Some(game)) = (&self.home, self.game()) else { return };
        let path = home.root.join(new_files::FILE);
        if path.exists() || guard_write(&path, Some(&game)).is_err() {
            return;
        }
        std::thread::spawn(move || {
            let _ = std::fs::write(path, new_files::text(&backup_stamp(), &new_files::list(&game.data)));
        });
    }

    fn keep_data_files(&self) -> Result<(), String> {
        let (Some(home), Some(game)) = (&self.home, self.game()) else { return Ok(()) };
        let path = home.root.join(new_files::FILE);
        guard_write(&path, Some(&game)).map_err(|e| e.to_string())?;
        std::fs::write(&path, new_files::text(&backup_stamp(), &new_files::list(&game.data))).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub(super) fn find_new_files(&mut self) {
        let (Some(home), Some(game)) = (self.home.clone(), self.game()) else { return };
        let known = std::fs::read_to_string(home.root.join(new_files::FILE)).ok().and_then(|t| new_files::read(&t));
        let Some((stamp, was)) = known else {
            self.message = Some(match self.keep_data_files() {
                Ok(()) => ("The launcher now knows what is in Data. What comes in after this can be found here.".into(), false),
                Err(e) => (e, true),
            });
            return;
        };
        let since = log_tab::local_time(&stamp);
        let found = new_files::since(&was, &new_files::list(&game.data));
        if found.is_empty() {
            self.message = Some((format!("Nothing new in the game's Data folder since {since}."), false));
            return;
        }
        self.box_error = None;
        self.upkeep.found = Some((found, since, self.free_mod_name(&home, "New files")));
    }

    pub(super) fn upkeep_box(&mut self, ctx: &egui::Context) {
        if self.upkeep.shaders.is_some() {
            self.shaders_box(ctx);
        } else {
            self.found_box(ctx);
        }
    }

    fn shaders_box(&mut self, ctx: &egui::Context) {
        let crash = self.upkeep.shaders.clone().flatten();
        let mut answer = (false, false);
        let escape = ask_box(ctx, "box-shaders", "Clear the shader cache?", 460.0, |ui| {
            if let Some(module) = &crash {
                ui.add(egui::Label::new(format!("The last crash was inside your graphics driver ({module}). Clearing the shaders the game keeps may stop it from happening again.")).wrap());
                ui.add_space(4.0);
            }
            ui.add(egui::Label::new("The game makes its shaders again as you play. The next start is slower, and it may stutter for the first few minutes.").wrap());
            ui.add_space(4.0);
            ui.add(egui::Label::new(small("Your saves, mods and settings aren't touched. Your graphics driver keeps a cache of its own, which stays.")).wrap());
            self.box_error_line(ui);
            answer = buttons(ui, "Clear", if crash.is_some() { "Not now" } else { "Cancel" });
        });
        if answer.0 {
            match self.clear_shaders() {
                Ok(size) => {
                    self.box_error = None;
                    self.upkeep.shaders = None;
                    self.message = Some((if size > 0 { format!("Shader cache cleared: {}.", byte_size(size)) } else { "The shader cache is empty already.".into() }, false));
                }
                Err(e) => self.box_error = Some(e),
            }
        } else if answer.1 || escape {
            self.upkeep.shaders = None;
        }
    }

    /// The cache's files go: the game makes them again. Their size.
    fn clear_shaders(&mut self) -> Result<u64, String> {
        if self.running() {
            return Err("The game is running: close it first.".into());
        }
        let Some(home) = &self.home else { return Ok(0) };
        let dir = shader_dir(home);
        guard_write(&dir, self.game().as_ref()).map_err(|e| e.to_string())?;
        let mut size = 0;
        // Only the files in it, none of a folder's or a link's.
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|t| t.is_file()) {
                size += entry.metadata().map_or(0, |m| m.len());
                std::fs::remove_file(entry.path()).map_err(|e| format!("{}: {e}", entry.path().display()))?;
            }
        }
        self.log_mod("cleared the shader cache");
        Ok(size)
    }

    fn found_box(&mut self, ctx: &egui::Context) {
        let ended = self.upkeep.copying.as_ref().and_then(|rx| match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Ok(done) => Some(done),
            Err(_) => Some(Err("The copy stopped unexpectedly.".into())),
        });
        if let Some(done) = ended {
            self.upkeep.copying = None;
            match done.and_then(|()| self.keep_data_files()) {
                Ok(()) => return self.after_found(),
                Err(e) => self.box_error = Some(e),
            }
        }
        let Some((files, since, mut name)) = self.upkeep.found.take() else { return };
        let busy = self.upkeep.copying.is_some();
        let (mut yes, mut no, mut never) = (false, false, false);
        let title = if files.len() == 1 { "Make a mod from 1 new file?".to_string() } else { format!("Make a mod from {} new files?", files.len()) };
        let escape = ask_box(ctx, "box-new-files", &title, 520.0, |ui| {
            ui.add(egui::Label::new(format!("Something put these in the game's Data folder since {since}, such as a tool or a mod's own installer. As a mod they get a place in your list.")).wrap());
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(220.0).auto_shrink([false, true]).show_rows(ui, ui.text_style_height(&egui::TextStyle::Small), files.len(), |ui, rows| {
                for line in &files[rows] {
                    ui.add(egui::Label::new(small(line)).truncate()).on_hover_text(line);
                }
            });
            ui.add_space(6.0);
            yes = text_line(ui, "box-new-files-name", &mut name, "The mod's name", f32::INFINITY);
            ui.add_space(4.0);
            ui.add(egui::Label::new(small("The files are copied. The ones in Data stay, because the launcher never changes the game's folder, and the game still reads them there when the mod is off.")).wrap());
            self.box_error_line(ui);
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                no = ui.add_enabled(!busy, theme::button(theme::Kind::Regular, "Cancel")).clicked();
                yes |= ui.add_enabled(!busy, gold_button(if busy { "Copying…" } else { "Make the mod" }, !busy)).clicked();
                never = ui.add_enabled(!busy, theme::button(theme::Kind::Regular, "Don't show these again")).on_hover_text("They stay where they are. Only what comes in after this is shown next time.").clicked();
            });
        });
        if busy {
            self.upkeep.found = Some((files, since, name));
        } else if yes {
            self.box_error = self.copy_found(&files, &mut name, ctx).err();
            self.upkeep.found = Some((files, since, name));
        } else if never {
            match self.keep_data_files() {
                Ok(()) => self.message = Some(("They won't be shown again.".into(), false)),
                Err(e) => {
                    self.box_error = Some(e);
                    self.upkeep.found = Some((files, since, name));
                }
            }
        } else if !(no || escape) {
            self.upkeep.found = Some((files, since, name));
        }
    }

    fn copy_found(&mut self, files: &[String], name: &mut String, ctx: &egui::Context) -> Result<(), String> {
        let (Some(home), Some(game)) = (self.home.clone(), self.game()) else { return Ok(()) };
        *name = Self::one_name(name)?;
        if plugins::not_a_mod_folder(name) {
            return Err("A mod cannot have that name: it is one of the game's own folders.".into());
        }
        let dest = home.mods().join(name.as_str());
        if dest.exists() || self.mod_rows.iter().any(|r| r.name.eq_ignore_ascii_case(name)) {
            return Err(format!("{name} is there already."));
        }
        guard_write(&dest, Some(&game)).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(home.mods()).map_err(|e| e.to_string())?;
        let (tx, rx) = channel();
        let (files, ctx) = (files.to_vec(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(new_files::copy(&game.data, &dest, &files));
            ctx.request_repaint();
        });
        self.upkeep.copying = Some(rx);
        Ok(())
    }

    fn after_found(&mut self) {
        let Some((files, _, name)) = self.upkeep.found.take() else { return };
        self.mod_rows.push(ModRow::module(name.clone(), true));
        self.adopt_new_plugins();
        self.log_mod(&format!("made {name} from {} new files in Data", files.len()));
        self.message = Some((format!("Made {name}, at the bottom of the list. It is on."), false));
    }
}
