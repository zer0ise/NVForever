//! The Mods page's FAQ tab (#6707): each topic folds out under its heading, as the built-in
//! plugins do in the Resources tab. Only words: what the launcher does, how to do it, and why.

use crate::builtin::title;
use crate::theme;
use eframe::egui::{self, RichText};

/// A topic: its heading, the line under it while it is closed, and its questions with answers.
type Topic = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

const TOPICS: &[Topic] = &[
    (
        "The mod list",
        "Moving, picking, grouping and finding mods.",
        &[
            ("Which mod wins when two have the same file?", "The lower one. The Load Order column says the same thing in numbers: a higher number sits lower and wins."),
            ("How do I move a mod?", "Drag it. Right-click has Move to top, Move to bottom and Undo last drag."),
            ("How do I pick several mods?", "Ctrl+click adds one, Shift+click picks a range. Then right-click to turn them all on or off, or to remove them."),
            ("How do I rename a mod?", "Double-click its name."),
            ("How do I keep a note on a mod?", "Double-click its row in the Notes column, or right-click, Note. Wrap notes, in the right-click menu, shows long ones whole."),
            ("How do I group mods?", "Tools, New separator. Drag a separator and its whole group goes with it. Double-click it to rename it, click its arrow to fold it, and right-click it for a colour."),
            ("How do I keep a mod where it is?", "Right-click, Lock. A locked mod can't be dragged."),
            ("How do I find a mod?", "Ctrl+F goes to the search box. It looks at names, tags and notes. The list beside it shows only some mods, such as those with conflicts, a flag or a certain tag."),
            ("Where do the tags come from?", "The launcher works them out from the mod's files. Right-click, Tags to use your own instead."),
            ("Which mod is a plugin from?", "Click the plugin. Its mod is marked in the list. The other way round: right-click the mod, Show only its plugins."),
            ("What is Overwrite, at the bottom of the list?", "A holding place for loose files that belong to no mod, such as what a tool made. The game doesn't read it and doesn't write to it, so it's usually empty. Make a mod from it turns what's there into a mod in your list."),
        ],
    ),
    (
        "Columns and views",
        "Resizing, moving and choosing columns, sorting, and Compact view.",
        &[
            ("How do I choose the columns?", "Right-click any heading. Defaults puts back the ones the launcher came with."),
            ("How do I move a column?", "Drag its heading."),
            ("How do I resize a column?", "Drag its edge. Double-click the edge for the standard width. Fit all columns, in the right-click menu, makes each as wide as its longest entry."),
            ("How do I resize several together?", "Ctrl+click or Shift+click their headings, then drag an edge beside one of them. They all change by the same amount. A plain click lets them go."),
            ("How do I sort the list?", "Click a heading. Click again to reverse it, and a third time to go back. Sorting only changes what you see, never the order the game uses, so mods can't be dragged while it's on."),
            ("How do I fit more on the screen?", "Turn on Compact. Rows get thinner, the menu on the left becomes icons and the Play bar gets slim. You can drag the Play bar's height in both views."),
        ],
    ),
    (
        "Installing, backups and profiles",
        "Adding mods, going back, and keeping more than one setup.",
        &[
            ("How do I install a mod?", "Drop its archive or folder on the list, or use Tools, Install mod."),
            ("Why is my new mod off?", "A folder you copy into the mods folder yourself starts off, so nothing changes until you turn it on. One installed by the launcher starts on."),
            ("How do I install a mod again?", "The Downloads tab keeps the archives you installed. Use the same name to replace the mod."),
            ("Can I undo a bad change?", "Yes, if you pressed Back up first. Restore goes back to that mod list and load order. The mods' own files aren't part of a backup."),
            ("Can I back up a save?", "Yes. Right-click it in the Saves tab. Restore backup puts that copy back, and the save it replaces goes to the Recycle Bin."),
            ("Where do my MCM settings go?", "Into a folder called Config inside your mods folder. The game writes them there itself. It isn't a mod, so it isn't in the list."),
            ("The Downloads folder is huge. Can I empty it?", "Yes. Delete all, in the Downloads tab. Your mods stay, but you'd have to download an archive again to reinstall it."),
            ("What is a profile?", "A mod list and a load order with a name. Keep one for each playthrough and switch at the top of the page. All profiles share the same mods folder."),
            ("What does the star after Mods mean?", "Something isn't saved yet."),
        ],
    ),
    (
        "The Functions column",
        "What Does nothing, Partly, Unknown and Built in mean.",
        &[
            ("Why do mods get flagged?", "NVForever doesn't load script extender DLLs. It does the work of the well-known ones itself. A mod that needs another one can look installed and still do nothing, so the launcher says so."),
            ("Does nothing", "The mod is only a DLL, and NVForever has nothing in its place. You can remove it."),
            ("Partly", "Some of it works. Its DLL has no replacement, or its scripts call functions that aren't built yet. Hover for the names."),
            ("Unknown", "The launcher doesn't know this DLL. It isn't loaded, so what it did may be missing. The rest of the mod still works."),
            ("Built in", "NVForever does this itself. Hover to see if you still need the mod for its other files."),
            ("What does 28 of 29 mean?", "The mod's scripts call 29 script extender functions, and 28 of them work. Hover for the one that doesn't."),
            ("Is a flagged mod broken?", "Not always. A missing function may only matter in one quest or menu. If the mod does what you want, keep it."),
        ],
    ),
    (
        "Load order: what goes where, and why",
        "The order that works, with the reason for each step.",
        &[
            ("Mods and plugins have separate orders.", "The mod list decides whose files are used: textures, models, sounds. The plugin list decides whose changes to the game's records are used. In both, lower wins."),
            ("Put a plugin below the ones it needs.", "Why? NVForever leaves out a plugin that loads before its master, or whose master is missing. This is the one rule you can't bend."),
            ("Start with the base game, the DLCs and the big bug-fix patches.", "Why? Everything else builds on them, and should be able to change what they set."),
            ("Put frameworks and scripts at the top of the mod list.", "Why? Other mods depend on them, and few mods want to replace their files. At the top they stay out of the way."),
            ("Go from broad to specific.", "Why? The lower mod wins. Put a big texture pack first and a mod for one gun after it, and you get both. The other way round, the pack covers the gun."),
            ("Put a patch below every mod it patches.", "Why? A patch only works if it wins. That means below those mods, not always at the very bottom."),
            ("Put weather and lighting near the end of the plugin list.", "Why? Many mods carry old copies of the same weather and lighting records. If one of them loads later, it quietly undoes your weather. Only the weather's own patches go below it."),
            ("The middle is up to you.", "Why? Guides disagree about it because it's mostly taste. If two mods don't touch the same thing, their order doesn't matter."),
            ("Why no LOOT?", "Its rules for New Vegas are old, and it moves things without knowing what you wanted. Use the reasons above instead."),
        ],
    ),
    (
        "Conflicts and Top Model",
        "What a conflict is, when it matters, and how to pick by eye.",
        &[
            ("What is a conflict?", "Two mods have the same file, and only one can be used. The lower mod wins. Most conflicts are fine: it's how one mod improves on another."),
            ("When should I care?", "When the winner isn't the one you wanted. Move that mod below the other."),
            ("What do the groups mean?", "Conflicts are sorted by what the files are: meshes, textures, animations and so on. Open a group, then a line, to see the files. Right-click a line to copy their paths."),
            ("Can I hide a conflict I'm happy with?", "Yes. Right-click it and choose Acknowledge. It comes back by itself if its mods or files change. Show acknowledged, at the top, lists the hidden ones so you can bring one back."),
            ("Why are some conflicts not listed?", "Readmes, pictures and hidden files are left out, because the game never reads them. Files inside a mod's .bsa archive aren't compared yet."),
            ("What is an animation clash?", "Two animation mods replace the same move for the same people, but from different folders. No file is shared, so other managers show nothing. The priority inside their kNVSE files decides, not your mod order."),
            ("What is Top Model?", "A tool that shows two mods' models or textures side by side, so you can pick the one that looks better. It hides the other copy and can bring it back."),
            ("How do I open it?", "Add Top Model in the Tools tab. The button on the Meshes and Textures groups then opens it. The other groups have nothing to look at."),
            ("Why did my conflict count go down after using it?", "A copy Top Model hides is no longer in the running, so it stops counting."),
        ],
    ),
];

