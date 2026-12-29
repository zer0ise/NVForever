//! Top Model's page, in the Mods page's place: the models and textures that several mods have,
//! two copies side by side, and which one the game is to use. What it does to the files is in
//! `crate::top_model`; the pictures are made on a thread of their own (`Photos`).

use super::ask_boxes::{ask_box, buttons, small};
use super::*;
use crate::top_model::{self as top, At, Change, Copy, Fight, Index, Log, ModIn, Rename};
use crate::{texture_view, viewer};
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, PoisonError, RwLock};

/// The longest side of a texture on the page.
const SIDE: u32 = 1024;
/// Pictures kept in the graphics card's memory, and photographs kept on the disk.
const PICTURES: usize = 24;
const PHOTOS: usize = 600;

/// One picture to make: a copy of a file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Shot {
    key: String,
    copy: Copy,
}

/// A picture, four bytes a pixel, and the words under it.
struct Picture {
    size: [usize; 2],
    rgba: Vec<u8>,
    words: String,
}

type Made = (Shot, Result<Picture, String>);

/// A picture on the page with the words under it, or why there is none.
type Shown = Result<(egui::TextureHandle, String), String>;

/// The files of a conflict and the words for it, when the page is only about that one.
pub(super) type Only = Option<(Vec<String>, String)>;

/// The thread that makes pictures: the wanted ones in their order, one at a time. One that is
/// no longer wanted is stopped.
struct Photos {
    wanted: Arc<(Mutex<Vec<Shot>>, Condvar)>,
    quit: Arc<AtomicBool>,
    rx: Receiver<Made>,
}

impl Photos {
    fn start(index: Arc<RwLock<Index>>, cache: PathBuf, ctx: egui::Context) -> Photos {
        let wanted: Arc<(Mutex<Vec<Shot>>, Condvar)> = Arc::default();
        let quit = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let (theirs, over) = (wanted.clone(), quit.clone());
        std::thread::spawn(move || {
            loop {
                let next = {
                    let mut list = theirs.0.lock().unwrap_or_else(PoisonError::into_inner);
                    while list.is_empty() && !over.load(Ordering::Relaxed) {
                        list = theirs.1.wait(list).unwrap_or_else(PoisonError::into_inner);
                    }
                    list.first().cloned()
                };
                let Some(shot) = next.filter(|_| !over.load(Ordering::Relaxed)) else { break };
                let stop = || over.load(Ordering::Relaxed) || !theirs.0.lock().unwrap_or_else(PoisonError::into_inner).contains(&shot);
                let mut made = make(&index, &cache, &shot, &stop);
                // One that was hidden or brought back meanwhile is another copy now.
                if made.is_err() && !index.read().unwrap_or_else(PoisonError::into_inner).copies(&shot.key).contains(&shot.copy) {
                    made = Ok(None);
                }
                theirs.0.lock().unwrap_or_else(PoisonError::into_inner).retain(|s| *s != shot);
                if let Some(made) = made.transpose() {
                    if tx.send((shot, made)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            }
            let _ = std::fs::remove_dir_all(cache.join("stage"));
        });
        Photos { wanted, quit, rx }
    }

    fn want(&self, shots: Vec<Shot>) {
        let mut list = self.wanted.0.lock().unwrap_or_else(PoisonError::into_inner);
        if *list != shots {
            *list = shots;
            self.wanted.1.notify_all();
        }
    }
}

impl Drop for Photos {
    fn drop(&mut self) {
        self.quit.store(true, Ordering::Relaxed);
        self.wanted.1.notify_all();
    }
}

/// Makes one picture. `Ok(None)` when it was stopped.
fn make(index: &RwLock<Index>, cache: &Path, shot: &Shot, stop: &dyn Fn() -> bool) -> Result<Option<Picture>, String> {
    if !top::is_model(&shot.key) {
        let bytes = index.read().unwrap_or_else(PoisonError::into_inner).read(&shot.key, &shot.copy)?;
        let v = texture_view::view(&bytes, SIDE)?;
        return Ok(Some(Picture { size: [v.width, v.height], rgba: v.rgba, words: v.words }));
    }
    let stage = cache.join("stage");
    let _ = std::fs::remove_dir_all(&stage);
    let (mark, words) = {
        let index = index.read().unwrap_or_else(PoisonError::into_inner);
        let bytes = index.read(&shot.key, &shot.copy)?;
        let n = viewer::textures_of(&bytes).len();
        (index.stage(&stage, &shot.key, &shot.copy)?, format!("{}, {}", byte_size(bytes.len() as u64), if n == 1 { "1 texture".to_string() } else { format!("{n} textures") }))
    };
    let kept = cache.join(format!("{mark:016x}.png"));
    if !kept.is_file() {
        let fresh = cache.join("new.png");
        let _ = std::fs::remove_file(&fresh);
        if !viewer::photograph(&stage, &shot.key, &fresh, stop)? {
            return Ok(None);
        }
        let photo = image::open(&fresh).map_err(|e| e.to_string())?.to_rgba8();
        viewer::trimmed(photo).save(&fresh).map_err(|e| e.to_string())?;
        std::fs::rename(&fresh, &kept).map_err(|e| e.to_string())?;
    }
    let photo = image::open(&kept).map_err(|e| e.to_string())?.to_rgba8();
    // All of one colour: nothing of it shows.
    let empty = photo.pixels().all(|p| p.0 == photo.get_pixel(0, 0).0);
    let words = if empty { format!("{words}. Nothing to see: glass or an effect, maybe.") } else { words };
    Ok(Some(Picture { size: [photo.width() as usize, photo.height() as usize], rgba: photo.into_raw(), words }))
}

/// Takes the oldest photographs away when there are many.
fn prune(cache: &Path) {
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(cache).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "png")).filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    found.sort();
    for (_, path) in found.iter().take(found.len().saturating_sub(PHOTOS)) {
        let _ = std::fs::remove_file(path);
    }
}

