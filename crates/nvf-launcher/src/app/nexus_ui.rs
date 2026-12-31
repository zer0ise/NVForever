//! Nexus on the Mods page: the look for updates, the Update column's words, the downloads that
//! "Mod Manager Download" hands over, and the two boxes that go with them (the key, and which
//! program Nexus's links open). What is asked of Nexus is in `crate::nexus`.

use super::ask_boxes::{ask_box, small};
use super::*;
use crate::nexus::{self, keep, Account, Known, Link, Named, News, Page as ModPage, Progress};

type Looked = Result<BTreeMap<u32, ModPage>, String>;

/// A look for updates on its thread.
struct Check {
    rx: Receiver<Looked>,
    began: std::time::Instant,
}

type Arrived = Result<(PathBuf, Option<ModPage>), String>;

struct Download {
    link: Link,
    progress: Arc<Progress>,
    rx: Receiver<Arrived>,
    /// Why it ended without an archive. It stays on the page until it is tried again or closed.
    failed: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Key,
    Links,
    Names,
    Number,
}

/// Where a mod is from, as the player gave it: its number on Nexus, its page on another site, or
/// the player, who made it.
#[derive(Clone, Debug, PartialEq, Hash)]
pub(crate) enum Given {
    Number(u32),
    Page(String),
    Homebrew,
}

/// The word for a mod the player made, as the list shows it and as it is kept.
pub(super) const HOMEBREW: &str = "Homebrew";

impl Given {
    pub(super) fn read(text: &str) -> Option<Self> {
        if text.trim().eq_ignore_ascii_case(HOMEBREW) {
            return Some(Self::Homebrew);
        }
        nexus::mod_number(text).map(Self::Number).or_else(|| resources::page_in(text).map(Self::Page))
    }

    /// As it is kept, and typed.
    fn text(&self) -> String {
        match self {
            Self::Number(id) => id.to_string(),
            Self::Page(url) => url.clone(),
            Self::Homebrew => HOMEBREW.into(),
        }
    }
}

/// What the row menu asked for.
pub(super) enum NexusAct {
    Open(String),
    Get(String),
    Skip(String),
    Name(String),
    Number(String),
}

#[derive(Default)]
pub(super) struct Nexus {
    /// Read when the Mods page opens first.
    known: Option<Known>,
    /// By mod: what its page has for the file it came from.
    news: HashMap<String, News>,
    check: Option<Check>,
    ask: Option<Ask>,
    typed: String,
    signing: Option<Receiver<Result<Account, String>>>,
    /// Links that came before there was a key.
    waiting: Vec<Link>,
    downloads: Vec<Download>,
    /// Mods whose names are being asked for, and the names found: each mod's now and its new one.
    naming: Option<(Receiver<Looked>, Vec<String>)>,
    names: Vec<(String, String)>,
    /// Numbers and pages the player gave, by mod. Read with the mods.
    pub(super) given: HashMap<String, Given>,
    /// The mod a number is being asked for, what is typed, and whether its name is fetched then.
    number_for: String,
    number: String,
    number_names: bool,
    /// Whether a key is kept, and what opens Nexus's links now: read when Downloads opens.
    connected: Option<bool>,
    opens: Option<String>,
}

impl Nexus {
    /// The page of mod number `id`, as last seen.
    fn page(&self, id: u32) -> Option<&ModPage> {
        self.known.as_ref()?.pages.get(&id)
    }

    fn skipped(&self, name: &str, file: u64) -> bool {
        self.known.as_ref().is_some_and(|k| k.skipped.get(&name.to_ascii_lowercase()) == Some(&file))
    }

    /// The Update column's word, and its place when the list is sorted by it.
    pub(super) fn word(&self, name: &str) -> Option<(u8, String)> {
        Some(match self.news.get(name)? {
            News::Update(f) if self.skipped(name, f.file_id) => (2, "Skipped".into()),
            News::Update(f) if f.version.is_empty() => (0, "Update".into()),
            News::Update(f) => (0, format!("Update {}", f.version)),
            News::Look => (1, "Old file".into()),
            News::Newest => (3, "Newest".into()),
        })
    }

    pub(super) fn has_update(&self, name: &str) -> bool {
        self.word(name).is_some_and(|(place, _)| place < 2)
    }

    /// Downloads still running.
    pub(super) fn busy(&self) -> usize {
        self.downloads.iter().filter(|d| d.failed.is_none()).count()
    }

    pub(super) fn asks(&self) -> bool {
        self.ask.is_some()
    }
}

/// What the Update column says on hover.
fn tip(news: &News, have: &Named, skipped: bool) -> String {
    let had = if have.version.is_empty() { "an older one".to_string() } else { have.version.clone() };
    match news {
        News::Newest => "You have the newest version of this file.".into(),
        News::Look => "This file is no longer offered on Nexus, and nothing there is clearly its next version. Right-click, Open on Nexus to look.".into(),
        News::Update(f) => {
            let what = format!("{}\nYou have {had}, Nexus has {}.", f.name, if f.version.is_empty() { "a newer one" } else { &f.version });
            if skipped { format!("{what}\nYou chose to skip it. The next version shows again.") } else { format!("{what}\nRight-click, Get the update.") }
        }
    }
}

impl App {
    /// Which file on Nexus a mod is: by the archive it was installed from, else its folder's name.
    pub(super) fn nexus_of(&self, name: &str) -> Option<Named> {
        let archive = self.mod_sources.get(name).and_then(|s| source_file(s)).map(|f| f.rsplit_once('.').map_or(f, |(stem, _)| stem));
        archive.and_then(nexus::named).or_else(|| nexus::named(name)).or_else(|| match self.nexus.given.get(name)? {
            Given::Number(id) => Some(Named::by_number(*id, name)),
            Given::Page(_) | Given::Homebrew => None,
        })
    }

