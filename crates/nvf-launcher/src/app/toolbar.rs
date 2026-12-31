//! The line over the mod list: how many mods are on, the Tools and Folders menus, Back up and
//! Restore. What changes the whole list is asked first, in a box (`ask_boxes`).

use super::*;

/// A question from the line, waiting for its answer.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum ListAsk {
    /// Turn every mod on (true) or off.
    All(bool),
    /// A new, empty mod: its name is being typed (`list_ask_text`).
    NewMod,
    /// Put this backup on the page, by its label.
    Restore(String),
}

/// A button that opens a menu, with a small arrow painted on it: the fonts have none.
pub(super) fn drop_button(ui: &mut egui::Ui, text: &str, content: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let resp = theme::menu_button(ui, RichText::new(format!("{text}\u{a0}\u{a0}\u{a0}\u{a0}")).small(), content);
    let at = resp.rect.right_center() - Vec2::new(15.0, 0.0);
    let points = vec![at + Vec2::new(-4.0, -2.0), at + Vec2::new(4.0, -2.0), at + Vec2::new(0.0, 3.0)];
    ui.painter().add(egui::Shape::convex_polygon(points, theme::p().text, Stroke::NONE));
    resp
}

/// A menu's item. Closes the menu when clicked.
pub(super) fn item(ui: &mut egui::Ui, enabled: bool, text: &str, tip: &str) -> bool {
    let clicked = ui.add_enabled(enabled, theme::button(theme::Kind::Regular, text)).on_hover_text(tip).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// One value of a CSV line, quoted when it must be.
fn csv(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) { format!("\"{}\"", value.replace('"', "\"\"")) } else { value.to_string() }
}

impl App {
    pub(super) fn list_toolbar(&mut self, ui: &mut egui::Ui) {
        ui.scope(|ui| self.toolbar_line(ui));
    }