/// What is asked before many files change.
#[derive(Clone)]
enum Sure {
    Wins { who: String, files: Vec<Rename>, fights: usize },
    UndoAll,
    RedoAll,
    /// The only copy the game has of this file.
    Hide { key: String, copy: Copy },
    /// What is hidden, by mod: which to bring back.
    Hidden,
}

/// From how many files on the fights are looked at again off the page's thread.
const MANY: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Both,
    Models,
    Textures,
}

#[derive(PartialEq, Clone)]
enum Row {
    Up,
    Folder(String),
    /// A file, and whether its fight is settled.
    File(String, bool),
}

/// The list at the left, and what it was made for.
#[derive(Default)]
struct Rows {
    made_for: u64,
    rows: Vec<Row>,
    /// Fights shown, and those of them that are settled.
    counts: (usize, usize),
    /// How many files are hidden.
    hidden: usize,
}

type Read = (Index, Vec<Fight>);

pub(super) struct Compare {
    loading: Option<Receiver<Read>>,
    index: Arc<RwLock<Index>>,
    photos: Option<Photos>,
    pictures: VecDeque<(Shot, Shown)>,
    fights: Vec<Fight>,
    kept: HashSet<u64>,
    log: Log,
    /// The fights being looked at again, after a change of many files.
    again: Option<Receiver<Vec<Fight>>>,
    /// Grows with each change of the files.
    turn: u64,
    /// The files changed since the fights were last looked at.
    touched: std::collections::BTreeSet<String>,
    rows: Rows,
    find: String,
    /// Every model and texture there is, instead of the conflicts.
    all: bool,
    kind: Kind,
    folder: String,
    /// Only one mod's fights.
    by_mod: Option<usize>,
    /// Only these files, and the words for them: a conflict's Resolve.
    only: Option<(HashSet<String>, String)>,
    show_kept: bool,
    /// The file on the page, and which other copy is beside the winner.
    at: Option<String>,
    other: usize,
    jump: bool,
    sure: Option<Sure>,
    said: Option<(String, bool)>,
    open: Vec<std::process::Child>,
}