    /// The page the player gave a mod that isn't on Nexus.
    pub(super) fn own_page(&self, name: &str) -> Option<&str> {
        match self.nexus.given.get(name)? {
            Given::Page(url) if self.nexus_of(name).is_none() => Some(url),
            _ => None,
        }
    }

    pub(super) fn homebrew(&self, name: &str) -> bool {
        self.nexus.given.get(name) == Some(&Given::Homebrew)
    }

    /// Whether the player may give this mod its number or page: only when no name says it.
    pub(super) fn may_number(&self, name: &str) -> bool {
        self.nexus.given.contains_key(name) || self.nexus_of(name).is_none()
    }

    /// Its page on Nexus, as last seen.
    pub(super) fn nexus_page(&self, name: &str) -> Option<&ModPage> {
        self.nexus.page(self.nexus_of(name)?.mod_id)
    }

    pub(super) fn update_tip(&self, name: &str) -> String {
        match (self.nexus.news.get(name), self.nexus_of(name)) {
            (Some(news), Some(have)) => {
                let skipped = matches!(news, News::Update(f) if self.nexus.skipped(name, f.file_id));
                tip(news, &have, skipped)
            }
            _ => String::new(),
        }
    }

    /// Works out each mod's news from what is known: after a look, and when the list is read.
    pub(super) fn refresh_news(&mut self) {
        let Some(home) = &self.home else { return };
        let known = self.nexus.known.take().unwrap_or_else(|| Known::read(&home.root));
        self.nexus.news = self
            .mod_rows
            .iter()
            .filter(|r| !r.separator)
            .filter_map(|r| {
                let have = self.nexus_of(&r.name)?;
                Some((r.name.clone(), known.pages.get(&have.mod_id)?.news(&have)?))
            })
            .collect();
        self.nexus.known = Some(known);
    }

    fn write_known(&mut self) {
        let (Some(home), Some(known)) = (&self.home, &self.nexus.known) else { return };
        let wrote = guard_write(&home.root.join(nexus::KNOWN), self.game().as_ref()).map_err(|e| e.to_string()).and_then(|_| known.write(&home.root));
        if let Err(e) = wrote {
            self.message = Some((format!("What Nexus said was not kept: {e}"), true));
        }
    }

    pub(super) fn checking(&self) -> bool {
        self.nexus.check.is_some()
    }