    fn toolbar_line(&mut self, ui: &mut egui::Ui) {
        let mods = self.mod_rows.iter().filter(|r| !r.separator).count();
        let on = self.mod_rows.iter().filter(|r| !r.separator && r.on).count();
        // As tall as the buttons, so the words stand in their middle.
        ui.spacing_mut().interact_size.y = 28.0;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Mod list").small().color(theme::p().accent_text)).on_hover_text("Right-click a mod. Double-click a separator to rename it.");
            ui.label(RichText::new(format!("{on} on / {mods}")).small().color(theme::p().weak)).on_hover_text("Mods that are on, and every mod in the list.");
            drop_button(ui, "Tools", |ui| self.tools_menu(ui)).on_hover_text("Install, make, sort out and list your mods.");
            drop_button(ui, "Folders", |ui| self.folders_menu(ui)).on_hover_text("Open one of the game's or the launcher's folders.");
            let listed = !self.mod_rows.is_empty();
            if ui.add_enabled(listed, theme::button(theme::Kind::Regular, RichText::new("Sort…").small())).on_hover_text("Puts mods and plugins in order by what they are. Shows what would change, and why, before anything moves.").clicked() {
                self.open_sort(true);
            }
            let some = self.mods.is_some() || !self.mod_rows.is_empty();
            if ui.add_enabled(some, theme::button(theme::Kind::Regular, RichText::new("Back up").small())).on_hover_text("Keeps a dated copy of the mod list and the load order. The mods' files are not copied.").clicked() {
                self.save_dated_backup();
            }
            drop_button(ui, "Restore", |ui| self.restore_menu(ui)).on_hover_text("Go back to a backup of the mod list and the load order.");
            self.shaders_button(ui);
            self.tag_colours_button(ui);
            self.compact_button(ui);
        });
    }

    fn tools_menu(&mut self, ui: &mut egui::Ui) {
        let running = self.running();
        if item(ui, !running, "Install mod…", "Pick an archive to install. Dropping it on the list works too.") {
            self.pick_mod_to_install();
        }
        if item(ui, true, "New empty mod…", "A folder of its own for files you put in by hand.") {
            self.list_ask_text.clear();
            self.list_ask = Some(ListAsk::NewMod);
        }
        if item(ui, true, "New separator…", "A heading to group mods under. It goes above the selected mod, or at the top if none is selected.") {
            let at = self.mod_rows.iter().position(|r| self.mod_selected.contains(&r.name)).unwrap_or(0);
            self.apply_mod_act(ModAct::Separator(at, true));
        }
        if item(ui, self.mod_selected.len() > 0, "Group selected mods…", "Puts the mods you selected under a heading of their own, which collapses.") {
            self.apply_mod_act(ModAct::Group(groups::GroupAct::Add));
        }
        if item(ui, true, "Top Model", "Compare models and textures side by side, and pick the ones the game uses.") {
            self.open_compare(ui.ctx(), None, None);
        }
        if item(ui, self.mods.is_some() && self.game().is_some(), "Open in xEdit…", "For making patches and fixing plugins. It works on copies: when you close it, you pick what to save.") {
            self.open_xedit(ui.ctx(), None);
        }
        if item(ui, !running && self.game().is_some(), "Find new files…", "Looks for files that a tool or a mod's own installer left in the game's Data folder, and makes a mod from them.") {
            self.find_new_files();
        }
        ui.separator();
        let fold = (self.mod_rows.iter().any(|r| r.separator && !r.collapsed), self.mod_rows.iter().any(|r| r.separator && r.collapsed));
        let mut act = None;
        Self::fold_all_items(ui, fold, &mut act);
        if let Some(act) = act {
            self.apply_mod_act(act);
        }
        ui.separator();
        if item(ui, true, "Turn all mods on…", "Asks first.") {
            self.list_ask = Some(ListAsk::All(true));
        }
        if item(ui, true, "Turn all mods off…", "Asks first.") {
            self.list_ask = Some(ListAsk::All(false));
        }
        ui.separator();
        if item(ui, true, "Refresh", "Looks at the mods folder again, for anything you put there yourself.") {
            self.rescan_mods();
        }
        if item(ui, !self.checking() && !self.mod_rows.is_empty(), "Check for updates", "Asks Nexus about every mod that came from there. No account needed. The Update column shows the answers.") {
            self.check_updates(ui.ctx());
        }
        if item(ui, !self.mod_rows.is_empty(), "Export list (.csv)", "Every mod with its version, Nexus number, tags and conflicts, for a spreadsheet. Saved in the logs folder and opened.") {
            self.export_list();
        }
    }

    fn folders_menu(&mut self, ui: &mut egui::Ui) {
        let Some(home) = self.home.clone() else { return };
        let game = self.game().map(|g| g.root);
        let overwrite = self.overwrite_dir();
        // The launcher's own are made when they are not there yet; the game's never is.
        let own = |ui: &mut egui::Ui, name: &str, dir: PathBuf, tip: &str| {
            if item(ui, true, name, tip) {
                let _ = std::fs::create_dir_all(&dir);
                launch::open_folder(&dir);
            }
        };
        own(ui, "Mods", home.mods(), "Each mod in a folder of its own.");
        own(ui, "Downloads", home.root.join(DOWNLOADS), "Archives kept from installs.");
        if let Some(dir) = overwrite {
            own(ui, "Overwrite", dir, "Loose files that belong to no mod.");
        }
        own(ui, "Profiles", home.root.join("profiles"), "Each profile's lists.");
        ui.separator();
        own(ui, "Saves", home.saves(), "Your saved games.");
        own(ui, "Screenshots", home.screenshots(), "Pictures taken in the game.");
        own(ui, "Logs", home.logs(), "The game's and the launcher's logs.");
        own(ui, "Settings and lists", home.root.clone(), "NVForever.ini, plugins.txt and mod-order.txt.");
        ui.separator();
        if item(ui, game.is_some(), "Fallout: New Vegas", "The original game. NVForever only reads it.") {
            if let Some(dir) = game {
                launch::open_folder(&dir);
            }
        }
        if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
            if item(ui, true, "NVForever", "The program's own folder.") {
                launch::open_folder(&dir);
            }
        }
    }

    fn restore_menu(&mut self, ui: &mut egui::Ui) {
        let files = self.home.as_ref().map(plugin_backups).unwrap_or_default();
        if files.is_empty() {
            ui.label(RichText::new("No backups yet. Back up makes one.").small().color(theme::p().weak));
        }
        // Newest first.
        for path in files.iter().rev() {
            let label = backup_label(path);
            if item(ui, true, &log_tab::local_time(&label), "Asks first.") {
                self.list_ask = Some(ListAsk::Restore(label));
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Keep").small().color(theme::p().weak)).on_hover_text("How many backups to keep. When there are more, the oldest is deleted.");
            for &n in BACKUP_MAX {
                if ui.add(theme::selectable(theme::Kind::Regular, self.backup_max == n, RichText::new(n.to_string()).small())).clicked() {
                    self.choose_backup_max(n);
                }
            }
        });
    }

    /// Turns every mod on or off, and its plugins with it.
    pub(super) fn set_all_mods(&mut self, on: bool) {
        for index in 0..self.mod_rows.len() {
            self.tick_mod(index, on);
        }
        self.recompute_clashes();
        self.log_mod(if on { "turned every mod on" } else { "turned every mod off" });
    }

    /// Makes an empty mod folder and gives it a row. It starts off, as every new folder does.
    pub(super) fn make_empty_mod(&mut self) {
        let Some(home) = self.home.clone() else { return };
        let name = match Self::one_name(&self.list_ask_text) {
            Ok(name) if !plugins::not_a_mod_folder(&name) => name,
            Ok(_) => return self.message = Some(("A mod cannot have that name: it is one of the game's own folders.".into(), true)),
            Err(e) => return self.message = Some((e, true)),
        };
        if self.mod_rows.iter().any(|r| r.name.eq_ignore_ascii_case(&name)) || home.mods().join(&name).exists() {
            return self.message = Some((format!("{name} is there already."), true));
        }
        if let Err(e) = guard_write(&home.mods(), self.game().as_ref()).map_err(|e| e.to_string()).and_then(|()| std::fs::create_dir_all(home.mods().join(&name)).map_err(|e| e.to_string())) {
            return self.message = Some((e, true));
        }
        self.rescan_mods();
        self.log_mod(&format!("made the empty mod {name}"));
        self.message = Some((format!("Made {name}, at the bottom of the list. It is off."), false));
    }

    pub(super) fn restore_backup(&mut self, label: &str) {
        self.backup_pick = Some(label.to_string());
        self.load_dated_backup();
        if !self.message.as_ref().is_some_and(|(_, bad)| *bad) {
            self.log_mod(&format!("restored the backup {label}"));
        }
    }

    /// The mod list as a spreadsheet's text.
    fn list_csv(&self) -> String {
        const COLUMNS: [ModCol; 12] = [ModCol::Priority, ModCol::Version, ModCol::NexusId, ModCol::Update, ModCol::Author, ModCol::Uploader, ModCol::Tags, ModCol::Conflicts, ModCol::Functions, ModCol::Plugins, ModCol::Installed, ModCol::Notes];
        let mut out = String::from("On,Mod,Group,Load Order,Version,Nexus ID,Update,Author,Uploader,Tags,Conflicts,Functions,Plugins,Installed,Notes\r\n");
        let mut group = "";
        for (i, row) in self.mod_rows.iter().enumerate() {
            if row.separator {
                group = &row.name;
                continue;
            }
            let mut line = vec![if row.on { "yes" } else { "no" }.to_string(), csv(&row.name), csv(group)];
            line.extend(COLUMNS.iter().map(|&col| csv(&self.mod_col_text(col, i))));
            out += &line.join(",");
            out += "\r\n";
        }
        out
    }

    fn export_list(&mut self) {
        let Some(home) = &self.home else { return };
        let path = home.logs().join(format!("mod list {}.csv", backup_stamp()));
        // The mark at the front has a spreadsheet read it as UTF-8.
        let wrote = std::fs::create_dir_all(home.logs()).and_then(|()| std::fs::write(&path, format!("\u{feff}{}", self.list_csv())));
        self.message = Some(match wrote {
            Ok(()) => {
                launch::open_folder(&path);
                (format!("Saved {}.", path.display()), false)
            }
            Err(e) => (format!("{}: {e}", path.display()), true),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::csv;

    #[test]
    fn a_csv_value_is_quoted_only_when_it_must_be() {
        assert_eq!(csv("ISControl-75417"), "ISControl-75417");
        assert_eq!(csv("Hats, \"big\""), "\"Hats, \"\"big\"\"\"");
        assert_eq!(csv("two\nlines"), "\"two\nlines\"");
    }
}
