//! The Mods page's FAQ tab (#6707), which is its help too: an entry for every tab, button and
//! menu, with a search. The topics fold out under their headings, those that belong together in a
//! group that folds as well (`CONTENTS`). Only words: what the launcher does, how to do it, and why.

use crate::builtin::title;
use crate::theme;
use eframe::egui::{self, RichText};

/// A topic: its heading, the line under it while it is closed, and its questions with answers.
type Topic = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

const TOPICS: &[Topic] = &[
    (
        "New to this? Start here",
        "From nothing to a modded game, one step at a time.",
        &[
            ("1. Get a mod.", "Most are on Nexus Mods. The button is in the Resources tab. Start with one or two, not fifty."),
            ("2. Install it.", "Drop the file you downloaded on the mod list. Don't unpack it first. If the mod has choices, a window asks you."),
            ("3. Look for red.", "In the Plugins tab, a red line under a plugin says what it needs. Install that too, or turn the plugin off."),
            ("4. Press Sort.", "It puts your mods in a sensible order and shows what it would change first. You can say no to any of it."),
            ("5. Press Play.", "Your lists are saved and the game starts with them. Play a little before you add more, so you know which mod did what."),
            ("Can I break my game?", "No. The original game's folder is only read. Turn a mod off and its changes are gone. Saves are the one thing to be careful with: back one up before a big change."),
            ("What if it goes wrong?", "Restore, over the mod list, goes back to a list you backed up. Sort makes a backup by itself every time."),
        ],
    ),
    (
        "What every tab does",
        "The tabs on the right, from Plugins to Log.",
        &[
            ("Plugins", "Your load order: every plugin, in the order the game reads them. Tick one to turn it on, drag it to move it, right-click it for more. Origin says which mod it's from. If something is wrong with a plugin, it says so under its name."),
            ("Conflicts", "Which mods have the same file, and whose is used. Right-click one for Resolve, which compares the two side by side, or Acknowledge, which hides it."),
            ("Overwrite", "Files that don't belong to any mod. It's usually empty."),
            ("Downloads", "What came from Nexus, and a copy of every archive you installed, so you can install it again. It also has the buttons that connect the launcher to Nexus."),
            ("Saves", "Your saves. The one you pick is the one Continue loads. Right-click one to back it up, restore it, clean it or delete it."),
            ("Tools", "Programs of your own, such as an archive tool. Add a tool picks one, and Run starts it. xEdit opens with the plugins in your list. Other programs see the original game's Data folder, not your mods."),
            ("Profile", "Lists with a name, one for each playthrough. Add, load, duplicate, rename or delete them here."),
            ("FAQ", "This page. Type in the box at the top to find something."),
            ("Resources", "Links to useful pages, with room for your own, and the plugins NVForever has built in, with what each one does."),
            ("Log", "What was done, how long it took and what went wrong. Print saves it as a text file, for when you ask someone for help."),
        ],
    ),
    (
        "What every button does",
        "The buttons above and below the mod list.",
        &[
            ("Save", "Saves the open profile's mod list and load order. Without a profile it saves the launcher's own."),
            ("Apply", "Saves both lists for the game to use. Play does this by itself."),
            ("Refresh", "Looks at the mods folder again. Use it after you put something there by hand."),
            ("Tools", "Everything you do to the list: install, make an empty mod or a separator, group the selected mods, collapse the separators, turn every mod on or off, look for updates, open Top Model or xEdit, and save the list as a spreadsheet."),
            ("Folders", "Opens one of the folders: mods, downloads, saves, screenshots, logs, settings, the game's and NVForever's own."),
            ("Config", "At the right over the plugin list and the conflicts, and at the top right of Top Model. Everything you decided there, in one place: switch things on or off, save it all as a set, and swap sets. It has a topic of its own below."),
            ("Sort", "Puts mods and plugins in order by what they are. The one in the Plugins tab does only the plugins. It has a topic of its own below."),
            ("Back up and Restore", "Back up keeps a dated copy of the mod list and the load order. Restore goes back to one, and sets how many are kept. The mods' files aren't copied."),
            ("Clear shader cache", "Throws away the shaders the game keeps, so it makes them again. See When something goes wrong."),
            ("Colour tags", "Shows each kind of tag in a colour. Right-click a tag in the Tags box to change its colour."),
            ("Compact", "Thin rows, icons at the left and a slim Play bar, to fit more on the screen."),
            ("The search box and the list beside it", "The box finds mods by name, tag and note. The list shows only some mods: those with conflicts, with an update, with a function issue, or with a certain tag."),
            ("Install mod", "Picks an archive to install. Dropping it on the list does the same."),
            ("Find new files", "Looks in the original game's Data folder for files that a tool or a mod's own installer left there, and makes a mod from them. The launcher remembers what was there before, so only new ones are shown."),
            ("xEdit", "Over the plugin list, and in the Tools menu. Opens xEdit with every plugin that is on. It has three topics of its own below: what it is, how to use it, and what to watch out for."),
            ("xPatch", "Over the plugin list, beside xFix. Makes a patch for what order can't fix. It has a topic of its own below."),
            ("xFix", "Over the plugin list, beside xEdit. Takes a missing mod out of a plugin that still asks for it. It has a topic of its own below."),
            ("New empty mod", "In the Tools menu. A folder with a name, for files you put in by hand. It starts off."),
            ("Export list", "In the Tools menu. Every mod with its version, tags, conflicts and notes, as a spreadsheet."),
        ],
    ),
    (
        "What right-clicking does",
        "The menus on mods, separators and plugins.",
        &[
            ("On a mod", "Turn the selected mods on or off, rename, delete, open its folder, move it to the top or the bottom, lock it, put it in a group, add a note or tags, show only its plugins or conflicts, and everything about its page on Nexus."),
            ("On a separator", "Collapse it, rename it, give it a colour, or remove it. The mods under it stay."),
            ("On a group", "Collapse it, rename it, turn its mods on or off, or disband it. Disbanding takes the heading away and leaves the mods where they are."),
            ("On a plugin", "Turn the selected plugins on or off, lock its number, anchor it to the bottom, or open the folder it's in."),
            ("On a column's heading", "Choose the columns, fit them to what's in them, or put the first ones back."),
            ("On a conflict", "Resolve it, acknowledge it, or copy the paths of its files."),
            ("On a save", "Back it up, restore it, clean it or delete it."),
            ("On one of your own links", "Change it or remove it."),
        ],
    ),
    (
        "The mod list",
        "Moving, selecting, grouping and finding mods.",
        &[
            ("Which mod wins when two have the same file?", "The lower one. The Load Order column says the same thing in numbers: a higher number sits lower and wins."),
            ("How do I move a mod?", "Drag it. Right-click has Move to top, Move to bottom and Undo last drag."),
            ("How do I select several mods?", "Ctrl+click adds one, Shift+click selects a range. Then right-click to turn them all on or off, or to remove them."),
            ("How do I rename a mod?", "Double-click its name."),
            ("How do I keep a note on a mod?", "Double-click its row in the Notes column, or right-click, Note. Wrap notes, in the right-click menu, shows long ones whole."),
            ("How do I group mods?", "Select them, right-click, Add to group. The heading is the mod you selected first, or a name you type. Click its arrow to collapse it and drag it to move them all. Drop a mod between two of a group and it joins; drag one out and it leaves. Disband group, in the heading's right-click menu, takes the heading away."),
            ("Does grouping change my game?", "Only if the mods weren't next to each other. They have to be, and a mod's place decides whose files the game uses. The box says so first if that would change anything."),
            ("What is a separator, then?", "A bigger heading: everything below it is under it, up to the next one. Tools, New separator makes one. Drag it and all its mods go with it, groups too. Double-click it to rename it, and right-click it for a colour."),
            ("How do I keep a mod where it is?", "Right-click, Lock position. It keeps its place when you move others, and can't be dragged until you unlock it. A padlock marks it."),
            ("How do I find a mod?", "Ctrl+F goes to the search box. It looks at names, tags and notes. The list beside it shows only some mods, such as those with conflicts, function issues or a certain tag."),
            ("Where do the tags come from?", "The launcher works them out from the mod's files, and from its plugins for weather, lighting and patches. Right-click, Tags to use your own instead."),
            ("Which mod is a plugin from?", "Click the plugin. Its mod lights up in the list. The other way round: right-click the mod, Show only its plugins."),
            ("What is Overwrite, at the bottom of the list?", "A holding place for files that don't belong to any mod, such as what a tool made. The game doesn't read it and doesn't write to it, so it's usually empty. Make a mod from it turns what's there into a mod in your list."),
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
            ("How do I see the list by name, or by another column?", "Click a heading. Click again to reverse it, and a third time to go back. Sorting only changes what you see, never the order the game uses, so mods can't be dragged while it's on. To change the real order, drag mods or use Sort."),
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
            ("Can I do several at once?", "Yes. Select them, right-click one, Fetch mod names. You see every new name before anything is renamed. Mods without a Nexus ID are left out."),
            ("Does a new name break anything?", "No. The mod keeps its place in the list, note, tags, version and update checks. Close the game first: mods can't be renamed while it runs."),
            ("Why is there a file's name after the mod's?", "You have more than one file from that page, or it's an extra from it. The file's name tells them apart."),
            ("What is the + in the Nexus ID column?", "That mod has no Nexus ID. Double-click the +, or right-click, Set Nexus ID or page. Type the number or paste the address of its page on Nexus. Its name and author can be fetched then, and Open on Nexus works."),
            ("What if I made the mod myself?", "Press Homebrew mod in the same box, and the column says Homebrew. If you selected several, it marks them all."),
            ("What if a mod isn't on Nexus?", "Paste the address of its page in the same box, whatever site it's on. The column shows the site, and right-clicking the mod opens the page."),
            ("Can I change a Nexus ID?", "One you set, yes: double-click it. Leave the box empty to remove it. One from a download's name can't be changed."),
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
            ("How do I use Mod Manager Download?", "In the Downloads tab, open Nexus and press Open its links here, then Connect. After that, the button on a New Vegas mod's page downloads into that tab."),
            ("Will my other mod manager lose its links?", "Only for New Vegas. Links for other games still go to the program that had them, and Give them back undoes the change."),
            ("Why does it need a key?", "Nexus only hands downloads to a program that has a key from your account. It stays on this PC and only ever goes to Nexus. Disconnect deletes it here."),
            ("Why does a page open instead of a download?", "Only Nexus Premium accounts can download straight from the launcher. Without it, press Slow Download on the page and the file comes here."),
            ("Why is a mod's Update empty?", "The launcher can't tell which file it is. That's so for mods you made, ones from other sites, and ones you set the Nexus ID of yourself."),
        ],
    ),
    (
        "When something goes wrong",
        "Crashes, stutter, and things that look wrong.",
        &[
            ("The game crashes.", "Turn off the last mod you added and try again. If that was it, look at its page for something it needs. The Log tab has what went wrong."),
            ("It crashed in the graphics driver.", "The launcher tells you when that happens, and offers to clear the shader cache. If it keeps happening, update the driver."),
            ("What is the shader cache?", "Small programs for your graphics card. The game makes them once and keeps them, so it runs smoothly from then on. Now and then a kept one is bad."),
            ("What happens when I clear it?", "The next start is slower, and it may stutter for the first few minutes while they're made again. Saves, mods and settings aren't touched. Your graphics driver has a cache of its own, which stays."),
            ("It stutters after an update.", "That's normal for the first minutes: the shaders are being made again."),
            ("A mod does nothing.", "See that it's on, that its plugin is on, and that nothing is red. The Functions column says when NVForever can't do something it needs yet."),
            ("Something looks wrong or is the wrong colour.", "Open Top Model, search for it, and see which mod's copy is used. Try another."),
            ("A big red exclamation mark, or something invisible.", "A model or texture is missing. A mod needs another one, or it isn't installed whole. Install it again."),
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
            ("Can the launcher do this for me?", "Yes. Sort follows the same reasons, and shows you each one."),
        ],
    ),
    (
        "Config",
        "Your choices in one place, saved as sets, and swapped.",
        &[
            ("What is it?", "A button that opens everything you decided on the open tab: Sort's rules, which mod beats which, locks and anchors, or the conflicts you acknowledged. It's at the right, over the plugin list and over the conflicts. Top Model has its own, at its top right, for hidden files and model edits."),
            ("What is a set?", "All of those choices under a name. Save one, change things, save another, and swap between them. The first time you open Config, what you had is saved as My choices, so you can always go back."),
            ("What happens when I use another set?", "For your lists, its rules, answers, locks and anchors take the place of the ones you have. A backup is made first. Then press Rerun Sort, which shows what would move before it does anything. In Top Model you see how many files would be hidden or brought back first, and Undo takes it back."),
            ("Can I share a set?", "Yes. Export saves it as a file to send to someone. Import adds a file somebody gave you, and nothing changes until you press Use beside it. Answers about mods you don't have do nothing."),
            ("What are Your answers?", "Which of two mods wins, because you said so. Change a tick in Sort and it's kept here, or add one yourself. They come before every rule. Take the tick off one to try without it, or remove it."),
            ("Does a set hold my mod list?", "No, only how it's sorted. For the list itself use Back up, or a profile."),
            ("Are changed models in a set?", "No. Those are files in your mods. Config lists them under Model edits, and each can be put back by itself."),
        ],
    ),
    (
        "xPatch",
        "A patch for what order can't fix, made for you.",
        &[
            ("What is it for?", "Two mods can each change something the other leaves alone, on the same gun or the same person. Whichever is lower puts the other's change back, so no order keeps both. xPatch makes a small plugin below them that has both."),
            ("How do I use it?", "Sort first. Then press xPatch over the plugin list. It shows what it can settle by itself, and lists the pairs of mods that want different things. Click the mod that wins, or press Look and pick value by value. Then press Write."),
            ("What does it settle by itself?", "A value that only one mod changed. Lists that several mods added to, such as what a shop sells. Fields where two mods changed different numbers. And where a mod disagrees with a big bug-fix patch such as YUP, the mod wins."),
            ("What if I don't answer?", "It stays as your load order has it now. You can write the patch with questions open, and answer later."),
            ("Does it change my mods?", "No. The patch is a plugin of its own, in a mod of its own. Turn it off and everything is as before."),
            ("One big patch, or one for each pair?", "Either. Only this pair, in a pair's line, makes a patch for those two. If a third mod changes the same thing, its change is in there too, so the patches never undo each other."),
            ("Can it go into a patch I already have?", "Yes. Pick yours in the list beside goes into. It only adds records you don't have there yet, so your own work stays. When you run it again, it replaces only what it wrote itself. xFix can put the old version back."),
            ("Where does it sit in the load order?", "Below your mods and just above the patches you made yourself, so yours keep the last word. For that, your own patches have to be last in the list, or anchored."),
            ("I changed my mods. Now what?", "Press xPatch again and write it anew. Your answers are remembered, so it only asks about what's new."),
            ("What does it leave alone?", "Landscape, the paths people walk, scripts, quests and dialogue. Those can't be mixed safely. It says how many there are, and the lower mod's is used."),
        ],
    ),
    (
        "xFind",
        "From a thing in the game straight to its place in xEdit.",
        &[
            ("What is it?", "Something in the game looks wrong, and you want to see it in xEdit without hunting for it. xFind opens xEdit at that thing."),
            ("How do I use it?", "Tick Test engine before you press Play. In the game, open the console, click the thing and type xfind. The launcher opens xEdit and goes to it. With a long list xEdit takes a minute to load, once."),
            ("What about the next thing?", "Just click it. While xEdit is open, whatever you click in the console is found there too. Type xfind off to stop."),
            ("Does it switch to xEdit for me?", "No. It works in the background, so the game keeps the screen. Use Alt+Tab when you want to look."),
            ("Can I save in xEdit while I play?", "Not into your mods. Your changes wait, and the launcher asks what to keep once the game is closed."),
            ("It says the thing is in no plugin", "It was made while you played, such as something dropped or spawned. xEdit only knows what's in plugins."),
        ],
    ),
    (
        "Sort",
        "How it decides, what it leaves alone, and how to change its rules.",
        &[
            ("What does it do?", "It puts the mod list and the load order in order by what each mod is. Before anything moves, you see where the game would use a different mod than now, and why. Untick a line to leave it as it is. A tick you change is remembered, so you answer once."),
            ("How does it know what a mod is?", "By its tags. The launcher works those out from the mod's files and plugins: texture, model, script, weather, lighting, patch, fixes. Right-click a mod, Tags, if it got one wrong. Yours always count over the launcher's."),
            ("What decides who wins?", "What a mod is for. A patch beats what it patches, weather beats textures, and everything beats a big bug-fix patch such as YUP, which goes first so other mods can build on it. Whether it holds textures or models doesn't, because either can be right."),
            ("What does it check in plugins?", "What each one really changes. A plugin copies a whole record to change one thing in it, so everything it left alone can still put the original back over another mod's change. Sort counts how many changes each order would lose, says so under the line, and goes for the order that loses fewer."),
            ("Two plugins clash, but Sort says nothing. Why?", "Then no changes are lost as they are. Many clashes are only two mods with the same value."),
            ("Can order fix everything?", "No. When two plugins each change something the other leaves alone, one of them loses whichever way round they go. xPatch, over the plugin list, makes a patch that has both."),
            ("Which rule never bends?", "A plugin goes below every plugin it needs. The game leaves it out otherwise."),
            ("Why are some lines not ticked?", "A small mod loses to a much bigger one there. A mod for one gun is often meant to win over a pack for all of them, but only you know. Tick it if so."),
            ("Does it mess up my separators?", "No. Every mod stays under its own, and a group stays together. If you have none, Group by kind makes one for each kind."),
            ("What about locked and anchored plugins?", "They stay where you hold them. If a lock can't keep its number, the box says why."),
            ("Can I change the rules?", "Yes. Press Config, over the plugin list or in the Sort box. Turn a rule off, move a kind up or down, take one out, or add a tag of your own. Defaults puts ours back."),
            ("Can I go back?", "Yes. It makes a backup first, every time. Restore has it."),
            ("Is it always right?", "No. It's a tool, not a bible. It knows kinds of mods, not single ones. If a mod's page says where it goes, do that."),
            ("Why not LOOT?", "Its rules for New Vegas are old, and it moves things without telling you what changes in your game."),
        ],
    ),
    (
        "xEdit",
        "Looking inside plugins, and making patches.",
        &[
            ("What is it?", "A free program, not part of NVForever, that shows what every plugin changes, side by side. It can remove a floating object, fix a level list, or make a patch that settles which mod gets its way. The New Vegas version is called FNVEdit, and it's on Nexus."),
            ("How do I open it?", "Press xEdit over the plugin list. The first time, you pick FNVEdit.exe. It opens with every plugin that is on, in your order. After that it's one press."),
            ("Can I open the thing I'm looking at in the game?", "Yes. That's xFind, which has a topic of its own beside this one."),
            ("Can I break my mods with it?", "Not while it's open. It works on copies. When you close it, you see what changed and pick what to save. The old version of anything you replace is kept in the xedit folder, beside your settings."),
            ("Where does a new patch go?", "Into a mod of its own, switched on, with its plugin last in the list. You can rename it or turn it off like any other mod."),
            ("I changed one of the game's own files", "It's saved as a mod, and the game uses that one. The game's folder is never changed."),
            ("The game was still open when I closed xEdit", "Your changes wait. The launcher says that the game is open, and its Save button works once you've closed it. The game reads plugins when it starts, so you see the change the next time you play."),
            ("I pressed Not now", "Nothing is lost. Press xEdit again, and you're asked first."),
            ("Can it show models and textures?", "No, only what is in the plugins. Use Top Model for models and textures."),
        ],
    ),
    (
        "xEdit, step by step",
        "Making a patch, settling a conflict, removing a floating object, and fixing a level list.",
        &[
            ("What am I looking at?", "On the left is every plugin, in your order. Open one with its arrow to see what it changes, sorted by kind. Click a thing and the right side shows it with a column for each plugin that changes it. The game's own is on the left, and the column furthest right is the one the game uses."),
            ("What do the colours mean?", "Red is a conflict. Yellow is a change that nobody disagrees with. The Legend button, at the top right, explains the rest."),
            ("When should I start patching?", "Last. Build your list as far as you can and play it first. Every mod you take out later can break a patch you've made."),
            ("Where do I make my changes?", "In a patch of your own, if you can. A mod's update can't undo it, and turning it off undoes all of it. You can also change a mod's own plugin. That's quick and takes no extra place in your list, but the mod's next update wipes it out."),
            ("Make a patch: 1. Find the thing.", "At the top left are two boxes, FormID and Editor ID. Type or paste into one and press Enter. Or open the plugins on the left and look."),
            ("Make a patch: 2. Copy it.", "In the plugin that wins, right-click the thing on the left and choose Copy as override into. Scroll to the bottom, tick <new file>.esp and give it a name, such as My patch. Next time, tick My patch instead."),
            ("Which new file do I pick?", "Only the plain <new file>.esp. The kinds with ESM make a master file. Those load above ordinary plugins, so a patch made that way loses to the mods it should fix."),
            ("Make a patch: 3. Change your copy.", "Your patch is now the column furthest right. Drag a value into it from another column, or right-click a value there and choose Edit. The first time, a box asks if you're sure. That's normal."),
            ("Make a patch: 4. Close xEdit.", "It asks which files to save. Leave your patch ticked. Then the launcher asks what to keep, and only after that does anything reach your mods."),
            ("Settle a conflict between two mods", "Keep the values that make each mod worth having. Where a mod has something you don't want, put the game's own value back: drag it over from FalloutNV.esm's column. If your bug-fix patch changed that value, use the bug-fix patch's column instead, or the bug comes back."),
            ("Get rid of a floating object: 1. Get its number.", "In the game, open the console with the key under Esc and click the object. Write down the FormID it shows. Its first two digits are the plugin's place in your list, so use the number before you change the order."),
            ("Get rid of a floating object: 2. Switch it off.", "Close the game and open xEdit. Put the number in the FormID box and press Enter. Copy it into your patch. In your column, right-click Record Flags, near the top, choose Edit and tick Initially Disabled."),
            ("Why not just delete it?", "The game can crash when another mod or a script looks for something that was deleted. Switched off, it's still there, but nobody sees it."),
            ("Is it one object or all of them?", "A thing placed in the world is a reference, and changing it changes only that one. What it's made from is the base, and changing that changes every one in the game. The number from the console is the reference."),
            ("Fix a level list", "These decide what shops sell and what people carry. When two mods add to the same list, only the last one counts. Copy the winner into your patch. Then drag the missing lines from the other columns onto Leveled List Entries in yours."),
            ("Should I use Create Merged Patch?", "Better not. xEdit's own makers no longer support it, and it can't know what you want. A few lists done by hand are safer."),
            ("See only the conflicts", "Right-click the list on the left and choose Apply Filter to show Conflicts. It can take a while. Remove Filter brings everything back. On the right, right-click and choose Hide no conflict and empty rows for a shorter view."),
            ("Do I need to fix every conflict?", "No. Most are one mod changing another on purpose. Fix what you can see or feel in the game, and leave the rest."),
            ("Where does my patch go in the list?", "Below everything it patches. If a mod you add later changes the same thing, the lower one wins again, so keep the patch low. Right-click it, Anchor to bottom does that."),
        ],
    ),
    (
        "xEdit: what to watch out for",
        "Masters, broken patches, what never to mix, and how to undo it.",
        &[
            ("xEdit asks to add a master. Yes or no?", "Look at which file it's for. For a patch of your own, yes: it needs the mods it copies from. For somebody's mod, stop and say no. Yes ties that mod to the other one, and if you ever remove the other one, this mod stops loading."),
            ("What is a master?", "A plugin that another one is built on. If it's missing, turned off or too low in the list, the game leaves out every plugin that needs it, and the launcher shows them in red."),
            ("I said yes by mistake. Now a mod needs another one.", "Put the clean version back. Find the mod in the Downloads tab and install it again under the same name, or get it from its page again. You don't have to delete anything first: the old files are swapped out whole, and its place in the list, note and tags stay."),
            ("My patch is red, or the game leaves it out.", "A mod it copied from is gone or off, and xEdit can't open it like that. If you still want that mod, turn it on again. If not, press xFix beside xEdit and pick the patch: it takes out what came from that mod and keeps the rest."),
            ("One patch or several?", "Either works. One patch can hold changes for many mods and takes one place out of 255. But it stops loading when any of them goes. Put the mods you're sure of together, and give one you may remove a patch of its own."),
            ("What should I never mix?", "Navmesh, the hidden map that people walk by, and landscape, the ground itself. Two mods' versions can't be blended by hand. Pick one mod to win the whole record, then go there in the game and look."),
            ("What does a bad edit look like?", "Some crash the game. Others only look wrong, such as a gap or a hard line in the ground. Change a few things, then play a little, so you know which one did it."),
            ("How do I see if my patch is sound?", "Right-click it in xEdit and choose Check for Errors. The Messages tab says what it found. Errors that were in the mod before you copied it are the mod's own."),
            ("How do I undo everything?", "Turn your patch off, and it's as if it was never there. If you changed a mod's own plugin, the old one is in the xedit folder, beside your settings, under backups: copy it over the new one. Installing the mod again does the same."),
        ],
    ),
    (
        "xFix",
        "Taking a mod you removed out of a patch that still needs it.",
        &[
            ("What is it for?", "A plugin lists the plugins it's built on, its masters. When one of them is gone, the game leaves the plugin out, even if only a small part of it was about that mod. xFix takes that part out, so the rest works again."),
            ("How do I use it?", "Press xFix over the plugin list, or right-click a plugin and choose xFix. Plugins that need something you don't have are at the top. Pick one, and the missing masters are ticked already. Look at what goes, then press Fix it."),
            ("What does it take out?", "Changes to the missing mod's things, things placed in the world from it, and its entries in lists, such as an item in a shop. A single field that pointed at it is left empty. The box lists every one of them before anything changes."),
            ("Something is left empty. Is that bad?", "Mostly not. An empty sound is silent, and an empty model shows nothing. If a thing looks or acts wrong afterwards, open it in xEdit and set the field to something you have."),
            ("When should I not use it?", "When the mod is only turned off and you still want it: turn it on. And when the plugin is an add-on for the missing mod, little is left of it. Turn the add-on off instead."),
            ("What about a master nothing uses?", "Some plugins list masters they don't need. Tick it, and it goes without losing anything, and the plugin no longer needs that mod."),
            ("Can I put it back?", "Yes. Open xFix, open What xFix and xPatch did before, and press Put back. Do again brings the change back. Both versions are kept in the edits folder, beside your settings."),
            ("It says this one can't be fixed here", "The plugin has something in it that xFix can't read, so it changes nothing rather than guess. Turn the missing mod on again and take it out in xEdit: remove what came from it, then right-click the plugin and choose Clean Masters."),
        ],
    ),
    (
        "Changing a model",
        "Fixing a model in Top Model, NifSkope or Outfit Studio, and putting it back.",
        &[
            ("How do I start?", "Open Top Model, find the model, and press NifSkope or BodySlide under the copy you want to change. The first time, you're asked how you want to do it."),
            ("What can I do in Top Model?", "Hide a piece, swap a texture for another one you have, and move or size a piece. The picture changes as you go. Nothing reaches your mod until you press Save."),
            ("When do I need NifSkope?", "For anything else inside a model. It's a free program. Tell the launcher where NifSkope.exe is, or press Get it. The launcher opens a copy of the model in it, with its textures."),
            ("What is the BodySlide button for?", "It opens the model in Outfit Studio, which comes with BodySlide. There you push and pull the shape, for clipping or a body that doesn't fit. Building bodies from sliders isn't in the launcher yet."),
            ("How do I get my changes back into the game?", "Save in the program over the same file, not under a new name. Come back to Top Model and press Use my changes. If you closed the launcher meanwhile, open Top Model again and it's still waiting."),
            ("How do I undo it?", "Press Config, at the top right of Top Model, and open Model edits. Every model you changed is there, with a Put back button. Do again brings your change back. Both versions are kept in the edits folder, beside your settings."),
            ("Where does the change go?", "Into the mod the copy is from. If the model is in an archive, it becomes a file of that mod, and the archive isn't touched. A model of the game itself goes into a mod called Top Model edits."),
            ("What if I update the mod?", "The update brings its own model, so your change is gone. Make it again, or keep the changed model in a mod of your own that sits lower in the list."),
            ("How do I stop being asked?", "Tick Always do it this way. To change it, press Config, open Model edits and pick from the list beside the program's name."),
            ("Why can't I move a piece of armour?", "It's worn, so the skeleton decides where it is. Change its shape in Outfit Studio instead."),
            ("Outfit Studio says it can't load a skeleton", "BodySlide is set up for another game. Open its Settings, pick Fallout New Vegas, and try again."),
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
            ("What is Top Model?", "It shows two mods' models or textures side by side, so you can pick the one that looks better."),
            ("How do I open it?", "The button in the Conflicts tab, or Tools, Top Model. Right-click a conflict and choose Resolve to see only that one."),
            ("How do I pick one?", "Press Use this one under the copy you want. The game uses it from then on, wherever the mod is in your list. Keep this one, or Enter, changes nothing and goes to the next file. The arrow keys go up and down the list."),
            ("Can I hide just one thing?", "Yes. Find it under Conflicts or All files, and press Hide under its picture. The next mod's copy is used then, or the game's own. If there is no other, you're asked first. Bring back is in the same place."),
            ("What happens to the other copy?", "It gets .hidden after its name, so the game ignores it. Nothing is deleted. Undo and Undo all bring it back, even weeks later, and Redo hides it again."),
            ("Why is Undo grey when files are hidden?", "Undo only knows what you did in Top Model. For anything hidden another way, press Config at the top right and open Hidden files. It lists every hidden model and texture by mod, and brings back one mod's files or all of them."),
            ("Can I use one mod for everything?", "Yes. Pick it in the list of mods at the top, then press Use it for all, with the mod's name on the button. The buttons beside it do the same for the mods it overlaps with."),
            ("What does All files show?", "Every model and texture, by folder or by search: from all your mods, on or off, and from the game itself. You can press Use this one here too, even for a file you've already been through, or to go back to the game's own copy."),
            ("Can I turn a model round?", "Yes. Drag it to turn, scroll to zoom, and double-click to reset. When there are two, both turn together so you can compare the same side."),
            ("Does a model look exactly like it does in the game?", "Nearly. The launcher draws it with the textures you use now, but without reflections, moving parts or effects. Tick Draw it the way the game does to see it properly. That takes about 4 seconds, and you can't turn it."),
            ("What does 1 texture missing mean?", "The model asks for a texture that neither your mods nor the game have, so that part is grey here. Point at the words to see its name. Often the mod needs another mod, or didn't install fully."),
            ("Why is a picture empty?", "It may be a skeleton, glass or an effect: something you can't see by itself."),
            ("Why did my conflict count go down after using it?", "The game ignores a copy that Top Model hides, so it's no longer a conflict."),
        ],
    ),
];