    /// Asks Nexus about every mod that came from there.
    pub(super) fn check_updates(&mut self, ctx: &egui::Context) {
        if self.checking() {
            return;
        }
        let ids: std::collections::BTreeSet<u32> = self.mod_rows.iter().filter(|r| !r.separator).filter_map(|r| self.nexus_of(&r.name)).map(|n| n.mod_id).collect();
        if ids.is_empty() {
            self.message = Some(("None of your mods has a Nexus number in its name or its archive's, so there is nothing to look up.".into(), false));
            return;
        }
        let ids: Vec<u32> = ids.into_iter().collect();
        self.message = Some((format!("Looking up {} mods on Nexus…", ids.len()), false));
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(nexus::look(&ids));
            ctx.request_repaint();
        });
        self.nexus.check = Some(Check { rx, began: std::time::Instant::now() });
    }

    fn after_check(&mut self, began: std::time::Instant, found: Result<BTreeMap<u32, ModPage>, String>) {
        match found {
            Ok(pages) => {
                let n = pages.len();
                if let Some(known) = &mut self.nexus.known {
                    known.checked = backup_stamp();
                    known.pages = pages;
                }
                self.refresh_news();
                self.write_known();
                self.columns.show(ModCol::Update);
                self.save_columns = true;
                let names: Vec<String> = self.nexus.news.keys().cloned().collect();
                let of = |place: u8| names.iter().filter(|n| self.nexus.word(n).is_some_and(|w| w.0 == place)).count();
                let (updates, old) = (of(0), of(1));
                self.log_as(LogKind::Time, &format!("looked up {n} mods on Nexus: {:.1} s, {updates} with an update", began.elapsed().as_secs_f64()));
                let words = match updates {
                    0 => format!("No updates. {} checked.", many(names.len(), "mod")),
                    _ => format!("{} for {} checked. Pick Updates beside the search box to see only those.", many(updates, "update"), many(names.len(), "mod")),
                };
                let old = if old > 0 { format!(" {} no longer offered on Nexus: see Old file in the Update column.", if old == 1 { "1 file is".into() } else { format!("{old} files are") }) } else { String::new() };
                self.message.get_or_insert((words + &old, false));
            }
            Err(e) => {
                self.log_as(LogKind::Error, &format!("looking up mods on Nexus: {e}"));
                self.message = Some((e, true));
            }
        }
    }

    // ---- The row menu ----

    pub(super) fn nexus_menu(&self, ui: &mut egui::Ui, name: &str, act: &mut Option<NexusAct>) {
        ui.separator();
        let mut item = |ui: &mut egui::Ui, text: &str, tip: &str, what: NexusAct| {
            if ui.add(theme::button(theme::Kind::Regular, text)).on_hover_text(tip).clicked() {
                *act = Some(what);
                ui.close();
            }
        };
        if self.may_number(name) {
            let text = if self.nexus.given.contains_key(name) { "Change Nexus ID or page…" } else { "Set Nexus ID or page…" };
            item(ui, text, "Which mod on Nexus this is, its page on another site, or that you made it. Or double-click its Nexus ID.", NexusAct::Number(name.into()));
        }
        if let Some(url) = self.own_page(name) {
            item(ui, &format!("Open on {}", resources::site_of(url)), &format!("Opens the mod's page in your browser.\n{url}"), NexusAct::Open(name.into()));
        }
        // The picked ones that have a number, also when this row is one that has none.
        let (n, left) = (self.to_name(name).len(), self.unnumbered(name));
        if n > 0 {
            let text = if n > 1 { format!("Fetch {n} mod names…") } else { "Fetch mod name…".into() };
            let mut tip = "Gets the mod's name from its page on Nexus, to use in place of its download's name.".to_string();
            if left > 0 {
                tip += &format!("\n{} selected without a Nexus ID: left out.", many(left, "mod"));
            }
            item(ui, &text, &tip, NexusAct::Name(name.into()));
        }
        if self.nexus_of(name).is_none() {
            return;
        }
        if let Some(News::Update(f)) = self.nexus.news.get(name) {
            let skipped = self.nexus.skipped(name, f.file_id);
            if !skipped {
                item(ui, "Get the update", "With Nexus Premium it downloads here. Otherwise its page opens: press Slow Download there.", NexusAct::Get(name.into()));
            }
            item(ui, if skipped { "Stop skipping the update" } else { "Skip this update" }, "Only this version. The next one shows again.", NexusAct::Skip(name.into()));
        }
        item(ui, "Open on Nexus", "Opens the mod's page in your browser.", NexusAct::Open(name.into()));
    }

    pub(super) fn nexus_act(&mut self, act: NexusAct, ctx: &egui::Context) {
        match act {
            NexusAct::Open(name) => {
                if let Some(have) = self.nexus_of(&name) {
                    launch::open_url(&nexus::mod_page(have.mod_id));
                } else if let Some(url) = self.own_page(&name) {
                    launch::open_url(url);
                }
            }
            NexusAct::Number(name) => {
                self.nexus.number = self.nexus.given.get(&name).map(Given::text).unwrap_or_default();
                self.nexus.number_names = !self.running();
                self.nexus.number_for = name;
                self.nexus.ask = Some(Ask::Number);
            }
            NexusAct::Name(name) => self.fetch_names(self.to_name(&name), ctx),
            NexusAct::Get(name) => {
                let (Some(have), Some(News::Update(f))) = (self.nexus_of(&name), self.nexus.news.get(&name)) else { return };
                let (id, file) = (have.mod_id, f.file_id);
                if self.launcher_flag("NexusPremium", false) && self.key().is_some() {
                    self.right_tab = TAB_LIBRARY;
                    self.start_download(Link::direct(id, file), ctx);
                } else {
                    launch::open_url(&nexus::file_page(id, file));
                }
            }
            NexusAct::Skip(name) => {
                let Some(News::Update(f)) = self.nexus.news.get(&name) else { return };
                let (key, file) = (name.to_ascii_lowercase(), f.file_id);
                if let Some(known) = &mut self.nexus.known {
                    if known.skipped.get(&key) == Some(&file) {
                        known.skipped.remove(&key);
                    } else {
                        known.skipped.insert(key, file);
                    }
                }
                self.write_known();
            }
        }
    }

    // ---- Names ----

    /// The mods a click on `name`'s row is about: all picked ones when it is one of them. Only
    /// those from Nexus.
    fn to_name(&self, name: &str) -> Vec<String> {
        let picked = self.mod_selected.contains(name);
        self.mod_rows.iter().filter(|r| !r.separator && if picked { self.mod_selected.contains(&r.name) } else { r.name == name }).filter(|r| self.nexus_of(&r.name).is_some()).map(|r| r.name.clone()).collect()
    }

    /// The mods the Homebrew button is about: `name`, and the ones picked with it that have no
    /// number or page.
    fn to_homebrew(&self, name: &str) -> Vec<String> {
        let picked = self.mod_selected.contains(name);
        let more = self.mod_rows.iter().filter(|r| picked && !r.separator && r.name != name && self.mod_selected.contains(&r.name));
        std::iter::once(name.to_string()).chain(more.filter(|r| self.nexus_of(&r.name).is_none() && !self.nexus.given.contains_key(&r.name)).map(|r| r.name.clone())).collect()
    }

    /// How many of the mods picked with `name` have no number, so no name can be fetched.
    fn unnumbered(&self, name: &str) -> usize {
        if !self.mod_selected.contains(name) {
            return 0;
        }
        self.mod_rows.iter().filter(|r| !r.separator && self.mod_selected.contains(&r.name) && self.nexus_of(&r.name).is_none()).count()
    }

    fn fetch_names(&mut self, names: Vec<String>, ctx: &egui::Context) {
        if self.running() {
            self.message = Some(("The game is running: rename mods after it closes.".into(), true));
            return;
        }
        if self.nexus.naming.is_some() {
            return;
        }
        let ids: std::collections::BTreeSet<u32> = names.iter().filter_map(|n| self.nexus_of(n)).map(|n| n.mod_id).filter(|&id| self.nexus.page(id).is_none()).collect();
        if ids.is_empty() {
            return self.offer_names(&names);
        }
        let ids: Vec<u32> = ids.into_iter().collect();
        self.message = Some(("Asking Nexus…".into(), false));
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(nexus::look(&ids));
            ctx.request_repaint();
        });
        self.nexus.naming = Some((rx, names));
    }

    /// The name Nexus gives the file `have`, when its page is known. `but` is the mod it is for.
    fn title_of(&self, have: &Named, but: &str) -> Option<String> {
        let page = self.nexus.page(have.mod_id)?;
        let alone = !self.mod_rows.iter().filter(|r| !r.separator && r.name != but).filter_map(|r| self.nexus_of(&r.name)).any(|o| o.mod_id == have.mod_id);
        page.title(have, alone)
    }

    fn name_taken(&self, name: &str) -> bool {
        self.mod_rows.iter().any(|r| !r.separator && r.name.eq_ignore_ascii_case(name))
    }

    /// The name for an archive about to be installed, when no mod has it yet.
    pub(super) fn title_for(&self, stem: &str) -> Option<String> {
        self.title_of(&nexus::named(stem)?, "").filter(|t| !self.name_taken(t))
    }

    /// Each mod's new name. One that has its name already, or whose name another mod has even
    /// with the version after it, is left out.
    fn new_names(&self, names: &[String]) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for name in names {
            let Some(have) = self.nexus_of(name) else { continue };
            let Some(title) = self.title_of(&have, name) else { continue };
            if title.eq_ignore_ascii_case(name) {
                continue;
            }
            let free = |t: &str| !self.name_taken(t) && !out.iter().any(|(_, o)| o.eq_ignore_ascii_case(t));
            let versioned = format!("{title} {}", have.version);
            let pick = if free(&title) { Some(title) } else { Some(versioned).filter(|v| !have.version.is_empty() && free(v)) };
            if let Some(new) = pick {
                out.push((name.clone(), new));
            }
        }
        out
    }

    /// One: the Rename box with the name filled in. More: a box that lists them.
    fn offer_names(&mut self, names: &[String]) {
        let mut found = self.new_names(names);
        match found.len() {
            0 => {
                let known = names.iter().filter_map(|n| self.nexus_of(n)).any(|n| self.nexus.page(n.mod_id).is_some());
                self.message = Some(match (known, names.len()) {
                    (true, 1) => ("It has its name from Nexus already, or another mod has that name.".into(), false),
                    (true, _) => ("They have their names from Nexus already.".into(), false),
                    (false, _) => ("Nexus has no page for it any more.".into(), true),
                });
            }
            1 => {
                let (name, new) = found.remove(0);
                self.message = None;
                self.mod_rename = self.mod_rows.iter().position(|r| !r.separator && r.name == name);
                self.mod_rename_text = new;
            }
            _ => {
                self.message = None;
                self.nexus.names = found;
                self.nexus.ask = Some(Ask::Names);
            }
        }
    }

    fn names_box(&mut self, ctx: &egui::Context) {
        let n = self.nexus.names.len();
        let mut answer = (false, false);
        let escape = ask_box(ctx, "box-nexus-names", &format!("Rename {}?", many(n, "mod")), 520.0, |ui| {
            ui.label(small("Their names on Nexus, with the names they have now underneath. Their places in the list, notes and tags stay."));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
                for (old, new) in &self.nexus.names {
                    ui.add(egui::Label::new(new).truncate()).on_hover_text(new);
                    ui.add(egui::Label::new(small(old)).truncate()).on_hover_text(old);
                    ui.add_space(4.0);
                }
            });
            self.box_error_line(ui);
            answer = super::ask_boxes::buttons(ui, "Rename", "Cancel");
        });
        if answer.0 {
            let (mut left, mut why) = (Vec::new(), String::new());
            for (old, new) in std::mem::take(&mut self.nexus.names) {
                let Some(index) = self.mod_rows.iter().position(|r| !r.separator && r.name == old) else { continue };
                self.message = None;
                self.mod_rename_text.clone_from(&new);
                self.rename_mod(index, false);
                // What went wrong, also with one that did get its name.
                if let Some((said, true)) = self.message.take() {
                    why = said;
                }
                if self.mod_rows[index].name != new {
                    left.push((old, new));
                }
            }
            // The list is read once, after the last.
            self.refresh_plugin_notes();
            let done = n - left.len();
            self.box_error = Some(why).filter(|w| !w.is_empty());
            if left.is_empty() {
                self.nexus.ask = None;
                self.message = Some(match self.box_error.take() {
                    Some(why) => (why, true),
                    None => (format!("Renamed {}.", many(done, "mod")), false),
                });
            }
            self.nexus.names = left;
        } else if answer.1 || escape {
            self.nexus.ask = None;
            self.nexus.names.clear();
        }
    }

    fn number_box(&mut self, ctx: &egui::Context) {
        let name = self.nexus.number_for.clone();
        let had = self.nexus.given.contains_key(&name);
        let running = self.running();
        // A page elsewhere has no name to fetch.
        let page = matches!(Given::read(&self.nexus.number), Some(Given::Page(_) | Given::Homebrew));
        let own = self.to_homebrew(&name);
        let mut homebrew = false;
        let mut answer = (false, false);
        let escape = ask_box(ctx, "box-nexus-number", "Nexus ID or page", 500.0, |ui| {
            ui.add(egui::Label::new(small(&name)).truncate());
            ui.add_space(4.0);
            let enter = super::ask_boxes::text_line(ui, "box-nexus-number-text", &mut self.nexus.number, "Its number on Nexus, or the address of its page on any site", f32::INFINITY);
            if had {
                ui.label(small("Leave it empty to remove it."));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(small("Or, if you made it yourself:"));
                let text = if own.len() > 1 { format!("Homebrew: all {} selected", own.len()) } else { "Homebrew mod".into() };
                homebrew = ui.add(theme::button(theme::Kind::Regular, text)).on_hover_text("Your own mod, with no page to open. The Nexus ID column says Homebrew.").clicked();
            });
            ui.add_space(4.0);
            ui.add_enabled(!running && !page, egui::Checkbox::new(&mut self.nexus.number_names, "Fetch its name too")).on_disabled_hover_text(if page { "Only Nexus can be asked for a name." } else { "The game is running: mods can be renamed after it closes." });
            self.box_error_line(ui);
            answer = super::ask_boxes::buttons(ui, "Save", "Cancel");
            answer.0 |= enter;
        });
        if homebrew {
            match own.iter().try_for_each(|n| self.keep_given(n, Some(Given::Homebrew))) {
                Ok(()) => {
                    self.box_error = None;
                    self.nexus.ask = None;
                    self.refresh_news();
                    self.message = Some((format!("Marked {} as Homebrew.", if own.len() > 1 { many(own.len(), "mod") } else { name }), false));
                }
                Err(e) => self.box_error = Some(e),
            }
        } else if answer.0 {
            match self.give_number(&name) {
                Ok(given) => {
                    self.box_error = None;
                    self.nexus.ask = None;
                    self.refresh_news();
                    self.message = Some((match self.nexus.given.get(&name) {
                        Some(Given::Number(_)) => "Nexus ID saved.".into(),
                        Some(Given::Page(url)) => format!("Page saved. Right-click the mod, Open on {}.", resources::site_of(url)),
                        Some(Given::Homebrew) => format!("Marked {name} as Homebrew."),
                        None => "Removed.".into(),
                    }, false));
                    if given && self.nexus.number_names && !running && !page {
                        self.fetch_names(vec![name], ctx);
                    }
                }
                Err(e) => self.box_error = Some(e),
            }
        } else if answer.1 || escape {
            self.nexus.ask = None;
        }
    }

    /// Keeps the typed number or address for mod `name`, or forgets it when nothing is typed (`false`).
    fn give_number(&mut self, name: &str) -> Result<bool, String> {
        let typed = self.nexus.number.trim();
        let given = if typed.is_empty() && self.nexus.given.contains_key(name) { None } else { Some(Given::read(typed).ok_or("That isn't a number or a page's address.")?) };
        let kept = given.is_some();
        self.keep_given(name, given).map(|()| kept)
    }

    fn keep_given(&mut self, name: &str, given: Option<Given>) -> Result<(), String> {
        let Some(home) = &self.home else { return Err("There is no home folder to keep it in.".into()) };
        let path = home.root.join("mod-meta").join(name).join(scan::NEXUS_NUMBER);
        guard_write(&path, self.game().as_ref()).map_err(|e| e.to_string())?;
        let done = match &given {
            Some(g) => std::fs::create_dir_all(path.parent().unwrap_or(&home.root)).and_then(|()| std::fs::write(&path, format!("{}\n", g.text()))),
            None => std::fs::remove_file(&path),
        };
        done.map_err(|e| format!("{}: {e}", path.display()))?;
        match given {
            Some(g) => self.nexus.given.insert(name.to_string(), g),
            None => self.nexus.given.remove(name),
        };
        Ok(())
    }

    /// An update the player skipped stays skipped under the mod's new name.
    pub(super) fn skipped_follows(&mut self, from: &str, to: &str) {
        let Some(known) = &mut self.nexus.known else { return };
        if let Some(file) = known.skipped.remove(&from.to_ascii_lowercase()) {
            known.skipped.insert(to.to_ascii_lowercase(), file);
            self.write_known();
        }
    }

    // ---- Downloads ----

    fn key(&self) -> Option<String> {
        keep::read(&self.home.as_ref()?.root)
    }

    /// A link Nexus handed over, from the command line or another launcher.
    pub(super) fn take_link(&mut self, text: &str, ctx: &egui::Context) {
        let link = match Link::read(text) {
            Ok(link) => link,
            Err(e) => return self.message = Some((e.into(), true)),
        };
        if link.game != nexus::GAME {
            // Another game's: to the program that had these links before.
            let before = ini_get(&self.ini_text, LAUNCHER, "NxmBefore").and_then(|c| nexus::command_for(&c, text.trim()));
            let sent = before.is_some_and(|(program, words)| std::process::Command::new(program).args(words).spawn().is_ok());
            if !sent {
                self.message = Some((format!("That download is for another game ({}). The launcher only takes New Vegas ones.", link.game), true));
            }
            return;
        }
        // An install rewrites the lists from the page's rows, so they are read first.
        if self.page != Page::Mods {
            self.page = Page::Mods;
            self.enter_mods();
        }
        self.right_tab = TAB_LIBRARY;
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.start_download(link, ctx);
    }

    fn start_download(&mut self, link: Link, ctx: &egui::Context) {
        let Some(home) = self.home.clone() else { return };
        if self.nexus.downloads.iter().any(|d| d.failed.is_none() && d.link.file_id == link.file_id) {
            self.message = Some(("That file is downloading already.".into(), false));
            return;
        }
        let Some(key) = self.key() else {
            self.nexus.waiting.push(link);
            self.ask_key();
            return;
        };
        let dir = home.root.join(DOWNLOADS);
        if let Err(e) = guard_write(&dir, self.game().as_ref()) {
            self.message = Some((e.to_string(), true));
            return;
        }
        self.nexus.downloads.retain(|d| d.failed.is_none() || d.link.file_id != link.file_id);
        let progress = Arc::new(Progress::default());
        let (tx, rx) = channel();
        let (theirs, p, c) = (link.clone(), progress.clone(), ctx.clone());
        std::thread::spawn(move || {
            let got = nexus::download(&theirs, &key, &dir, part_path, &p);
            // Its page too, so the launcher knows which of your mods it is the next version of.
            let page = got.is_ok().then(|| nexus::look(&[theirs.mod_id]).ok()?.remove(&theirs.mod_id)).flatten();
            let _ = tx.send(got.map(|path| (path, page)));
            c.request_repaint();
        });
        self.nexus.downloads.push(Download { link, progress, rx, failed: None });
    }

    /// Picks up what ended. Nothing to do costs nothing: no thread, no download, no look.
    pub(super) fn poll_nexus(&mut self, ctx: &egui::Context) {
        use std::sync::mpsc::TryRecvError;
        if let Some(check) = &self.nexus.check {
            let ended = match check.rx.try_recv() {
                Err(TryRecvError::Empty) => None,
                Ok(found) => Some(found),
                Err(TryRecvError::Disconnected) => Some(Err("The update check stopped unexpectedly. Try again.".into())),
            };
            if let Some(found) = ended {
                let began = check.began;
                self.nexus.check = None;
                self.message = None;
                self.after_check(began, found);
            }
        }
        if let Some(rx) = &self.nexus.signing {
            let ended = match rx.try_recv() {
                Err(TryRecvError::Empty) => None,
                Ok(who) => Some(who),
                Err(TryRecvError::Disconnected) => Some(Err("Nexus could not be asked. Try again.".into())),
            };
            if let Some(who) = ended {
                self.nexus.signing = None;
                self.after_signing(who, ctx);
            }
        }
        if let Some((rx, _)) = &self.nexus.naming {
            let ended = match rx.try_recv() {
                Err(TryRecvError::Empty) => None,
                Ok(found) => Some(found),
                Err(TryRecvError::Disconnected) => Some(Err("Nexus could not be asked. Try again.".into())),
            };
            if let Some(found) = ended {
                let names = self.nexus.naming.take().map(|(_, names)| names).unwrap_or_default();
                match found {
                    Ok(pages) => {
                        self.nexus.known.get_or_insert_default().pages.extend(pages);
                        self.refresh_news();
                        self.write_known();
                        self.offer_names(&names);
                    }
                    Err(e) => self.message = Some((e, true)),
                }
            }
        }
        if self.nexus.busy() == 0 {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(200));
        let (mut arrived, mut failed) = (Vec::new(), Vec::new());
        for d in self.nexus.downloads.iter_mut().filter(|d| d.failed.is_none()) {
            let ended = match d.rx.try_recv() {
                Err(TryRecvError::Empty) => continue,
                Ok(ended) => ended,
                Err(TryRecvError::Disconnected) => Err("The download stopped unexpectedly. Try again.".into()),
            };
            match ended {
                Ok((path, page)) => arrived.push((path, page, d.link.mod_id, d.link.file_id)),
                Err(e) => {
                    if e != nexus::STOPPED {
                        failed.push(format!("download of {}: {e}", label(d)));
                    }
                    d.failed = Some(e);
                }
            }
        }
        for line in failed {
            self.log_as(LogKind::Error, &line);
        }
        self.nexus.downloads.retain(|d| d.failed.as_deref() != Some(nexus::STOPPED));
        for (path, page, mod_id, file_id) in arrived {
            self.nexus.downloads.retain(|d| d.link.file_id != file_id);
            self.downloads_list = None;
            if let (Some(page), Some(known)) = (page, &mut self.nexus.known) {
                known.pages.insert(mod_id, page);
                self.refresh_news();
                self.write_known();
            }
            let name = file_label(&path);
            self.log_mod(&format!("downloaded {name}"));
            self.message = Some((format!("Downloaded {name}."), false));
            if self.launcher_flag("InstallDownloads", false) && !self.running() && self.install_refused().is_none() {
                self.begin_install(path);
            }
        }
    }

    /// The Downloads tab's lines about Nexus, over the archives.
    pub(super) fn nexus_lines(&mut self, ui: &mut egui::Ui) {
        let connected = match self.nexus.connected {
            Some(known) => known,
            None => {
                let known = self.key().is_some();
                self.nexus.connected = Some(known);
                known
            }
        };
        let who = ini_get(&self.ini_text, LAUNCHER, "NexusName").filter(|s| !s.is_empty()).unwrap_or_else(|| "your account".into());
        let kind = if self.launcher_flag("NexusPremium", false) { " (Premium)" } else { "" };
        let said = if connected { format!("Connected as {who}{kind}.") } else { "Not connected.".to_string() };
        let ink = if connected { theme::p().good } else { theme::p().weak };
        table::fold(ui, "nexus", "Nexus", RichText::new(&said).color(ink), !connected, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&said).color(ink));
                if connected {
                    if ui.add(table::small_button("Disconnect")).on_hover_text("Deletes the key kept on this PC. Your key on Nexus stays until you delete it there.").clicked() {
                        self.disconnect();
                    }
                } else if ui.add(table::small_button("Connect…")).on_hover_text("For downloads. Checking for updates works without it.").clicked() {
                    self.ask_key();
                }
            });
            ui.horizontal_wrapped(|ui| self.links_button(ui));
            let mut install = self.launcher_flag("InstallDownloads", false);
            if ui.checkbox(&mut install, "Install when downloaded").on_hover_text("Opens the installer as soon as a download from Nexus is here.").changed() {
                self.set_launcher_key("InstallDownloads", if install { "1" } else { "0" });
            }
        });
        let ctx = ui.ctx().clone();
        let (mut again, mut close) = (None, None);
        for (i, d) in self.nexus.downloads.iter().enumerate() {
            let (done, total) = (d.progress.done.load(Ordering::Relaxed), d.progress.total.load(Ordering::Relaxed));
            let how = if total > 0 { format!("{} of {}", byte_size(done), byte_size(total)) } else { "asking Nexus…".into() };
            let name = label(d);
            let under = d.failed.as_ref().unwrap_or(&how);
            let cols = [table::Col("", "", if d.failed.is_some() { table::buttons_width(ui, &["Try again", "Close"]) } else { table::buttons_width(ui, &["Stop"]) })];
            let words = table::Words { name: &name, under, ink: d.failed.is_some().then(|| theme::p().bad), tip: under };
            table::row(ui, ("download", i), (false, false), Sense::hover(), &cols, &words, |_, ui| {
                if d.failed.is_none() {
                    if ui.add(theme::button(theme::Kind::Regular, "Stop")).clicked() {
                        d.progress.stop.store(true, Ordering::Relaxed);
                    }
                    return;
                }
                if ui.add(theme::button(theme::Kind::Regular, "Close")).clicked() {
                    close = Some(i);
                }
                if ui.add(theme::button(theme::Kind::Regular, "Try again")).clicked() {
                    again = Some(i);
                }
            });
            if d.failed.is_none() {
                let part = if total > 0 { (done as f64 / total as f64) as f32 } else { 0.0 };
                ui.add(egui::ProgressBar::new(part).desired_height(4.0));
            }
        }
        if let Some(i) = close.or(again) {
            let d = self.nexus.downloads.remove(i);
            if again.is_some() {
                self.start_download(d.link, &ctx);
            }
        }
    }

    /// Which program Nexus's links open, and the button that changes it. Windows only: elsewhere
    /// the desktop's own settings say it.
    fn links_button(&mut self, ui: &mut egui::Ui) {
        if !cfg!(windows) {
            return;
        }
        let opens = self.nexus.opens.get_or_insert_with(|| crate::protocol::nxm_command().unwrap_or_default()).clone();
        if crate::protocol::nxm_is_ours(&opens) {
            ui.label(RichText::new("Its download links open here.").color(theme::p().good));
            if ui.add(table::small_button("Give them back")).on_hover_text("Nexus's download links open the program that had them before again.").clicked() {
                let before = ini_get(&self.ini_text, LAUNCHER, "NxmBefore").unwrap_or_default();
                crate::protocol::nxm_give_back(&before);
                self.nexus.opens = None;
                self.message = Some((if before.is_empty() { "Nexus's download links no longer open here.".into() } else { format!("Nexus's download links open {} again.", program(&before)) }, false));
            }
        } else if ui.add(table::small_button("Open its links here…")).on_hover_text("Makes Mod Manager Download on Nexus download into this launcher.").clicked() {
            self.box_error = None;
            self.nexus.ask = Some(Ask::Links);
        }
    }

    /// Reads again what other programs can change: called when the Downloads tab opens.
    pub(super) fn forget_nexus_state(&mut self) {
        self.nexus.connected = None;
        self.nexus.opens = None;
    }

    fn ask_key(&mut self) {
        self.box_error = None;
        self.nexus.typed.clear();
        self.nexus.ask = Some(Ask::Key);
    }

    fn disconnect(&mut self) {
        if let Some(home) = &self.home {
            keep::forget(&home.root);
        }
        self.nexus.connected = None;
        self.set_launcher_key("NexusName", "");
        self.set_launcher_key("NexusPremium", "0");
        self.message = Some(("Disconnected. The key is gone from this PC.".into(), false));
    }

    fn after_signing(&mut self, who: Result<Account, String>, ctx: &egui::Context) {
        let who = who.and_then(|who| {
            let home = self.home.as_ref().ok_or("no home folder")?;
            keep::write(&home.root, &self.nexus.typed).map(|()| who)
        });
        match who {
            Ok(who) => {
                self.nexus.typed.clear();
                self.nexus.ask = None;
                self.nexus.connected = None;
                let name: String = who.name.chars().filter(|c| !c.is_control()).take(60).collect();
                self.set_launcher_key("NexusName", &name);
                self.set_launcher_key("NexusPremium", if who.is_premium { "1" } else { "0" });
                self.message = Some((format!("Connected to Nexus as {name}."), false));
                for link in std::mem::take(&mut self.nexus.waiting) {
                    self.start_download(link, ctx);
                }
            }
            Err(e) => self.box_error = Some(e),
        }
    }

    pub(super) fn nexus_box(&mut self, ctx: &egui::Context) {
        match self.nexus.ask {
            Some(Ask::Key) => self.key_box(ctx),
            Some(Ask::Links) => self.links_box(ctx),
            Some(Ask::Names) => self.names_box(ctx),
            Some(Ask::Number) => self.number_box(ctx),
            None => {}
        }
    }

    fn key_box(&mut self, ctx: &egui::Context) {
        let busy = self.nexus.signing.is_some();
        let (mut yes, mut no) = (false, false);
        let escape = ask_box(ctx, "box-nexus-key", "Connect to Nexus", 500.0, |ui| {
            ui.add(egui::Label::new("Nexus only hands downloads to a program that has a key from your account.").wrap());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("1.");
                if ui.add(theme::button(theme::Kind::Regular, "Open the page on Nexus")).on_hover_text(nexus::KEY_PAGE).clicked() {
                    launch::open_url(nexus::KEY_PAGE);
                }
            });
            ui.label("2. At the bottom of it, under Personal API Key, make one and copy it.");
            ui.horizontal(|ui| {
                ui.label("3. Paste it here.");
                ui.add_enabled(!busy, theme::text_line(&mut self.nexus.typed).password(true).hint_text("Your key").desired_width(f32::INFINITY));
            });
            ui.add_space(4.0);
            ui.add(egui::Label::new(small(format!("It goes to Nexus and nowhere else. {} Treat it like a password.", nexus::KEPT_BY))).wrap());
            self.box_error_line(ui);
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                no = ui.add(theme::button(theme::Kind::Regular, "Cancel")).clicked();
                yes = ui.add_enabled(!busy, gold_button(if busy { "Asking Nexus…" } else { "Connect" }, !busy)).clicked();
            });
        });
        if yes {
            match nexus::clean_key(&self.nexus.typed) {
                Ok(key) => {
                    self.box_error = None;
                    self.nexus.typed.clone_from(&key);
                    let (tx, rx) = channel();
                    let c = ctx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(nexus::account(&key));
                        c.request_repaint();
                    });
                    self.nexus.signing = Some(rx);
                }
                Err(e) => self.box_error = Some(e.into()),
            }
        } else if no || escape {
            self.nexus.ask = None;
            self.nexus.signing = None;
            self.nexus.typed.clear();
            self.nexus.waiting.clear();
        }
    }

    fn links_box(&mut self, ctx: &egui::Context) {
        let now = self.nexus.opens.clone().unwrap_or_default();
        let (mut yes, mut no) = (false, false);
        let escape = ask_box(ctx, "box-nexus-links", "Open Nexus's download links here?", 460.0, |ui| {
            ui.add(egui::Label::new("Mod Manager Download on a New Vegas mod's page will download into this launcher.").wrap());
            if !now.is_empty() {
                ui.add_space(4.0);
                ui.add(egui::Label::new(format!("They open {} now. Links for other games still go there, and Give them back undoes this.", program(&now))).wrap());
            }
            self.box_error_line(ui);
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                no = ui.add(theme::button(theme::Kind::Regular, "Cancel")).clicked();
                yes = ui.add(gold_button("Open them here", true)).clicked();
            });
        });
        if yes {
            // The old one is kept first, so it can always be given back.
            let done = self.try_set_launcher_key("NxmBefore", &now).and_then(|()| crate::protocol::nxm_take());
            self.nexus.opens = None;
            match done {
                Ok(()) => {
                    self.nexus.ask = None;
                    self.message = Some(("Nexus's download links open here now.".into(), false));
                }
                Err(e) => self.box_error = Some(e),
            }
        } else if no || escape {
            self.nexus.ask = None;
        }
    }

    // ---- Installing a newer version ----

    /// The mod in the list that the archive named `stem` is another version of.
    pub(super) fn older_version(&self, stem: &str) -> Option<String> {
        let new = nexus::named(stem)?;
        let page = self.nexus.page(new.mod_id);
        let mut found = self.mod_rows.iter().filter(|r| !r.separator).filter(|r| {
            self.nexus_of(&r.name).is_some_and(|old| old.mod_id == new.mod_id && (page.is_some_and(|p| p.same_line(&old, &new)) || nexus::same_name(&old, &new)))
        });
        let one = found.next()?;
        // Two that fit: the player says which.
        found.next().is_none().then(|| one.name.clone())
    }

    /// After a newer version took the place of folder `name`: a folder still named by its old
    /// archive gets the new one's name. One the player named themself keeps it.
    pub(super) fn name_by_version(&mut self, name: &str, source: &Path) -> String {
        let keep = name.to_string();
        let Some(stem) = source.file_stem().and_then(|s| s.to_str()) else { return keep };
        let (Some(old), Some(new)) = (nexus::named(name), nexus::named(stem)) else { return keep };
        if old.mod_id != new.mod_id || name.eq_ignore_ascii_case(stem) {
            return keep;
        }
        let Some(index) = self.mod_rows.iter().position(|r| !r.separator && r.name.eq_ignore_ascii_case(name)) else { return keep };
        let said = self.message.take();
        self.mod_rename_text = stem.to_string();
        self.rename_mod_at(index);
        let now = self.mod_rows[index].name.clone();
        if now != name {
            self.message = Some((format!("Updated to {now}. Its place in the list, note and tags are as they were."), false));
        } else if self.message.is_none() {
            self.message = said;
        }
        now
    }
}