/// The widest an answer runs, so a line is easy to follow on a wide page.
const WIDEST: f32 = 720.0;

/// The tab. A topic keeps itself open or closed while the launcher runs.
pub(crate) fn show(ui: &mut egui::Ui) {
    egui::ScrollArea::vertical().id_salt("faq-tab").auto_shrink([false, false]).show(ui, |ui| {
        for &(name, summary, questions) in TOPICS {
            let head = egui::CollapsingHeader::new(title(name)).id_salt(("faq", name)).show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(WIDEST));
                for &(question, answer) in questions {
                    ui.add(egui::Label::new(RichText::new(question).strong()).wrap());
                    ui.add(egui::Label::new(RichText::new(answer).color(theme::p().text)).wrap());
                    ui.add_space(8.0);
                }
            });
            if head.body_response.is_none() {
                ui.label(RichText::new(summary).small().color(theme::p().weak));
            }
            ui.add_space(8.0);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_topic_has_a_name_of_its_own_and_answers() {
        for (i, (name, summary, questions)) in TOPICS.iter().enumerate() {
            assert!(!summary.is_empty() && !questions.is_empty(), "{name}");
            assert!(TOPICS[..i].iter().all(|t| t.0 != *name), "{name} twice");
            assert!(questions.iter().all(|(q, a)| !q.is_empty() && a.ends_with('.')), "{name}");
        }
    }
}