/// How the page is laid out: a topic, by its name and what it is called here, or a group with its
/// name, the line under it while it is closed, and what is in it.
enum Node {
    Topic(&'static str, &'static str),
    Group(&'static str, &'static str, &'static [Node]),
}
use Node::{Group, Topic as One};

/// The first is where a new player starts. The rest is in the order of the alphabet, in the groups
/// too, but for steps that follow each other.
const CONTENTS: &[Node] = &[
    One("New to this? Start here", "New to this? Start here"),
    Group("Buttons, tabs and menus", "What each one does, by name.", &[One("What every button does", "Buttons"), One("What right-clicking does", "Right-click menus"), One("What every tab does", "Tabs")]),
    One("Config", "Config"),
    Group("Installing and updating", "Adding mods, keeping them current, backups and profiles.", &[One("Installing, backups and profiles", "Installing, backups and profiles"), One("Mod names, Nexus IDs and pages", "Mod names, Nexus IDs and pages"), One("Updates and downloads from Nexus", "Updates and downloads from Nexus")]),
    Group("Mod list", "Moving and grouping mods, and what the columns show.", &[One("Columns and views", "Columns and views"), One("The Functions column", "Functions column"), One("The mod list", "Moving, selecting, grouping and finding")]),
    Group("Plugins", "ESM and ESP, the load order, and Sort.", &[One("Plugins: ESM, ESP and the limit", "ESM, ESP and the limit"), One("Load order: what goes where, and why", "Load order: what goes where, and why"), One("Sort", "Sort")]),
    One("Saves and the Save Cleaner", "Saves"),
    Group(
        "Tools",
        "Top Model, xEdit, xFind, xFix and xPatch.",
        &[
            Group("Top Model", "Models and textures: picking by eye, and changing them.", &[One("Changing a model", "Changing a model"), One("Conflicts and Top Model", "Conflicts, and picking by eye")]),
            Group("xEdit", "Looking inside plugins, and making patches.", &[One("xEdit", "What it is and how to open it"), One("xEdit, step by step", "Step by step"), One("xEdit: what to watch out for", "What to watch out for")]),
            One("xFind", "xFind"),
            One("xFix", "xFix"),
            One("xPatch", "xPatch"),
        ],
    ),
    One("When something goes wrong", "When something goes wrong"),
];

/// The widest an answer runs, so a line is easy to follow on a wide page.
const WIDEST: f32 = 720.0;

/// Whether every word typed is in the question, its answer or its topic.
fn found(words: &[String], topic: &str, question: &str, answer: &str) -> bool {
    let text = format!("{topic} {question} {answer}").to_lowercase();
    words.iter().all(|w| text.contains(w.as_str()))
}

fn entry(ui: &mut egui::Ui, question: &str, answer: &str) {
    ui.add(egui::Label::new(RichText::new(question).strong()).wrap());
    ui.add(egui::Label::new(RichText::new(answer).color(theme::p().text)).wrap());
    ui.add_space(8.0);
}

fn topic(name: &str) -> &'static Topic {
    TOPICS.iter().find(|t| t.0 == name).unwrap_or(&TOPICS[0])
}

