//! The Mods page's small questions, each in a box over the page: rename, remove, note, tags, a
//! separator's colour, which folder of an archive to install, files another mod already has, and
//! how far an install is. The page behind waits, so nothing moves under the question.

use super::deleting::delete_buttons;
use super::*;

/// A box over the page with `title` as its heading. True when Escape was pressed.
pub(super) fn ask_box(ctx: &egui::Context, id: &'static str, title: &str, width: f32, add: impl FnOnce(&mut egui::Ui)) -> bool {
    egui::Modal::new(egui::Id::unique(id)).frame(Frame::window(&ctx.global_style()).inner_margin(Margin::symmetric(20, 16))).show(ctx, |ui| {
        ui.set_width(width.min(fit_to_screen(ctx).x - 40.0));
        ui.add(egui::Label::new(RichText::new(title).font(crate::fonts::title(17.0)).color(theme::p().accent_text)).wrap());
        ui.add_space(8.0);
        add(ui);
    });
    ctx.input(|i| i.key_pressed(egui::Key::Escape))
}

pub(super) fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).small().color(theme::p().weak)
}

/// The box's two buttons at the bottom right: `yes` first from the left, then `no`.
pub(super) fn buttons(ui: &mut egui::Ui, yes: &str, no: &str) -> (bool, bool) {
    ui.add_space(12.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let no = ui.add(theme::button(theme::Kind::Regular, no)).clicked();
        (ui.add(gold_button(yes, true)).clicked(), no)
    })
    .inner
}

impl App {
    /// Draws the open question, one at a time, or the running install.
    pub(super) fn ask_boxes(&mut self, ctx: &egui::Context) {
        self.poll_xedit(ctx);
        if self.install_job.is_some() {
            self.install_box(ctx);
        } else if self.root_ask.is_some() {
            self.root_box(ctx);
        } else if !self.install_warn.is_empty() {
            self.install_warn_box(ctx);
        } else if self.mod_recycle.is_some() {
            self.recycle_box(ctx);
        } else if self.mod_rename.is_some() {
            self.rename_box(ctx);
        } else if self.tags_for.is_some() {
            self.tags_box(ctx);
        } else if self.mod_note_for.is_some() {
            self.note_box(ctx);
        } else if self.sep_colour_for.is_some() {
            self.colour_box(ctx);
        } else if self.grouping.asks() {
            self.group_box(ctx);
        } else if self.list_ask.is_some() {
            self.list_box(ctx);
        } else if self.profile_delete_ask {
            self.profile_box(ctx);
        } else if self.library_remove.is_some() {
            self.download_box(ctx);
        } else if self.downloads_ask {
            self.downloads_box(ctx);
        } else if self.cleaner.is_some() {
            self.cleaner_box(ctx);
        } else if self.save_ask.is_some() {
            self.save_box(ctx);
        } else if self.nexus.asks() {
            self.nexus_box(ctx);
        } else if self.flag_box.is_some() {
            self.flag_box(ctx);
        } else if self.config.asks() {
            self.config_box(ctx);
        } else if self.xpatching.asks() {
            self.xpatch_box(ctx);
        } else if self.sorting.asks() {
            self.sort_box(ctx);
        } else if self.xediting.asks() {
            self.xedit_box(ctx);
        } else if self.xfixing.asks() {
            self.xfix_box(ctx);
        } else if self.upkeep.asks() {
            self.upkeep_box(ctx);
        } else {
            self.box_error = None;
        }
    }

    /// Runs a box's button. What it says went wrong stays in the box, where the player looks;
    /// true when it worked.
    fn box_act(&mut self, act: impl FnOnce(&mut Self)) -> bool {
        self.message = None;
        act(self);
        self.box_error = match &self.message {
            Some((said, true)) => Some(said.clone()),
            _ => None,
        };
        self.box_error.is_none()
    }