impl Drop for Compare {
    fn drop(&mut self) {
        // The windows this page opened go with it.
        for child in &mut self.open {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn many(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

fn split(key: &str) -> (&str, &str) {
    key.rsplit_once('/').unwrap_or(("", key))
}

impl Compare {
    fn index(&self) -> std::sync::RwLockReadGuard<'_, Index> {
        self.index.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn fits(&self, key: &str) -> bool {
        match self.kind {
            Kind::Both => true,
            Kind::Models => top::is_model(key),
            Kind::Textures => !top::is_model(key),
        }
    }

    /// The fights the list is about, whatever is typed and settled.
    fn mine(&self) -> impl Iterator<Item = &Fight> {
        self.fights.iter().filter(|f| self.fits(&f.key) && self.by_mod.is_none_or(|m| f.mods.contains(&m)) && self.only.as_ref().is_none_or(|(keys, _)| keys.contains(&top::base(&f.key))))
    }

    /// Makes the list again when anything it depends on has changed.
    fn list(&mut self) {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.turn, &self.find, self.all, self.kind, &self.folder, self.by_mod, self.only.as_ref().map(|(_, w)| w), self.show_kept, self.kept.len(), self.fights.len()).hash(&mut h);
        let made_for = h.finish() | 1;
        if self.rows.made_for == made_for {
            return;
        }
        let find = self.find.trim().to_lowercase().replace('\\', "/");
        let words: Vec<&str> = find.split_whitespace().collect();
        let found = |key: &str| words.iter().all(|w| key.contains(w));
        let mut out = Rows { made_for, hidden: self.index().hidden_by_mod().values().sum(), ..Rows::default() };
        if self.all {
            let index = self.index();
            if words.is_empty() {
                let (folders, files) = top::inside(&index.all, &self.folder);
                if !self.folder.is_empty() {
                    out.rows.push(Row::Up);
                }
                out.rows.extend(folders.into_iter().map(Row::Folder));
                out.rows.extend(files.into_iter().filter(|k| self.fits(k)).map(|k| Row::File(k, false)));
            } else {
                out.rows.extend(index.all.iter().filter(|k| self.fits(k) && found(k)).map(|k| Row::File(k.clone(), false)));
            }
        } else {
            for f in self.mine() {
                let done = self.kept.contains(&f.mark);
                out.counts.0 += 1;
                out.counts.1 += usize::from(done);
                if (self.show_kept || !done) && found(&f.key) {
                    out.rows.push(Row::File(f.key.clone(), done));
                }
            }
        }
        self.rows = out;
        // The one on the page stays while it is in the list; else the first is shown.
        let shown = |at: &String| self.rows.rows.iter().any(|r| matches!(r, Row::File(k, _) if k == at));
        if !self.all && !self.at.as_ref().is_some_and(shown) {
            self.go(self.rows.rows.iter().find_map(|r| if let Row::File(k, _) = r { Some(k.clone()) } else { None }));
        }
    }

    fn go(&mut self, key: Option<String>) {
        if self.at != key {
            self.at = key;
            self.other = 1;
            self.jump = true;
        }
    }

    /// The file `step` rows away from the one on the page.
    fn near(&self, step: isize) -> Option<String> {
        let files: Vec<&String> = self.rows.rows.iter().filter_map(|r| if let Row::File(k, _) = r { Some(k) } else { None }).collect();
        let here = files.iter().position(|k| Some(*k) == self.at.as_ref())?;
        files.get(here.checked_add_signed(step)?).map(|k| (*k).clone())
    }

    fn picture(&self, shot: &Shot) -> Option<&Shown> {
        self.pictures.iter().find(|(s, _)| s == shot).map(|(_, p)| p)
    }

    /// Asks for the pictures of the two on the page, then of the next one's.
    fn ask_pictures(&mut self, pair: &[Copy]) {
        let Some(key) = &self.at else { return };
        let mut shots: Vec<Shot> = pair.iter().map(|&copy| Shot { key: key.clone(), copy }).collect();
        if let Some(next) = self.near(1).filter(|_| !self.all) {
            shots.extend(self.index().copies(&next).into_iter().take(2).map(|copy| Shot { key: next.clone(), copy }));
        }
        shots.retain(|s| self.picture(s).is_none());
        if let Some(photos) = &self.photos {
            photos.want(shots);
        }
    }
}

impl App {
    /// Opens the page. `only`: a conflict's files, and its words.
    pub(super) fn open_compare(&mut self, ctx: &egui::Context, kind: Option<&str>, only: Only) {
        let Some(home) = self.home.clone() else { return };
        let mods: Vec<ModIn> = self.mod_rows.iter().filter(|r| !r.separator).map(|r| ModIn { name: r.name.clone(), on: r.on, files: self.folder_files.get(&r.name).cloned().unwrap_or_default() }).collect();
        let (root, data) = (home.mods(), self.game().map(|g| g.data));
        let (tx, rx) = channel();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let index = Index::new(&root, mods, data.as_deref());
            let fights = index.fights();
            let _ = tx.send((index, fights));
            repaint.request_repaint();
        });
        self.compare = Some(Compare {
            loading: Some(rx),
            index: Arc::default(),
            photos: None,
            pictures: VecDeque::new(),
            fights: Vec::new(),
            kept: top::read_kept(&home.root),
            log: top::read_log(&home.root),
            again: None,
            turn: 0,
            touched: Default::default(),
            rows: Rows::default(),
            find: String::new(),
            all: false,
            kind: match kind {
                Some("model") => Kind::Models,
                Some("texture") => Kind::Textures,
                _ => Kind::Both,
            },
            folder: String::new(),
            by_mod: None,
            // The conflict itself may be over a map of the texture.
            only: only.map(|(files, words)| (files.iter().map(|f| top::base(f)).collect(), words)),
            show_kept: false,
            at: None,
            other: 1,
            jump: false,
            sure: None,
            said: None,
            open: Vec::new(),
        });
    }

    fn poll_compare(&mut self, ctx: &egui::Context) {
        let Some(c) = &mut self.compare else { return };
        if let Some((index, fights)) = c.loading.as_ref().and_then(|rx| rx.try_recv().ok()) {
            c.loading = None;
            c.index = Arc::new(RwLock::new(index));
            c.fights = fights;
            c.turn += 1;
            if let Some(home) = &self.home {
                let cache = home.cache().join("top-model");
                let _ = std::fs::create_dir_all(&cache);
                prune(&cache);
                c.photos = Some(Photos::start(c.index.clone(), cache, ctx.clone()));
            }
        }
        if let Some(fights) = c.again.as_ref().and_then(|rx| rx.try_recv().ok()) {
            c.again = None;
            c.fights = fights;
            c.turn += 1;
        }
        let arrived: Vec<Made> = c.photos.iter().flat_map(|p| p.rx.try_iter()).collect();
        for (shot, made) in arrived {
            let made = made.map(|p| {
                let image = egui::ColorImage::from_rgba_unmultiplied(p.size, &p.rgba);
                (ctx.load_texture("top-model", image, egui::TextureOptions::LINEAR), p.words)
            });
            c.pictures.push_back((shot, made));
            if c.pictures.len() > PICTURES {
                c.pictures.pop_front();
            }
        }
    }

    /// The whole page. The mod list waits behind it.
    pub(super) fn compare_page(&mut self, ui: &mut egui::Ui) {
        self.poll_compare(ui.ctx());
        let running = self.running();
        let Some(mut c) = self.compare.take() else { return };
        let mut close = false;
        ui.horizontal(|ui| {
            close = ui.add(theme::button(theme::Kind::Regular, "Back to your mods")).clicked();
            ui.label(RichText::new(theme::heading_text("Top Model")).heading());
            ui.add(egui::Label::new(small("Compare what your mods have, and pick the one the game uses.")).truncate());
        });
        ui.separator();
        if c.loading.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Looking through your mods and the game's archives…");
            });
            if !close {
                self.compare = Some(c);
            }
            return;
        }
        let mut act = None;
        self.compare_bar(ui, &mut c, running, &mut act);
        ui.add_space(4.0);
        c.list();
        let room = ui.available_size();
        let left = (room.x * 0.26).clamp(200.0, 380.0);
        ui.allocate_ui_with_layout(room, Layout::left_to_right(Align::Min), |ui| {
            ui.allocate_ui_with_layout(Vec2::new(left, room.y), Layout::top_down(Align::Min), |ui| {
                ui.set_width(left);
                compare_list(ui, &mut c);
            });
            ui.separator();
            let rest = ui.available_size();
            ui.allocate_ui_with_layout(rest, Layout::top_down(Align::Min), |ui| {
                ui.set_width(rest.x);
                self.compare_pair(ui, &mut c, running, &mut act);
            });
        });
        self.compare_sure(ui.ctx(), &mut c, &mut act);
        if let Some(act) = act {
            self.compare_act(ui.ctx(), &mut c, act);
        }
        if !close {
            self.compare = Some(c);
        }
    }

    /// Search, what is listed, a mod's buttons, and undo.
    fn compare_bar(&mut self, ui: &mut egui::Ui, c: &mut Compare, running: bool, act: &mut Option<Act>) {
        ui.horizontal_wrapped(|ui| {
            if let Some((_, words)) = c.only.clone() {
                ui.label(RichText::new(words).strong());
                if ui.add(theme::button(theme::Kind::Regular, "Show every conflict").small()).clicked() {
                    c.only = None;
                }
                return;
            }
            for (all, words, tip) in [(false, "Conflicts", "Only what two or more of your mods have."), (true, "Everything", "Every model and texture there is: your mods', on or off, and the game's own.")] {
                if ui.add(theme::selectable(theme::Kind::Regular, c.all == all, words)).on_hover_text(tip).clicked() && c.all != all {
                    c.all = all;
                    c.go(None);
                }
            }
            ui.add(egui::TextEdit::singleline(&mut c.find).hint_text(if c.all { "Search everything" } else { "Search conflicts" }).desired_width(200.0)).on_hover_text("Any words of its name or folder.");
            for (kind, words) in [(Kind::Both, "Both"), (Kind::Models, "Models"), (Kind::Textures, "Textures")] {
                if ui.add(theme::selectable(theme::Kind::Regular, c.kind == kind, RichText::new(words).small())).clicked() {
                    c.kind = kind;
                }
            }
            if !c.all {
                self.compare_mods(ui, c);
            }
        });
        let busy = "The game is running. Close it first.";
        ui.horizontal_wrapped(|ui| {
            let mut wanted = None;
            if let (Some(m), false) = (c.by_mod, c.all) {
                let name = |i: usize| columns::short_name(&c.index().mods[i].0).to_string();
                // How many each wins from the one it would be against.
                let (mut mine, mut theirs) = (0, BTreeMap::new());
                for f in c.mine() {
                    mine += usize::from(f.mods[0] != m);
                    for &i in f.mods.iter().filter(|&&i| i != m) {
                        *theirs.entry(i).or_insert(0) += usize::from(f.mods[0] == m);
                    }
                }
                for (who, against, fights) in std::iter::once((m, None, mine)).chain(theirs.into_iter().map(|(o, n)| (o, Some(m), n))) {
                    let text = RichText::new(format!("{} wins all", name(who))).small();
                    let tip = match against {
                        None => format!("Makes {} win everything it loses here: {}.", name(who), many(fights, "file")),
                        Some(a) => format!("Makes {} win what {} wins over it: {}.", name(who), name(a), many(fights, "file")),
                    };
                    if ui.add_enabled(fights > 0 && !running, theme::button(theme::Kind::Regular, text)).on_hover_text(tip).on_disabled_hover_text(if running { busy } else { "It wins them all already." }).clicked() {
                        wanted = Some((who, against));
                    }
                }
            }
            if let Some((who, against)) = wanted {
                let mine: Vec<Fight> = c.mine().cloned().collect();
                let (files, fights) = c.index().wins_all(&mine, who, against);
                let who = columns::short_name(&c.index().mods[who].0).to_string();
                c.sure = Some(Sure::Wins { who, files, fights });
            }
            let button = |ui: &mut egui::Ui, on: bool, text: String, tip: String, none: &str| {
                ui.add_enabled(on && !running && c.again.is_none(), theme::button(theme::Kind::Regular, RichText::new(text).small())).on_hover_text(tip).on_disabled_hover_text(if running { busy } else { none }).clicked()
            };
            let next = |list: &[Change]| list.last().map(|l| format!("{} ({})", l.what, l.when)).unwrap_or_default();
            let (done, undone) = (&c.log.done, &c.log.undone);
            let mut sure = None;
            if button(ui, !done.is_empty(), "Undo".into(), next(done), "Nothing to undo.") {
                *act = Some(Act::Undo);
            }
            if button(ui, !undone.is_empty(), "Redo".into(), next(undone), "Nothing to redo.") {
                *act = Some(Act::Redo);
            }
            if button(ui, !done.is_empty(), "Undo all…".into(), format!("Takes back everything done here: {}.", many(done.len(), "change")), "Nothing to undo.") {
                sure = Some(Sure::UndoAll);
            }
            if button(ui, !undone.is_empty(), "Redo all…".into(), format!("Does again everything you undid: {}.", many(undone.len(), "change")), "Nothing to redo.") {
                sure = Some(Sure::RedoAll);
            }
            let hidden = c.rows.hidden;
            if button(ui, hidden > 0, format!("Hidden files… ({hidden})"), "Every hidden model and texture of your mods, whatever hid it. Bring them back here.".into(), "Nothing is hidden.") {
                sure = Some(Sure::Hidden);
            }
            c.sure = sure.or(c.sure.take());
            if c.again.is_some() {
                ui.spinner();
                ui.label(small("Looking for conflicts again…"));
            }
            if let Some((said, bad)) = &c.said {
                ui.label(RichText::new(said).small().color(if *bad { theme::p().bad } else { theme::p().good }));
            }
        });
    }

    fn compare_mods(&self, ui: &mut egui::Ui, c: &mut Compare) {
        let index = c.index.clone();
        let index = index.read().unwrap_or_else(PoisonError::into_inner);
        let name = |i: usize| columns::short_name(&index.mods[i].0).to_string();
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        c.fights.iter().filter(|f| c.fits(&f.key)).flat_map(|f| &f.mods).for_each(|&m| *counts.entry(m).or_default() += 1);
        egui::ComboBox::from_id_salt("top-model-mod").width(200.0).selected_text(c.by_mod.map_or("Every mod".to_string(), name)).height(420.0).show_ui(ui, |ui| {
            if ui.add(theme::selectable(theme::Kind::Regular, c.by_mod.is_none(), "Every mod")).clicked() {
                c.by_mod = None;
            }
            for (&m, n) in &counts {
                if ui.add(theme::selectable(theme::Kind::Regular, c.by_mod == Some(m), format!("{} ({n})", name(m)))).clicked() {
                    c.by_mod = Some(m);
                }
            }
        });
    }

    /// The winner and another copy, and what to do about them.
    fn compare_pair(&mut self, ui: &mut egui::Ui, c: &mut Compare, running: bool, act: &mut Option<Act>) {
        let Some(key) = c.at.clone() else {
            ui.add_space(20.0);
            let (all, done) = c.rows.counts;
            let words = if c.all { "Pick a file at the left." } else if all > 0 && all == done { "All settled. Nothing left to look at here." } else { "Nothing here." };
            ui.vertical_centered(|ui| ui.label(words));
            return;
        };
        let copies = c.index().copies(&key);
        let (folder, file) = split(&key);
        ui.horizontal(|ui| {
            ui.label(RichText::new(file).strong());
            ui.add(egui::Label::new(small(folder)).truncate()).on_hover_text(&key);
        });
        if copies.is_empty() {
            ui.label("It is not there any more.");
            return;
        }
        c.other = c.other.min(copies.len().saturating_sub(1)).max(usize::from(copies.len() > 1));
        let name = |c: &Compare, copy: &Copy| {
            let index = c.index();
            let who = columns::short_name(index.owner_name(copy)).to_string();
            let off = copy.owner.is_some_and(|i| !index.mods[i].1);
            match copy.at {
                At::Hidden => format!("{who} (hidden)"),
                _ if off => format!("{who} (off)"),
                At::Packed(_) if copy.owner.is_some() => format!("{who} (in its archive)"),
                _ => who,
            }
        };
        if copies.len() > 2 {
            ui.horizontal_wrapped(|ui| {
                ui.label(small("Compare with"));
                for (i, copy) in copies.iter().enumerate().skip(1) {
                    if ui.add(theme::selectable(theme::Kind::Regular, c.other == i, RichText::new(name(c, copy)).small())).clicked() {
                        c.other = i;
                    }
                }
            });
        }
        let pair: Vec<Copy> = if copies.len() > 1 { vec![copies[0], copies[c.other]] } else { vec![copies[0]] };
        c.ask_pictures(&pair);
        let fight = c.fights.iter().find(|f| top::base(&f.key) == top::base(&key)).map(|f| f.mark);
        let typing = ui.ctx().egui_wants_keyboard_input() || c.sure.is_some();
        let pressed = |ui: &egui::Ui, k: egui::Key| !typing && ui.input(|i| i.key_pressed(k));
        let room = ui.available_size();
        let gap = 10.0;
        let wide = ((room.x - gap) / 2.0).max(120.0);
        let tall = (room.y - 128.0).max(120.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (n, copy) in pair.iter().enumerate() {
                ui.allocate_ui_with_layout(Vec2::new(wide, room.y), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(wide);
                    let first = n == 0 && copy.live;
                    let (word, ink) = if first { ("In the game now", theme::p().winner) } else if n == 0 { ("Not used", theme::p().weak) } else { ("The other one", theme::p().loser) };
                    ui.label(RichText::new(word).small().color(ink));
                    ui.add(egui::Label::new(RichText::new(name(c, copy)).strong()).truncate()).on_hover_text(c.index().owner_name(copy));
                    let shot = Shot { key: key.clone(), copy: *copy };
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(wide, tall), Sense::hover());
                    ui.painter().rect_filled(rect, theme::p().radius(4), Color32::from_rgb(46, 48, 53));
                    let words = match c.picture(&shot) {
                        Some(Ok((picture, words))) => {
                            let size = picture.size_vec2();
                            let size = size * (rect.width() / size.x).min(rect.height() / size.y);
                            ui.painter().image(picture.id(), egui::Rect::from_center_size(rect.center(), size), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                            words.clone()
                        }
                        Some(Err(why)) => {
                            let ink = Color32::from_gray(210);
                            let words = ui.painter().layout(why.clone(), egui::TextStyle::Body.resolve(ui.style()), ink, rect.width() - 30.0);
                            ui.painter().galley(rect.center() - words.size() / 2.0, words, ink);
                            "No picture.".into()
                        }
                        None => {
                            ui.put(egui::Rect::from_center_size(rect.center(), Vec2::splat(28.0)), egui::Spinner::new());
                            if top::is_model(&key) { "Photographing it: some seconds.".into() } else { "Reading it…".into() }
                        }
                    };
                    ui.horizontal(|ui| {
                        let keep = n == 0 && fight.is_some() && (ui.add(gold_button("Keep this one", true)).on_hover_text("It's fine as it is. Takes it off the list. Enter does the same.").clicked() || pressed(ui, egui::Key::Enter));
                        if keep {
                            *act = Some(Act::Keep);
                        }
                        {
                            let why = if running { Some("The game is running. Close it first.".to_string()) } else { match c.index().choose(&key, copy) {
                                Ok(files) if files.is_empty() => Some("It wins already, and no other mod's copy is in its way.".to_string()),
                                done => done.err(),
                            } };
                            let use_it = ui.add_enabled(why.is_none(), gold_button("Make it win", why.is_none())).on_hover_text("The game uses this copy from now on, whatever your mod order is. The other mods' copies are hidden, not deleted, and Undo brings them back.");
                            if use_it.on_disabled_hover_text(why.unwrap_or_default()).clicked() {
                                *act = Some(Act::Use(*copy));
                            }
                        }
                        // One in an archive can't be hidden by itself.
                        if let (Some(i), At::Loose | At::Hidden) = (copy.owner, copy.at) {
                            let hide = copy.at == At::Loose;
                            let (text, tip) = if hide { ("Hide", "The game passes over this copy. It isn't deleted, and you can bring it back here, or with Undo.") } else { ("Bring back", "The game sees this copy again. Your mod order decides whether it wins.") };
                            if ui.add_enabled(!running, theme::button(theme::Kind::Regular, text)).on_hover_text(tip).on_disabled_hover_text("The game is running. Close it first.").clicked() {
                                if hide && c.index().put_away(&key, i, true).1 {
                                    c.sure = Some(Sure::Hide { key: key.clone(), copy: *copy });
                                } else {
                                    *act = Some(Act::Away(*copy, hide));
                                }
                            }
                        }
                        ui.add(egui::Label::new(small(words)).truncate());
                    });
                });
            }
        });
        if top::is_model(&key) && viewer::program().is_some() {
            let text = if pair.len() > 1 { "Turn them in 3D" } else { "Turn it in 3D" };
            if ui.add(theme::button(theme::Kind::Regular, RichText::new(text).small())).on_hover_text("Opens each in a window of its own. Drag to turn it, and use the wheel to come closer.").clicked() {
                *act = Some(Act::Turn(pair));
            }
        }
        for (k, step) in [(egui::Key::ArrowDown, 1), (egui::Key::ArrowUp, -1)] {
            if pressed(ui, k) {
                if let Some(next) = c.near(step) {
                    c.go(Some(next));
                }
            }
        }
    }

    fn compare_sure(&mut self, ctx: &egui::Context, c: &mut Compare, act: &mut Option<Act>) {
        let Some(sure) = c.sure.clone() else { return };
        if let Sure::Hidden = sure {
            return self.compare_hidden(ctx, c, act);
        }
        let files = |list: &[Change]| many(list.iter().map(|l| l.files.len()).sum(), "file");
        let (title, what, yes) = match &sure {
            Sure::Wins { who, files, fights } => (format!("{who} wins all {fights}?"), format!("The game uses its copies from now on. {} of other mods are hidden, not deleted, and Undo brings them back.", many(files.iter().filter(|f| f.hide).count(), "file")), "Do it"),
            Sure::UndoAll => ("Undo everything?".to_string(), format!("Takes back {}, {} in all. Redo all does it again.", many(c.log.done.len(), "change"), files(&c.log.done)), "Undo all"),
            Sure::RedoAll => ("Redo everything?".to_string(), format!("Does {} again, {} in all.", many(c.log.undone.len(), "change"), files(&c.log.undone)), "Redo all"),
            Sure::Hide { key, .. } => ("Hide the only one?".to_string(), format!("Nothing else has {}. The game will show nothing there, or a red mark, until you bring it back.", split(key).1), "Hide it"),
            Sure::Hidden => return,
        };
        let mut answer = (false, false);
        let escape = ask_box(ctx, "box-top-model", &title, 440.0, |ui| {
            ui.add(egui::Label::new(what).wrap());
            answer = buttons(ui, yes, "Cancel");
        });
        if answer.0 {
            *act = Some(match sure {
                Sure::Wins { who, files, .. } => Act::Many(format!("{who} wins all"), files),
                Sure::RedoAll => Act::RedoAll,
                Sure::Hide { copy, .. } => Act::Away(copy, true),
                Sure::UndoAll | Sure::Hidden => Act::UndoAll,
            });
        }
        if answer.0 || answer.1 || escape {
            c.sure = None;
        }
    }

    /// The hidden files by mod, each with a button that brings its own back.
    fn compare_hidden(&self, ctx: &egui::Context, c: &mut Compare, act: &mut Option<Act>) {
        let mods: Vec<(usize, String, usize)> = {
            let index = c.index();
            index.hidden_by_mod().into_iter().map(|(i, n)| (i, index.mods[i].0.clone(), n)).collect()
        };
        let mut answer = (false, false);
        let escape = ask_box(ctx, "box-top-model-hidden", "Hidden files", 560.0, |ui| {
            ui.add(egui::Label::new("Models and textures the game passes over, whatever hid them. Bring a mod's back and your mod order decides again. Undo hides them again.").wrap());
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height((fit_to_screen(ctx).y - 300.0).clamp(140.0, 420.0)).auto_shrink([false, true]).show(ui, |ui| {
                for (i, name, n) in &mods {
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(theme::button(theme::Kind::Regular, "Bring back").small()).clicked() {
                                *act = Some(Act::Back(Some(*i)));
                            }
                            ui.label(small(many(*n, "file")));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(columns::short_name(name)).truncate()).on_hover_text(name));
                        });
                    });
                }
            });
            answer = buttons(ui, "Bring all back", "Close");
        });
        if answer.0 {
            *act = Some(Act::Back(None));
        }
        if act.is_some() || answer.1 || escape {
            c.sure = None;
        }
    }

    fn compare_act(&mut self, ctx: &egui::Context, c: &mut Compare, act: Act) {
        let Some(home) = self.home.clone() else { return };
        let done = match act {
            Act::Keep => {
                let next = c.near(1).or_else(|| c.near(-1));
                let mark = c.at.as_ref().and_then(|k| c.fights.iter().find(|f| f.key == *k)).map(|f| f.mark);
                c.kept.extend(mark);
                c.go(next);
                top::write_kept(&home.root, &c.kept).map(|()| "Kept.".to_string())
            }
            Act::Turn(pair) => self.turn_models(c, &pair).map(|()| String::new()),
            Act::Use(copy) => {
                let Some(key) = c.at.clone() else { return };
                let who = columns::short_name(c.index().owner_name(&copy)).to_string();
                let next = if c.all { Some(key.clone()) } else { c.near(1).or_else(|| c.near(-1)) };
                let files = c.index().choose(&key, &copy);
                files.and_then(|files| self.compare_change(c, &home, &format!("{who} wins {}", split(&key).1), files)).map(|n| {
                    c.go(next);
                    format!("{who} wins now. {} hidden.", many(n, "file"))
                })
            }
            Act::Many(what, files) => self.compare_change(c, &home, &what, files).map(|n| format!("{what}. {} hidden.", many(n, "file"))),
            Act::Back(who) => {
                let files = c.index().bring_back(who);
                let n = files.len();
                let what = who.map_or("Brought back every hidden file".to_string(), |i| format!("Brought back what {} had hidden", columns::short_name(&c.index().mods[i].0)));
                self.compare_change(c, &home, &what, files).map(|_| format!("{what}: {}.", many(n, "file")))
            }
            Act::Away(copy, hide) => {
                let (Some(key), Some(i)) = (c.at.clone(), copy.owner) else { return };
                let files = c.index().put_away(&key, i, hide).0;
                let n = files.len();
                let (who, file) = (columns::short_name(&c.index().mods[i].0).to_string(), split(&key).1);
                let what = if hide { format!("{who}'s {file} is hidden") } else { format!("{who}'s {file} is back") };
                self.compare_change(c, &home, &what, files).map(|_| if n > 1 { format!("{what}, with {}.", many(n - 1, "map")) } else { format!("{what}.") })
            }
            Act::Undo => self.compare_steps(c, &home, true, 1),
            Act::Redo => self.compare_steps(c, &home, false, 1),
            Act::UndoAll => self.compare_steps(c, &home, true, usize::MAX),
            Act::RedoAll => self.compare_steps(c, &home, false, usize::MAX),
        };
        c.said = match done {
            Ok(said) if said.is_empty() => None,
            Ok(said) => Some((said, false)),
            Err(e) => Some((e, true)),
        };
        self.compare_settle(ctx, c);
    }

    /// Takes back the last `most` changes, or does again the last ones that were undone. One that
    /// can't be stays where it is, and the others go on.
    fn compare_steps(&mut self, c: &mut Compare, home: &EngineHome, undo: bool, most: usize) -> Result<String, String> {
        let from = if undo { &mut c.log.done } else { &mut c.log.undone };
        let todo = from.split_off(from.len().saturating_sub(most));
        let (mut left, mut n, mut last, mut why) = (Vec::new(), 0, String::new(), String::new());
        for change in todo.into_iter().rev() {
            let files = if undo { top::undo_of(&change) } else { change.files.clone() };
            match self.compare_files(c, &files) {
                Ok(()) => {
                    n += files.len();
                    last.clone_from(&change.what);
                    if undo { c.log.undone.push(change) } else { c.log.done.push(change) }
                }
                Err(e) => {
                    why = e;
                    left.push(change);
                }
            }
        }
        left.reverse();
        let stuck = left.len();
        if undo { c.log.done.extend(left) } else { c.log.undone.extend(left) }
        top::write_log(&home.root, &c.log)?;
        let word = if undo { "Undone" } else { "Done again" };
        self.log_mod(&format!("Top Model: {}, {}", word.to_lowercase(), many(n, "file")));
        match (stuck, most) {
            (0, 1) => Ok(format!("{word}: {last}.")),
            (0, _) => Ok(format!("{word}: everything, {}.", many(n, "file"))),
            (_, 1) => Err(why),
            _ => Err(format!("{word}: {}. {} could not be: {why}", many(n, "file"), many(stuck, "change"))),
        }
    }

    /// Does a change and writes it down, so it can be undone. How many files it hid.
    fn compare_change(&mut self, c: &mut Compare, home: &EngineHome, what: &str, files: Vec<Rename>) -> Result<usize, String> {
        if files.is_empty() {
            return Err("It wins already.".into());
        }
        let n = files.iter().filter(|f| f.hide).count();
        // Written first: a file is never hidden without a way back.
        c.log.done.push(Change { when: log_tab::local_time(&backup_stamp()), what: what.to_string(), files: files.clone() });
        let done = top::write_log(&home.root, &c.log).and_then(|()| self.compare_files(c, &files));
        if let Err(e) = done {
            c.log.done.pop();
            let _ = top::write_log(&home.root, &c.log);
            return Err(e);
        }
        // Another way was taken: what was undone before is no longer next.
        c.log.undone.clear();
        let _ = top::write_log(&home.root, &c.log);
        self.log_mod(&format!("Top Model: {what}, {} hidden", many(n, "file")));
        Ok(n)
    }

    /// Renames, and tells the lists of it. The fights are looked at again after (`compare_settle`).
    fn compare_files(&mut self, c: &mut Compare, files: &[Rename]) -> Result<(), String> {
        if self.running() {
            return Err("The game is running. Close it first.".into());
        }
        guard_write(&self.home.as_ref().ok_or("There is no home folder.")?.mods(), self.game().as_ref()).map_err(|e| e.to_string())?;
        c.index.write().unwrap_or_else(PoisonError::into_inner).apply(files)?;
        for r in files {
            let Some(keys) = self.folder_files.get_mut(&r.owner) else { continue };
            let hidden = format!("{}{}", r.key, top::HIDDEN);
            let (from, to) = if r.hide { (&r.key, &hidden) } else { (&hidden, &r.key) };
            if let Ok(at) = keys.binary_search(from) {
                keys.remove(at);
            }
            if let Err(at) = keys.binary_search(to) {
                keys.insert(at, to.clone());
            }
        }
        c.touched.extend(files.iter().map(|r| top::base(&r.key)));
        Ok(())
    }

    /// After a change: the clashes of the mod list, and the fights over the files that changed.
    fn compare_settle(&mut self, ctx: &egui::Context, c: &mut Compare) {
        let groups = std::mem::take(&mut c.touched);
        if groups.is_empty() {
            return;
        }
        self.recompute_clashes();
        // Other models may wear the textures that changed.
        c.pictures.retain(|(shot, _)| !groups.contains(&top::base(&shot.key)) && !top::is_model(&shot.key));
        c.turn += 1;
        if groups.len() > MANY || c.again.is_some() {
            // Comparing many files byte by byte takes a while.
            let (tx, rx) = channel();
            let (index, repaint) = (c.index.clone(), ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(index.read().unwrap_or_else(PoisonError::into_inner).fights());
                repaint.request_repaint();
            });
            c.again = Some(rx);
            return;
        }
        c.fights.retain(|f| !groups.contains(&top::base(&f.key)));
        let fresh: Vec<Fight> = groups.iter().filter_map(|k| c.index().fight(k)).collect();
        c.fights.extend(fresh);
        c.fights.sort_by(|a, b| a.key.cmp(&b.key));
    }

    fn turn_models(&self, c: &mut Compare, pair: &[Copy]) -> Result<(), String> {
        let (Some(home), Some(key)) = (&self.home, c.at.clone()) else { return Ok(()) };
        for child in &mut c.open {
            let _ = child.kill();
            let _ = child.wait();
        }
        c.open.clear();
        for (n, copy) in pair.iter().enumerate() {
            let dir = home.cache().join("top-model").join(format!("turn{n}"));
            let _ = std::fs::remove_dir_all(&dir);
            c.index().stage(&dir, &key, copy)?;
            c.open.push(viewer::open(&dir, &key)?);
        }
        Ok(())
    }
}