/// Every topic in the page's order, with the groups it is in before its name.
fn in_order(nodes: &'static [Node], above: &str, out: &mut Vec<(String, &'static Topic)>) {
    for node in nodes {
        match node {
            One(name, shown) => out.push((format!("{above}{shown}"), topic(name))),
            Group(name, _, inside) => in_order(inside, &format!("{above}{name}: "), out),
        }
    }
}

fn heading(text: &str, deep: bool) -> RichText {
    if deep { RichText::new(text).color(theme::p().accent_text) } else { title(text) }
}

/// Draws the headings and, under an open one, what it has. `deep`: inside a group.
fn contents(ui: &mut egui::Ui, nodes: &'static [Node], deep: bool) {
    for node in nodes {
        let (shown, under) = match node {
            One(name, shown) => (shown, topic(name).1),
            Group(name, under, _) => (name, *under),
        };
        let head = egui::CollapsingHeader::new(heading(shown, deep)).id_salt(("faq", *shown)).show(ui, |ui| match node {
            One(name, _) => {
                ui.set_max_width(ui.available_width().min(WIDEST));
                for &(question, answer) in topic(name).2 {
                    entry(ui, question, answer);
                }
            }
            Group(_, _, inside) => contents(ui, inside, true),
        });
        if head.body_response.is_none() {
            ui.label(RichText::new(under).small().color(theme::p().weak));
        }
        ui.add_space(if deep { 4.0 } else { 8.0 });
    }
}

