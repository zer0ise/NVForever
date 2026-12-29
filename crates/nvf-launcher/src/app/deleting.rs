//! The two ways everything the launcher deletes can go: to the system's bin, or for good. Each
//! box that deletes files ends in the same three buttons.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum How {
    Bin,
    ForGood,
}

impl How {
    /// "Moved X to the Recycle Bin." or "Deleted X for good."
    pub(super) fn said(self, what: &str) -> String {
        match self {
            How::Bin => format!("Moved {what} to {BIN}."),
            How::ForGood => format!("Deleted {what} for good."),
        }
    }
}

const TO_BIN: &str = if cfg!(windows) { "Move to Recycle Bin" } else { "Move to Trash" };

/// The box's buttons: what was picked, and whether it was called off. For good stands apart, at
/// the other end, so it is not hit by mistake.
pub(super) fn delete_buttons(ui: &mut egui::Ui) -> (Option<How>, bool) {
    ui.add_space(12.0);
    let mut how = None;
    let mut no = false;
    ui.horizontal(|ui| {
        let red = theme::button(theme::Kind::Regular, RichText::new("Delete for good").color(theme::p().bad));
        if ui.add(red).on_hover_text("It can't be brought back.").clicked() {
            how = Some(How::ForGood);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            no = ui.add(theme::button(theme::Kind::Regular, "Cancel")).clicked();
            if ui.add(gold_button(TO_BIN, true)).clicked() {
                how = Some(How::Bin);
            }
        });
    });
    (how, no)
}

/// Takes files or folders away. A link is not followed.
pub(super) fn take_away(paths: &[PathBuf], how: How) -> Result<(), String> {
    match how {
        How::Bin => trash::delete_all(paths).map_err(|e| format!("Could not move it to {BIN}: {e}")),
        How::ForGood => paths.iter().try_for_each(|path| {
            let io = |e: std::io::Error| format!("{}: {e}", path.display());
            let meta = std::fs::symlink_metadata(path).map_err(io)?;
            if meta.file_type().is_symlink() {
                return Err(format!("{} is a link, so it was not deleted.", path.display()));
            }
            if meta.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) }.map_err(io)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn for_good_takes_files_and_folders_and_says_what_is_missing() {
        let root = std::env::temp_dir().join(format!("nvf-deleting-{}", std::process::id()));
        std::fs::create_dir_all(root.join("mod/textures")).unwrap();
        std::fs::write(root.join("mod/textures/a.dds"), "x").unwrap();
        std::fs::write(root.join("a.7z"), "x").unwrap();
        take_away(&[root.join("mod"), root.join("a.7z")], How::ForGood).unwrap();
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        assert!(take_away(&[root.join("gone")], How::ForGood).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