/// What a button of the page does.
enum Act {
    Keep,
    Use(Copy),
    Many(String, Vec<Rename>),
    /// Hides this copy (true), or brings it back.
    Away(Copy, bool),
    /// Brings back what one mod has hidden, or every one.
    Back(Option<usize>),
    Undo,
    UndoAll,
    Redo,
    RedoAll,
    Turn(Vec<Copy>),
}

fn compare_list(ui: &mut egui::Ui, c: &mut Compare) {
    if c.all {
        ui.add(egui::Label::new(small(if c.folder.is_empty() { "Every folder" } else { &c.folder })).truncate());
    } else {
        let (all, done) = c.rows.counts;
        ui.horizontal(|ui| {
            ui.label(small(format!("{} to look at, {done} settled", all - done)));
            if done > 0 {
                ui.checkbox(&mut c.show_kept, RichText::new("Show settled").small());
            }
        });
    }
    let tall = 34.0;
    let (mut to, mut into) = (None, None);
    let at = c.rows.rows.iter().position(|r| matches!(r, Row::File(k, _) if Some(k) == c.at.as_ref()));
    let mut area = egui::ScrollArea::vertical().id_salt("top-model-list").auto_shrink([false, false]);
    if let Some(at) = at.filter(|_| std::mem::take(&mut c.jump)) {
        let row = tall + ui.spacing().item_spacing.y;
        area = area.vertical_scroll_offset((at as f32 * row - ui.available_height() / 2.0).max(0.0));
    }
    area.show_rows(ui, tall, c.rows.rows.len(), |ui, shown| {
        for i in shown {
            let row = &c.rows.rows[i];
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), tall), Sense::click());
            let p = theme::p();
            let picked = Some(i) == at;
            ui.painter().rect_filled(rect, p.radius(4), if picked || resp.hovered() { p.selected } else { row_fill(i % 2 == 1) });
            let (top_line, under, ink) = match row {
                Row::Up => ("Back up a folder", String::new(), p.accent_text),
                Row::Folder(name) => (name.as_str(), String::new(), p.accent_text),
                Row::File(key, done) => (split(key).1, if *done { "Settled".to_string() } else { split(key).0.to_string() }, if *done { p.weak } else { p.text }),
            };
            let paint = ui.painter().with_clip_rect(rect.shrink2(Vec2::new(6.0, 0.0)).intersect(ui.clip_rect()));
            let (body, small) = (egui::TextStyle::Body.resolve(ui.style()), egui::TextStyle::Small.resolve(ui.style()));
            let y = if under.is_empty() { rect.center().y } else { rect.top() + 11.0 };
            paint.text(egui::pos2(rect.left() + 8.0, y), egui::Align2::LEFT_CENTER, top_line, body, ink);
            if !under.is_empty() {
                paint.text(egui::pos2(rect.left() + 8.0, rect.bottom() - 9.0), egui::Align2::LEFT_CENTER, under, small, p.weak);
            }
            let resp = if let Row::File(key, _) = row { resp.on_hover_text(key) } else { resp };
            if resp.clicked() {
                match row {
                    Row::Up => into = Some(split(&c.folder).0.to_string()),
                    Row::Folder(name) => into = Some(if c.folder.is_empty() { name.clone() } else { format!("{}/{name}", c.folder) }),
                    Row::File(key, _) => to = Some(key.clone()),
                }
            }
        }
    });
    if let Some(folder) = into {
        c.folder = folder;
    }
    if to.is_some() {
        c.go(to);
        c.jump = false;
    }
}