/// The tab. A topic keeps itself open or closed while the launcher runs. With something typed,
/// only what has those words is shown, open.
pub(crate) fn show(ui: &mut egui::Ui) {
    let id = egui::Id::unique("faq-find");
    let mut find = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_default();
    if ui.add(theme::text_line(&mut find).hint_text("Find help: a button, a word, a question").desired_width(f32::INFINITY)).changed() {
        ui.data_mut(|d| d.insert_temp(id, find.clone()));
    }
    ui.add_space(4.0);
    let words: Vec<String> = find.to_lowercase().split_whitespace().map(str::to_string).collect();
    if !words.is_empty() {
        egui::ScrollArea::vertical().id_salt("faq-found").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(WIDEST));
            let mut none = true;
            let mut topics = Vec::new();
            in_order(CONTENTS, "", &mut topics);
            for (path, (name, _, questions)) in topics {
                let hits: Vec<_> = questions.iter().filter(|(q, a)| found(&words, &format!("{path} {name}"), q, a)).collect();
                if hits.is_empty() {
                    continue;
                }
                none = false;
                ui.label(title(&path));
                ui.add_space(4.0);
                for (question, answer) in hits {
                    entry(ui, question, answer);
                }
            }
            if none {
                ui.label(RichText::new("Nothing has all of those words. Try fewer.").color(theme::p().weak));
            }
        });
        return;
    }
    egui::ScrollArea::vertical().id_salt("faq-tab").auto_shrink([false, false]).show(ui, |ui| {
        contents(ui, CONTENTS, false);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every tab of the Mods page has its entry, by its own name.
    #[test]
    fn every_tab_is_explained() {
        let (_, _, tabs) = TOPICS.iter().find(|t| t.0 == "What every tab does").unwrap();
        for tab in crate::app::mod_tab_names() {
            assert!(tabs.iter().any(|(q, _)| *q == tab), "{tab} has no entry");
        }
    }

    #[test]
    fn every_topic_is_on_the_page_once_and_new_players_start_at_the_top() {
        let mut all = Vec::new();
        in_order(CONTENTS, "", &mut all);
        let mut names: Vec<&str> = all.iter().map(|(_, t)| t.0).collect();
        assert_eq!(names[0], TOPICS[0].0);
        let mut topics: Vec<&str> = TOPICS.iter().map(|t| t.0).collect();
        names.sort_unstable();
        topics.sort_unstable();
        assert_eq!(names, topics);
        // After the first, by the alphabet.
        let heads: Vec<String> = CONTENTS[1..].iter().map(|n| match n { One(_, s) | Group(s, _, _) => s.to_lowercase() }).collect();
        assert!(heads.is_sorted(), "{heads:?}");
        assert!(all.iter().any(|(path, _)| path == "Tools: xEdit: Step by step"));
    }

    #[test]
    fn the_search_goes_by_all_the_words() {
        let words = |s: &str| -> Vec<String> { s.split(' ').map(str::to_string).collect() };
        assert!(found(&words("shader clear"), "T", "Clear shader cache", "It goes."));
        assert!(!found(&words("shader moon"), "T", "Clear shader cache", "It goes."));
    }

    #[test]
    fn every_topic_has_a_name_of_its_own_and_answers() {
        for (i, (name, summary, questions)) in TOPICS.iter().enumerate() {
            assert!(!summary.is_empty() && !questions.is_empty(), "{name}");
            assert!(TOPICS[..i].iter().all(|t| t.0 != *name), "{name} twice");
            assert!(questions.iter().all(|(q, a)| !q.is_empty() && a.ends_with('.')), "{name}");
        }
    }
}