    /// Says that the game is open, for a box whose button waits until it is closed. True while it is.
    pub(super) fn wait_for_game(&mut self, ui: &mut egui::Ui) -> bool {
        let open = self.running();
        if open {
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new("The game is open. Close it and you can save here. Nothing is lost while you do.").color(theme::p().caution())).wrap());
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
        open
    }

    pub(super) fn box_error_line(&self, ui: &mut egui::Ui) {
        if let Some(error) = &self.box_error {
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new(error).small().color(theme::p().bad)).wrap());
        }
    }

    /// How far a running install is, with Stop. It can be moved, and the other pages still work.
    fn install_box(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.install_job else { return };
        let p = &job.progress;
        let stopping = p.stop.load(Ordering::Relaxed);
        let phase = p.phase.load(Ordering::Relaxed);
        let doing = match phase {
            _ if stopping => "Stopping…",
            crate::fomod::PHASE_INNER => "Unpacking the archive inside",
            crate::fomod::PHASE_COPY => "Copying into the mods folder",
            _ => "Unpacking",
        };
        let done = p.done.load(Ordering::Relaxed);
        let total = p.total.load(Ordering::Relaxed);
        let file = if phase == crate::fomod::PHASE_COPY { p.file.lock().map(|f| f.clone()).unwrap_or_default() } else { String::new() };
        let mut stop = false;
        egui::Window::new("Installing")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .constrain(true)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.viewport_rect().center())
            .show(ctx, |ui| {
                ui.set_width(460.0_f32.min(fit_to_screen(ctx).x - 40.0));
                ui.label(RichText::new("Installing").font(crate::fonts::title(17.0)).color(theme::p().accent_text));
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new(&job.label).strong()).truncate());
                ui.label(small(doing));
                ui.add_space(4.0);
                let bar = if total > 0 {
                    let fraction = (done.min(total) as f64 / total as f64) as f32;
                    egui::ProgressBar::new(fraction).text(format!("{} of {}", byte_size(done.min(total)), byte_size(total)))
                } else if done > 0 {
                    egui::ProgressBar::new(0.0).animate(true).text(format!("{} so far", byte_size(done)))
                } else {
                    egui::ProgressBar::new(0.0).animate(true)
                };
                ui.add(bar.desired_width(ui.available_width()));
                // Always a line, so the box keeps its height when the copy starts.
                ui.add(egui::Label::new(small(if file.is_empty() { " " } else { &file })).truncate());
                ui.add_space(4.0);
                // In a row of its own height: a window has no height to fill yet.
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add_enabled(!stopping, theme::button(theme::Kind::Regular, "Stop")).on_hover_text("Ends the install. What it copied so far is removed, and a mod it was replacing is put back.").clicked() {
                            stop = true;
                        }
                    });
                });
            });
        if stop {
            p.stop.store(true, Ordering::Relaxed);
        }
    }

    /// An archive with more than one folder that could be the mod. Escape does nothing: the
    /// archive is already unpacked.
    fn root_box(&mut self, ctx: &egui::Context) {
        let Some(ask) = &self.root_ask else { return };
        let name = ask.name.clone();
        let labels: Vec<String> = ask.roots.iter().map(|p| p.file_name().and_then(|n| n.to_str()).unwrap_or("folder").to_string()).collect();
        let mut pick = None;
        let mut cancel = false;
        ask_box(ctx, "box-root", "Which folder is the mod?", 460.0, |ui| {
            ui.label(small(format!("{name} holds more than one. Pick the one with the plugin, the meshes or the textures.")));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for (i, label) in labels.iter().enumerate() {
                    if ui.add(theme::button(theme::Kind::Regular, label)).clicked() {
                        pick = Some(i);
                    }
                }
            });
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| cancel = ui.add(theme::button(theme::Kind::Regular, "Cancel install")).clicked());
        });
        if let Some(i) = pick {
            self.pick_root(i);
        } else if cancel {
            self.cancel_root();
        }
    }

    /// Files of the mod being installed that a mod that is on has too. Escape does nothing: the
    /// archive is already unpacked.
    fn install_warn_box(&mut self, ctx: &egui::Context) {
        let n = self.install_warn.len();
        let title = if n == 1 { "Another mod has one of these files".to_string() } else { format!("Other mods have {n} of these files") };
        let mut answer = (false, false);
        ask_box(ctx, "box-clash", &title, 520.0, |ui| {
            ui.label(small("Nothing is overwritten: whichever mod is lower in the list wins. That is normal for a patch or a replacer."));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(220.0).auto_shrink([false, true]).show_rows(ui, ui.text_style_height(&egui::TextStyle::Small), n, |ui, rows| {
                for line in &self.install_warn[rows] {
                    ui.add(egui::Label::new(small(line)).truncate()).on_hover_text(line);
                }
            });
            answer = buttons(ui, "Install", "Cancel install");
        });
        if answer.0 {
            self.confirm_held();
        } else if answer.1 {
            self.clear_held();
            self.message = Some(("Install cancelled. Nothing was copied.".into(), false));
        }
    }

    fn recycle_box(&mut self, ctx: &egui::Context) {
        let Some(index) = self.mod_recycle else { return };
        let Some(name) = self.mod_rows.get(index).map(|r| r.name.clone()) else {
            self.mod_recycle = None;
            return;
        };
        let many = self.mod_selected.len() > 1 && self.mod_selected.contains(&name);
        let gone = self.mod_missing.contains(&name.to_ascii_lowercase());
        let separator = self.mod_rows[index].separator;
        // Whether there are files to go, and so a choice of how.
        let files = many || !(separator || gone);
        let (title, what) = if many {
            (format!("Delete {} mods?", self.mod_selected.len()), "Their folders are deleted, with everything in them.".to_string())
        } else if separator {
            ("Remove this separator?".to_string(), format!("{name}. The mods under it stay."))
        } else if gone {
            ("Remove from the list?".to_string(), format!("{name}. Its folder is already gone."))
        } else {
            ("Delete this mod?".to_string(), format!("{name}. Its folder is deleted, with everything in it."))
        };
        let mut answer = (None, false);
        let escape = ask_box(ctx, "box-remove", &title, 420.0, |ui| {
            ui.add(egui::Label::new(what).wrap());
            self.box_error_line(ui);
            answer = if files {
                delete_buttons(ui)
            } else {
                let (yes, no) = buttons(ui, "Remove", "Cancel");
                (yes.then_some(How::Bin), no)
            };
        });
        if let Some(how) = answer.0 {
            self.box_act(|app| if many { app.remove_selected_mods(how) } else { app.recycle_mod_at(index, how) });
        } else if answer.1 || escape {
            self.mod_recycle = None;
        }
    }

    /// The Profile tab's Delete.
    fn profile_box(&mut self, ctx: &egui::Context) {
        let name = self.profile_pick.clone().unwrap_or_default();
        let mut answer = (None, false);
        let escape = ask_box(ctx, "box-profile", "Delete this profile?", 460.0, |ui| {
            ui.add(egui::Label::new(format!("{name}. Its mod list and load order are deleted. The mods stay.")).wrap());
            self.box_error_line(ui);
            answer = delete_buttons(ui);
        });
        if let Some(how) = answer.0 {
            // What went wrong keeps the box open.
            let done = self.box_act(|app| app.delete_picked_profile(how));
            self.profile_delete_ask = !done;
        } else if answer.1 || escape {
            self.profile_delete_ask = false;
        }
    }

    /// The Downloads tab's Remove.
    fn download_box(&mut self, ctx: &egui::Context) {
        let Some(name) = self.library_remove.clone() else { return };
        let Some(dir) = self.home.as_ref().map(|h| h.root.join(DOWNLOADS)) else { return };
        let mut answer = (None, false);
        let escape = ask_box(ctx, "box-download", "Delete this archive?", 460.0, |ui| {
            ui.add(egui::Label::new(format!("{name}. Mods made from it stay.")).wrap());
            self.box_error_line(ui);
            answer = delete_buttons(ui);
        });
        if let Some(how) = answer.0 {
            if self.box_act(|app| app.remove_download(&dir, &name, how)) {
                self.library_remove = None;
            }
        } else if answer.1 || escape {
            self.library_remove = None;
        }
    }

    /// The Downloads tab's Delete all.
    fn downloads_box(&mut self, ctx: &egui::Context) {
        let files = self.downloads_list.clone().unwrap_or_default();
        let size: u64 = files.iter().map(|(_, size)| size).sum();
        let title = if files.len() == 1 { "Delete the archive?".to_string() } else { format!("Delete all {} archives?", files.len()) };
        let mut answer = (None, false);
        let escape = ask_box(ctx, "box-downloads", &title, 460.0, |ui| {
            ui.add(egui::Label::new(format!("{} in all. Mods made from them stay. In {BIN} they keep taking up space until you empty it.", byte_size(size))).wrap());
            answer = delete_buttons(ui);
        });
        if let Some(how) = answer.0 {
            self.remove_downloads(how);
        }
        if answer.0.is_some() || answer.1 || escape {
            self.downloads_ask = false;
        }
    }

    /// The Saves tab's Delete and Restore backup.
    fn save_box(&mut self, ctx: &egui::Context) {
        let Some((path, restore)) = self.save_ask.clone() else { return };
        let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("save").to_string();
        let (title, what, yes) = if restore {
            ("Restore this save's backup?", format!("{name}. Your backup takes its place, and the save as it is now goes to {BIN}."), "Restore")
        } else {
            ("Delete this save?", format!("{name}. Its backups are deleted too."), "")
        };
        let mut answer = (None, false);
        let escape = ask_box(ctx, "box-save", title, 460.0, |ui| {
            ui.add(egui::Label::new(what).wrap());
            self.box_error_line(ui);
            answer = if restore {
                let (yes, no) = buttons(ui, yes, "Cancel");
                (yes.then_some(How::Bin), no)
            } else {
                delete_buttons(ui)
            };
        });
        if let Some(how) = answer.0 {
            if self.box_act(|app| if restore { app.restore_save(&path) } else { app.delete_save(&path, how) }) {
                self.save_ask = None;
            }
        } else if answer.1 || escape {
            self.save_ask = None;
        }
    }

    /// What of a mod just installed will not work here. Nothing to decide: it is in and on.
    fn flag_box(&mut self, ctx: &egui::Context) {
        let Some(name) = self.flag_box.clone() else { return };
        let Some(flag) = self.mod_flags.get(&name) else {
            self.flag_box = None;
            return;
        };
        let mut ok = false;
        let escape = ask_box(ctx, "box-flag", &format!("Installed: {}", flag.label()), 460.0, |ui| {
            ui.add(egui::Label::new(RichText::new(&name).strong()).wrap());
            ui.add_space(4.0);
            ui.add(egui::Label::new(&flag.why).wrap());
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ok = ui.add(gold_button("OK", true)).clicked());
        });
        if ok || escape {
            self.flag_box = None;
        }
    }

    /// The toolbar's questions.
    fn list_box(&mut self, ctx: &egui::Context) {
        use super::toolbar::ListAsk;
        let Some(ask) = self.list_ask.clone() else { return };
        let n = self.mod_rows.iter().filter(|r| !r.separator).count();
        let (title, what, yes) = match &ask {
            ListAsk::All(true) => (format!("Turn on all {}?", mods(n)), "Their plugins are turned on too, the way you last had them.".to_string(), "Turn on"),
            ListAsk::All(false) => (format!("Turn off all {}?", mods(n)), "Their plugins are turned off too. Your order stays the same.".to_string(), "Turn off"),
            ListAsk::NewMod => ("New empty mod".to_string(), "A folder in the mods folder. It starts off, at the bottom of the list.".to_string(), "Make"),
            ListAsk::Restore(label) => (format!("Restore the backup of {}?", log_tab::local_time(label)), format!("You get its mod list and load order back, as a profile named backup {label}. Changes you haven't saved are lost. The mods' files aren't touched."), "Restore"),
        };
        let mut answer = (false, false);
        let escape = ask_box(ctx, "box-list", &title, 440.0, |ui| {
            ui.add(egui::Label::new(what).wrap());
            if ask == ListAsk::NewMod {
                ui.add_space(6.0);
                answer.0 = text_line(ui, "box-list-text", &mut self.list_ask_text, "Its name", f32::INFINITY);
            }
            self.box_error_line(ui);
            let pressed = buttons(ui, yes, "Cancel");
            answer = (answer.0 | pressed.0, pressed.1);
        });
        if answer.0 {
            let done = self.box_act(|app| match &ask {
                ListAsk::All(on) => app.set_all_mods(*on),
                ListAsk::NewMod => app.make_empty_mod(),
                ListAsk::Restore(label) => app.restore_backup(label),
            });
            if done {
                self.list_ask = None;
            }
        } else if answer.1 || escape {
            self.list_ask = None;
        }
    }

    fn rename_box(&mut self, ctx: &egui::Context) {
        let Some(index) = self.mod_rename else { return };
        let Some(current) = self.mod_rows.get(index).map(|r| r.name.clone()) else {
            self.mod_rename = None;
            return;
        };
        let mut answer = (false, false);
        let escape = ask_box(ctx, "box-rename", "Rename mod", 460.0, |ui| {
            ui.add(egui::Label::new(small(&current)).truncate());
            ui.add_space(4.0);
            let enter = text_line(ui, "box-rename-text", &mut self.mod_rename_text, &current, f32::INFINITY);
            self.box_error_line(ui);
            answer = buttons(ui, "Rename", "Cancel");
            answer.0 |= enter;
        });
        if answer.0 {
            self.box_act(|app| app.rename_mod_at(index));
        } else if answer.1 || escape {
            self.mod_rename = None;
        }
    }

    fn note_box(&mut self, ctx: &egui::Context) {
        let Some(name) = self.mod_note_for.clone() else { return };
        let mut answer = (false, false);
        let escape = ask_box(ctx, "box-note", "Note", 480.0, |ui| {
            ui.add(egui::Label::new(small(&name)).truncate());
            ui.add_space(4.0);
            ui.add(theme::text_lines(&mut self.mod_note, 5).hint_text("Kept by the launcher, not inside the mod").desired_width(f32::INFINITY));
            self.box_error_line(ui);
            answer = buttons(ui, "Save", "Cancel");
        });
        if (answer.0 && self.box_act(Self::save_mod_note)) || answer.1 || escape {
            self.mod_note_for = None;
        }
    }

    /// A mod's tags, each turned on or off with a click: the types its files are read for, the
    /// launcher's other tags, and the player's own, which can be renamed and deleted.
    fn tags_box(&mut self, ctx: &egui::Context) {
        let Some(name) = self.tags_for.clone() else { return };
        // A question about one of the player's tags is in front, and has the keyboard.
        let asking = self.tag_rename.is_some() || self.tag_delete.is_some() || self.tag_colour_for.is_some();
        let mut answer = (false, false);
        let mut add = false;
        let mut defaults = crate::mod_types::TYPES.to_vec();
        defaults.extend(self.tags_suggested.iter().filter(|t| !crate::mod_types::TYPES.contains(t)));
        let user = self.user_tags.clone();
        let escape = ask_box(ctx, "box-tags", "Tags", 520.0, |ui| {
            ui.add(egui::Label::new(small(&name)).truncate());
            self.tag_group(ui, "Default", &defaults, false);
            self.tag_group(ui, "NVF Tags", crate::mod_types::OFFERED, false);
            egui::ScrollArea::vertical().max_height((fit_to_screen(ctx).y - 420.0).max(90.0)).show(ui, |ui| {
                let user: Vec<&str> = user.iter().map(String::as_str).collect();
                self.tag_group(ui, "User Tags", &user, true);
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let enter = text_line(ui, "box-tags-new", &mut self.tag_new, "New tag", 260.0);
                add = ui.add_enabled(!self.tag_new.trim().is_empty(), theme::button(theme::Kind::Regular, "Add")).clicked() || (enter && !self.tag_new.trim().is_empty());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.tag_colours_button(ui));
            });
            if !asking {
                self.box_error_line(ui);
            }
            answer = buttons(ui, "Save", "Cancel");
        });
        // A tag typed but not added yet is meant too.
        if add || (answer.0 && !self.tag_new.trim().is_empty()) {
            answer.0 &= self.box_act(Self::add_user_tag);
        }
        if (answer.0 && self.box_act(Self::save_mod_tags)) || answer.1 || (escape && !asking) {
            self.tags_for = None;
        }
        self.tag_rename_box(ctx);
        self.tag_delete_box(ctx);
        self.tag_colour_box(ctx);
    }

    /// One heading of the Tags box and its tags, with a right-click menu. `own`: the player's, which
    /// can be renamed and deleted too.
    fn tag_group(&mut self, ui: &mut egui::Ui, heading: &str, tags: &[&str], own: bool) {
        ui.add_space(8.0);
        ui.label(small(heading));
        if tags.is_empty() {
            ui.label(small("None yet. Type one below and press Add."));
            return;
        }
        let colours_on = self.tag_colours_on();
        ui.horizontal_wrapped(|ui| {
            for tag in tags {
                let mut on = fnv_install::mod_tags::split_tags(&self.tags_edit);
                let at = on.iter().position(|t| t.eq_ignore_ascii_case(tag));
                let button = ui.add(theme::selectable(theme::Kind::Regular, at.is_some(), {
                    let word = RichText::new(*tag).small();
                    if colours_on { word.color(crate::mod_types::shown_colour(tag, Some(&self.tag_colours), &theme::p())) } else { word }
                }));
                if button.clicked() {
                    match at {
                        Some(at) => drop(on.remove(at)),
                        None => on.push(tag.to_string()),
                    }
                    self.tags_edit = on.join(", ");
                }
                button.on_hover_text(if own { "Right-click to rename, delete or colour it." } else { "Right-click to colour it." }).context_menu(|ui| {
                    if ui.add(theme::button(theme::Kind::Regular, "Colour…")).clicked() {
                        self.box_error = None;
                        self.tag_colour_for = Some(tag.to_string());
                        ui.close();
                    }
                    if own && ui.add(theme::button(theme::Kind::Regular, "Rename…")).clicked() {
                        self.box_error = None;
                        self.tag_rename = Some((tag.to_string(), tag.to_string()));
                        ui.close();
                    }
                    if own && ui.add(theme::button(theme::Kind::Regular, "Delete…")).clicked() {
                        self.box_error = None;
                        self.tag_delete = Some(tag.to_string());
                        ui.close();
                    }
                });
            }
        });
    }

    fn tag_rename_box(&mut self, ctx: &egui::Context) {
        let Some((tag, mut typed)) = self.tag_rename.clone() else { return };
        let mut answer = (false, false);
        let escape = ask_box(ctx, "box-tag-rename", "Rename tag", 340.0, |ui| {
            ui.label(small(format!("{tag}, on {}.", mods(self.mods_with_tag(&tag)))));
            ui.add_space(4.0);
            let enter = text_line(ui, "box-tag-rename-text", &mut typed, &tag, f32::INFINITY);
            self.box_error_line(ui);
            answer = buttons(ui, "Rename", "Cancel");
            answer.0 |= enter;
        });
        let done = answer.0 && self.box_act(|app| app.change_user_tag(&tag, Some(&typed)));
        self.tag_rename = (!done && !answer.1 && !escape).then_some((tag, typed));
    }

    fn tag_delete_box(&mut self, ctx: &egui::Context) {
        let Some(tag) = self.tag_delete.clone() else { return };
        let mut answer = (false, false);
        let escape = ask_box(ctx, "box-tag-delete", "Delete this tag?", 340.0, |ui| {
            let n = self.mods_with_tag(&tag);
            let what = if n == 0 { format!("{tag}. No mod has it.") } else { format!("{tag}. It's removed from {}.", mods(n)) };
            ui.add(egui::Label::new(what).wrap());
            self.box_error_line(ui);
            answer = buttons(ui, "Delete", "Cancel");
        });
        if (answer.0 && self.box_act(|app| app.change_user_tag(&tag, None))) || answer.1 || escape {
            self.tag_delete = None;
        }
    }

    /// A tag's colour, on every mod. Picking one switches the colours on, or it would not show.
    fn tag_colour_box(&mut self, ctx: &egui::Context) {
        let Some(tag) = self.tag_colour_for.clone() else { return };
        let mut colour = crate::mod_types::shown_colour(&tag, Some(&self.tag_colours), &theme::p());
        let mut picked = None;
        let mut done = false;
        let escape = ask_box(ctx, "box-tag-colour", "Tag colour", 300.0, |ui| {
            ui.label(RichText::new(&tag).color(colour));
            ui.add_space(4.0);
            if egui::color_picker::color_picker_color32(ui, &mut colour, egui::color_picker::Alpha::Opaque) {
                picked = Some(Some([colour.r(), colour.g(), colour.b()]));
            }
            self.box_error_line(ui);
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                done = ui.add(gold_button("Done", true)).clicked();
                if ui.add(theme::button(theme::Kind::Regular, "Default colour")).clicked() {
                    picked = Some(None);
                }
            });
        });
        if let Some(colour) = picked {
            self.set_tag_colour(&tag, colour);
            if !self.tag_colours_on() {
                self.set_tag_colours(true);
            }
        }
        if (done || escape) && self.box_act(|app| if let Err(e) = app.write_tag_colours() { app.message = Some((e, true)) }) {
            self.tag_colour_for = None;
        }
    }

    /// A separator's colour. A change shows on the row at once and is saved with the list.
    fn colour_box(&mut self, ctx: &egui::Context) {
        let Some(name) = self.sep_colour_for.clone() else { return };
        let Some(index) = self.mod_rows.iter().position(|r| r.separator && r.name.eq_ignore_ascii_case(&name)) else {
            self.sep_colour_for = None;
            return;
        };
        let mut picked = None;
        let mut done = false;
        let escape = ask_box(ctx, "box-colour", "Separator colour", 300.0, |ui| {
            let [red, green, blue] = self.sep_colour_edit;
            let mut colour = Color32::from_rgb(red, green, blue);
            ui.add(egui::Label::new(RichText::new(format!("— {name}")).color(colour)).truncate());
            ui.add_space(4.0);
            if egui::color_picker::color_picker_color32(ui, &mut colour, egui::color_picker::Alpha::Opaque) {
                self.sep_colour_edit = [colour.r(), colour.g(), colour.b()];
                picked = Some(Some(self.sep_colour_edit));
            }
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                done = ui.add(gold_button("Done", true)).clicked();
                if ui.add(theme::button(theme::Kind::Regular, "Default colour")).on_hover_text("Puts back the launcher's own colour.").clicked() {
                    let [red, green, blue, _] = theme::p().separator.to_srgba_unmultiplied();
                    self.sep_colour_edit = [red, green, blue];
                    picked = Some(None);
                }
            });
        });
        if let Some(colour) = picked {
            self.mod_rows[index].colour = colour;
            self.mods_dirty = true;
        }
        if done || escape {
            self.sep_colour_for = None;
        }
    }
}

fn mods(n: usize) -> String {
    if n == 1 { "1 mod".into() } else { format!("{n} mods") }
}

/// A box's one-line text field, with the keyboard when the box opens. True on Enter.
pub(super) fn text_line(ui: &mut egui::Ui, id: &'static str, text: &mut String, hint: &str, width: f32) -> bool {
    let id = egui::Id::unique(id);
    let pass = ui.ctx().cumulative_pass_nr();
    // Not drawn in the last pass or two: the box has just opened.
    let last = ui.data_mut(|d| d.get_temp::<u64>(id));
    ui.data_mut(|d| d.insert_temp(id, pass));
    let edit = ui.add(theme::text_line(text).id(id.with("text")).hint_text(hint).desired_width(width));
    if last.is_none_or(|last| pass > last + 2) {
        edit.request_focus();
    }
    edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}