fn label(d: &Download) -> String {
    d.progress.name.lock().ok().map(|n| n.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Nexus file {}", d.link.file_id))
}

/// The program's name in a command line, as the player knows it.
fn program(command: &str) -> String {
    let Some((path, _)) = nexus::command_for(command, "") else { return "another program".into() };
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("another program").to_string();
    // Mod Organizer's links go through a helper of its own.
    if stem.eq_ignore_ascii_case("nxmhandler") { "Mod Organizer".into() } else { stem }
}

fn many(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_of_any_site_is_kept_and_a_nexus_one_is_its_number() {
        let page = |s: &str| Some(Given::Page(s.into()));
        for (typed, given) in [
            ("81641", Some(Given::Number(81641))),
            ("https://www.nexusmods.com/newvegas/mods/81641?tab=files", Some(Given::Number(81641))),
            ("https://www.nexusmods.com/fallout3/mods/5", page("https://www.nexusmods.com/fallout3/mods/5")),
            ("github.com/someone/lamps/releases", page("https://github.com/someone/lamps/releases")),
            ("http://www.moddb.com/mods/lamps", page("https://www.moddb.com/mods/lamps")),
            ("homebrew ", Some(Given::Homebrew)),
            ("B42 Optics", None),
            ("file:///c:/x.exe", None),
            ("", None),
        ] {
            assert_eq!(Given::read(typed), given, "{typed}");
            // It comes back from its file as it went in.
            assert_eq!(given.as_ref().and_then(|g| Given::read(&format!("{}\n", g.text()))), given, "{typed}");
        }
        assert_eq!(resources::site_of("https://www.moddb.com/mods/lamps"), "moddb.com");
    }

    #[test]
    fn a_program_is_named_as_the_player_knows_it() {
        assert_eq!(program(r#""C:\Mod Storage\MO2\nxmhandler.exe" "%1""#), "Mod Organizer");
        assert_eq!(program(r#""C:\Program Files\Vortex\Vortex.exe" "-d" "%1""#), "Vortex");
        assert_eq!(program(""), "another program");
    }

    #[test]
    fn the_program_before_survives_the_ini() {
        let before = r#""C:\Mod Storage\MO2\nxmhandler.exe" "%1""#;
        let text = ini_set("[Launcher]\nNews=1\n", LAUNCHER, "NxmBefore", before);
        assert_eq!(ini_get(&text, LAUNCHER, "NxmBefore").as_deref(), Some(before));
    }
}
