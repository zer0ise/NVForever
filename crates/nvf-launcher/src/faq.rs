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
            ("How do I keep a mod where it is?", "Right-click, Lock position. It keeps its place when you move others, and can't be dragged until you unlock it. A padlock marks it."),
            ("How do I find a mod?", "Ctrl+F goes to the search box. It looks at names, tags and notes. The list beside it shows only some mods, such as those with conflicts, function issues or a certain tag."),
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
            ("Do I need archive invalidation?", "No. It's always on, so there's nothing to install or tick."),
            ("What is archive invalidation?", "The original game keeps its textures and models in big archives, and could ignore a mod's loose files because it trusted the archive. Archive invalidation told it to use the mod's file instead. In NVForever a loose file always wins over an archive."),
            ("How do I install a mod again?", "The Downloads tab keeps the archives you installed. Use the same name to replace the mod."),
            ("Can I undo a bad change?", "Yes, if you pressed Back up first. Restore goes back to that mod list and load order. The mods' own files aren't part of a backup."),
            ("Where do my MCM settings go?", "Into a folder called Config inside your mods folder. The game writes them there itself. It isn't a mod, so it isn't in the list."),
            ("The Downloads folder is huge. Can I empty it?", "Yes. Delete all, in the Downloads tab. Your mods stay, but you'd have to download an archive again to reinstall it."),
            ("What is a profile?", "A mod list and a load order with a name. Keep one for each playthrough and switch at the top of the page. All profiles share the same mods folder."),
            ("Can I keep or share my game settings?", "Yes. On the Settings page, Presets saves them all under a name, and shows what a preset would change before you use one. Open the folder has the files to send to someone else."),
            ("Can I get back something I deleted?", "Yes, if you chose Move to Recycle Bin: restore it from there. Delete for good skips the bin and frees the space at once, so it can't be brought back."),
            ("What does the star after Mods mean?", "Something isn't saved yet."),
        ],
    ),
    (
        "Mod names, Nexus IDs and pages",
        "Real names for your mods, and a way back to where each one came from.",
        &[
            ("Can a mod have its real name, not the download's?", "Yes. Right-click it, Fetch mod name. The Rename box opens with its name from Nexus filled in, and you can change it first. A new download from Nexus is offered its real name when you install it, with the download's name still in the list."),
            ("Can I do several at once?", "Yes. Pick them, right-click one, Fetch mod names. You see every new name before anything is renamed. Picked mods without a Nexus ID are left out."),
            ("Does a new name break anything?", "No. The mod keeps its place in the list, note, tags, version and update checks. Close the game first: mods can't be renamed while it runs."),
            ("Why is there a file's name after the mod's?", "You have more than one file from that page, or it's an extra from it. The file's name tells them apart."),
            ("What is the + in the Nexus ID column?", "That mod has no Nexus ID. Double-click the +, or right-click, Set Nexus ID or page. Type the number or paste the address of its page on Nexus. Its name and author can be fetched then, and Open on Nexus works."),
            ("What if a mod isn't on Nexus?", "Paste the address of its page in the same box, whatever site it's on. The column shows the site, and right-clicking the mod opens the page."),
            ("Can I change a Nexus ID?", "One you set, yes: double-click it. Leave the box empty to take it away. One from a download's name can't be changed."),
            ("Why does a mod I gave an ID show no updates?", "The ID says which mod it is, not which file or version you have. Install it from its Nexus download and updates show. Mods from other sites aren't checked."),
        ],
    ),
    (
        "Updates and downloads from Nexus",
        "Finding newer versions, and Mod Manager Download.",
        &[
            ("Where do I get mods?", "Nexus Mods. The button is in the Resources tab. You can add your own links there too, to a mod, its author, a video or anything else: paste one and it becomes a button. Right-click it to change or remove it."),
            ("How do I check for updates?", "Tools, Check for updates. It asks Nexus about every mod that came from there, in a few seconds. You don't need an account for it."),
            ("What do the words in the Update column mean?", "Newest: you have the latest version of that file. Update: there is a newer one. Old file: it's no longer offered, and nothing on the page is clearly its next version. Skipped: you chose to ignore that update."),
            ("How do I see only the mods with an update?", "Pick Updates in the list beside the search box."),
            ("How do I update a mod?", "Right-click, Get the update. The new version takes the old one's place in the list, with its note and tags. In the installer, pick another name to keep both."),
            ("Does an update keep the files I hid?", "No. The new version comes with all its files, so look at its conflicts again."),
            ("How do I use Mod Manager Download?", "In the Downloads tab, press Open its links here, then Connect. After that, the button on a New Vegas mod's page downloads into that tab."),
            ("Will my other mod manager lose its links?", "Only for New Vegas. Links for other games still go to the program that had them, and Give them back undoes the change."),
            ("Why does it need a key?", "Nexus only hands downloads to a program that has a key from your account. It stays on this PC and only ever goes to Nexus. Disconnect deletes it here."),
            ("Why does a page open instead of a download?", "Only Nexus Premium accounts can download straight from the launcher. Without it, press Slow Download on the page and the file comes here."),
            ("Why is a mod's Update empty?", "The launcher can't tell which file it is. That's so for mods you made, ones from other sites, and ones you set the Nexus ID of yourself."),
        ],
    ),
    (
        "Saves and the Save Cleaner",
        "Backing up a save, and clearing out what old mods left in it.",
        &[
            ("Can I back up a save?", "Yes. Right-click it in the Saves tab. Restore backup puts that copy back, and the save it replaces goes to the Recycle Bin."),
            ("What does the Save Cleaner do?", "It looks through a save for things nothing uses any more and makes a cleaned copy. Open it in the Saves tab, or right-click a save. Your save isn't changed, so you can always go back to it."),
            ("What are unused script copies?", "Some mods are made of loose scripts. The game saves another copy of them each time you load and never uses the old ones again, so your saves keep growing. They are safe to remove, and are often most of a big save."),
            ("What are old references?", "Things a mod used to add but doesn't any more, after an update or another version of it. They no longer lead anywhere."),
            ("What about mods I've removed?", "The game clears those out itself when it loads the save. The Save Cleaner lists them, so you know what will go."),
            ("Can I remove a mod's scripts?", "Yes, but it can break that mod. Its scripts forget everything and start again, so quests, companions and menus can get stuck. Use it for a mod that is stuck already, or one you're about to remove, and keep the old save until you're sure."),
            ("Do I need to clean every save?", "No. Do it when your saves get big, or after a big change to your mods."),
        ],
    ),
    (
        "The Functions column",
        "What Working, Partly, Does nothing, Unknown and Built in mean.",
        &[
            ("What does the column tell me?", "Whether a mod's scripts and DLLs work in NVForever. Every mod gets one word. Hover it for the reason and the numbers. It's empty only when a folder holds nothing for the game."),
            ("Why wouldn't they work?", "Many mods need a script extender, a set of add-ons for the original game. NVForever has most of it built in, but not all of it yet, and it never loads DLLs."),
            ("Working", "NVForever has everything the mod needs. That's every script function it uses, or it uses none, as with textures and models. Hover to see if some only work in part."),
            ("Partly", "Some of it works. At least one function isn't built yet, or the mod's DLL has no replacement. That may only matter in one quest or menu, so if the mod does what you want, keep it."),
            ("Does nothing", "The mod is only a DLL, and NVForever has nothing in its place. You can remove it."),
            ("Unknown", "The launcher doesn't know this DLL. It isn't loaded, so what it did may be missing. The rest of the mod still works."),
            ("Built in", "NVForever does this mod's whole job, so you can remove it. A mod with only its DLL built in, such as MCM or UIO, says Working: the game still uses its menus and other files, so keep it."),
            ("What do the numbers mean when I hover?", "The same as in the Built-in Plugins table in Resources. Working: does the full job. Partly: works, with something missing. Not yet: does nothing so far."),
            ("How do I find the mods with a problem?", "Pick Function issues in the list beside the search box. It shows Does nothing, Partly and Unknown."),
        ],
    ),
    (
        "Plugins: ESM, ESP and the limit",
        "What the two kinds are, and how many you can have.",
        &[
            ("What is a plugin?", "The part of a mod that changes the game's records: people, places, quests, items and their numbers. A mod that only swaps textures or models doesn't need one."),
            ("What is an ESM?", "A master file. It adds things for other plugins to build on. The base game and its DLCs are ESMs, and so are big mods that others depend on. Keep them at the top of the load order."),
            ("What is an ESP?", "An ordinary plugin. It adds its own things and changes what the masters set up. Most mods use one. Keep it below every master it needs."),
            ("How many plugins can I have?", "255, with the base game and the DLCs counted. Any past that are left out. Only plugins that are on count, and mods without a plugin don't count at all."),
            ("Does every mod need a plugin?", "No. Most mods are models and textures, and those don't need one. They never count towards the limit, so have as many as you like. Quests, people, new items and changed rules are what need a plugin."),
            ("Why 255?", "The game gives everything an ID, and the part that says which plugin it came from only has room for 255."),
            ("Will the limit go up?", "It's planned. NVForever's design makes room for up to 65,534 plugins, without changes to the plugins themselves. The work is on hold until the script extender functions are finished, and there is no date. Look for issue 1758 on NVForever's GitHub page."),
            ("How do I stay under it?", "Base Object Swapper is the best way for now. Many mods have a version or an add-on for it, often marked BOS or ESPless, that does the same job without a plugin. Turn off plugins you don't use as well."),
            ("What does Base Object Swapper do?", "It swaps objects in the world for others while the game loads them, going by a small text file instead of a plugin. NVForever has it built in, so you only need the mods made for it."),
            ("Which plugins can it replace?", "The ones that are really only there for models and textures: a new look for doors, crates, cars and clutter. That covers a lot of mods. It can't replace a plugin that adds quests, people or new items. Turn a plugin off only when the add-on's page says you can."),
            ("Can I turn a plugin off in the middle of a playthrough?", "Best not, unless its page says it's safe. Your save may still count on what it added. Back up the save first, in the Saves tab."),
        ],
    ),
    (
        "Load order: what goes where, and why",
        "What goes where, with the reason for each.",
        &[
            ("Mods and plugins have separate orders.", "The mod list decides whose files are used: textures, models, sounds. The plugin list decides whose changes to the game's records are used. In both, lower wins."),
            ("Put a plugin below the ones it needs.", "Why? NVForever leaves out a plugin that loads before its master, or whose master is missing. This is the one rule you can't bend."),
            ("Start with the base game, the DLCs and the big bug-fix patches.", "Why? Everything else builds on them, and should be able to change what they set."),
            ("Put frameworks and scripts at the top of the mod list.", "Why? Other mods depend on them, and few mods want to replace their files. At the top they stay out of the way."),
            ("Go from broad to specific.", "Why? The lower mod wins. Put a big texture pack first and a mod for one gun after it, and you get both. The other way round, the pack covers the gun."),
            ("Put a patch below every mod it patches.", "Why? A patch only works if it wins. That means below those mods, not always at the very bottom."),
            ("Put weather and lighting near the end of the plugin list.", "Why? Many mods carry old copies of the same weather and lighting records. If one of them loads later, it quietly undoes your weather. Only the weather's own patches go below it."),
            ("The middle is up to you.", "Why? If two mods don't touch the same thing, their order doesn't matter. If they do, put the one you want to see lower."),
            ("How do I keep a plugin where it is?", "Right-click, Lock position. It keeps its load order number, whatever you add, remove or move. It holds the number, not its neighbours, so the plugins around it can change. A padlock marks it."),
            ("How do I keep a plugin at the bottom?", "Right-click, Anchor to bottom. The last one you anchor goes lowest, and you can drag anchored plugins to change their order. New plugins go above them. Plugins that need it come along, marked with a fainter anchor."),
            ("What does the bottom mean for an ESM?", "The end of the ESM list. ESPs still come after it."),
            ("Why did my locked plugin move?", "It needs a plugin that sits lower, or there aren't enough plugins above it. Its padlock turns red, and hovering it tells you which."),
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
