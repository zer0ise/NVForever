//! Changing a model from Top Model's page: here (`crate::model_edit`), or in NifSkope or Outfit
//! Studio, which get a copy with its textures. Either way the change goes into the mod only when
//! the player says so, and `crate::edits` can put it back.

use super::*;
use crate::edits::{self, Edit};
use crate::model_edit::{self as pieces, Piece};
use serde::{Deserialize, Serialize};
use std::time::Instant;

const SETUP: &str = "model-tools.json";
/// The mod that gets changed copies of the game's own models.
const OWN: &str = "Top Model edits";
const HERE: &str = "Top Model";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Program {
    NifSkope,
    BodySlide,
}

impl Program {
    fn name(self) -> &'static str {
        match self {
            Program::NifSkope => "NifSkope",
            Program::BodySlide => "BodySlide",
        }
    }

    /// The window that opens a model: BodySlide's is Outfit Studio, which comes with it.
    fn window(self) -> &'static str {
        match self {
            Program::NifSkope => "NifSkope",
            Program::BodySlide => "Outfit Studio",
        }
    }

    fn page(self) -> &'static str {
        match self {
            Program::NifSkope => "https://github.com/niftools/nifskope/releases",
            Program::BodySlide => "https://github.com/ousnius/BodySlide-and-Outfit-Studio/releases",
        }
    }

    /// The program for a model from the one the player picked. BodySlide and Outfit Studio are in
    /// one folder, so either will do.
    fn picked(self, picked: &Path) -> Option<PathBuf> {
        let name = picked.file_name()?.to_string_lossy().to_ascii_lowercase();
        if !name.ends_with(".exe") {
            return None;
        }
        match self {
            Program::NifSkope => name.contains("nifskope").then(|| picked.to_path_buf()),
            Program::BodySlide if name.contains("outfitstudio") => Some(picked.to_path_buf()),
            Program::BodySlide if name.contains("bodyslide") => {
                let other = picked.with_file_name(name.replace("bodyslide", "OutfitStudio"));
                other.is_file().then_some(other)
            }
            Program::BodySlide => None,
        }
    }
}

/// Whether the BodySlide beside `exe` is set up for another game: `TargetGame` in its `Config.xml`
/// is New Vegas at 1 [observed: BodySlide 5.8.0, which says 3 when set to Fallout 4; the order of
/// its games is documented in its source]. One that was never set up asks by itself.
fn for_another_game(exe: &Path) -> bool {
    let text = std::fs::read_to_string(exe.with_file_name("Config.xml")).unwrap_or_default();
    let game = text.split_once("<TargetGame>").and_then(|(_, rest)| rest.split_once('<')).and_then(|(n, _)| n.trim().parse::<i32>().ok());
    game.is_some_and(|n| n >= 0 && n != 1)
}

/// Where a program is, and whether the player always wants it, or Top Model, or to be asked.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Choice {
    path: Option<PathBuf>,
    window: Option<bool>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Setup {
    nifskope: Choice,
    bodyslide: Choice,
}

impl Setup {
    fn read(home: &Path) -> Setup {
        std::fs::read(home.join(SETUP)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn save(&self, home: &Path) -> Result<(), String> {
        let text = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        fnv_install::write_whole(&home.join(SETUP), &text).map_err(|e| e.to_string())
    }

    fn of(&mut self, p: Program) -> &mut Choice {
        match p {
            Program::NifSkope => &mut self.nifskope,
            Program::BodySlide => &mut self.bodyslide,
        }
    }
}

/// A model on its way to be changed: whose it is, and where its file is when it has one.
#[derive(Clone, Serialize, Deserialize)]
struct Source {
    key: String,
    /// The mod, or none for the game's own.
    owner: Option<String>,
    /// The file in the mod, `/` between folders. None when it is in an archive.
    file: Option<String>,
}

impl Source {
    fn name(&self) -> &str {
        split(&self.key).1
    }

    fn who(&self) -> &str {
        self.owner.as_deref().map_or("the game", columns::short_name)
    }

    fn saved_into(&self) -> &str {
        self.owner.as_deref().map_or(OWN, columns::short_name)
    }
}

/// A model that is open in another program. It is written down, so that closing the launcher
/// loses nothing.
#[derive(Clone, Serialize, Deserialize)]
struct Job {
    program: Program,
    source: Source,
}

fn job_dir(home: &Path) -> PathBuf {
    home.join("edits").join("open")
}

fn job_file(home: &Path, job: &Job) -> PathBuf {
    job.source.key.split('/').fold(job_dir(home).join("Data"), |p, part| p.join(part))
}

type Preview = (u64, Result<Model, String>);

struct Here {
    source: Source,
    copy: Copy,
    bytes: Arc<Vec<u8>>,
    was: Vec<Piece>,
    now: Vec<Piece>,
    model: Option<Arc<Model>>,
    why: Option<String>,
    trying: Option<Receiver<Preview>>,
    /// Grows with each change; the one the picture is of.
    turn: u64,
    shown: u64,
    /// The piece and the place whose texture is being picked, and what is typed.
    pick: Option<(usize, usize)>,
    find: String,
}

#[derive(Default)]
pub(super) struct Editing {
    setup: Setup,
    job: Option<Job>,
    /// When the open file was last looked at, and whether it is another one by now.
    looked: Option<(Instant, bool)>,
    ask: Option<(Program, Copy)>,
    always: bool,
    /// The list of changes is open.
    list: Option<Vec<Edit>>,
    here: Option<Here>,
    error: Option<String>,
}

impl Editing {
    pub(super) fn new(home: &Path) -> Editing {
        let job = std::fs::read(job_dir(home).join("job.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
        Editing { setup: Setup::read(home), job, ..Editing::default() }
    }

    pub(super) fn busy(&self) -> bool {
        self.here.is_some()
    }

    pub(super) fn asks(&self) -> bool {
        self.ask.is_some() || self.list.is_some()
    }
}

impl Compare {
    fn source(&self, home: &EngineHome, copy: &Copy) -> Option<Source> {
        let key = self.at.clone()?;
        let index = self.index();
        let owner = copy.owner.map(|i| index.mods[i].0.clone());
        let file = match (copy.at, &owner) {
            (At::Loose, Some(o)) => index.file_of(&key, copy).and_then(|p| Some(p.strip_prefix(home.mods().join(o)).ok()?.to_string_lossy().replace('\\', "/"))),
            _ => None,
        };
        Some(Source { key, owner, file })
    }
}

impl App {
    /// The two programs' buttons under a copy of a model.
    pub(super) fn edit_buttons(&mut self, ui: &mut egui::Ui, c: &mut Compare, copy: &Copy, running: bool) {
        ui.horizontal(|ui| {
            let hidden = copy.at == At::Hidden;
            for program in [Program::NifSkope, Program::BodySlide] {
                let tip = match program {
                    Program::NifSkope => "Change this model: hide a piece, swap its textures, move or size it. In Top Model, or in NifSkope.",
                    Program::BodySlide => "Change this model's shape in Outfit Studio, which comes with BodySlide.",
                };
                let why = if hidden { "Bring this copy back first." } else { "The game is running. Close it first." };
                if ui.add_enabled(!running && !hidden, theme::button(theme::Kind::Regular, RichText::new(format!("{}…", program.name())).small())).on_hover_text(tip).on_disabled_hover_text(why).clicked() {
                    c.editing.error = None;
                    let choice = c.editing.setup.of(program).clone();
                    match (choice.window, choice.path) {
                        (Some(true), Some(path)) if path.is_file() => self.edit_outside(c, program, copy),
                        (Some(false), _) => self.edit_here(c, copy),
                        _ => {
                            c.editing.always = false;
                            c.editing.ask = Some((program, *copy));
                        }
                    }
                }
            }
        });
    }

    /// The button that opens the list of changes.
    pub(super) fn edits_button(&mut self, ui: &mut egui::Ui, c: &mut Compare) {
        if ui.add(theme::button(theme::Kind::Regular, RichText::new("Model edits…").small())).on_hover_text("Every model you changed, each with a button that puts it back. Also where NifSkope and BodySlide are.").clicked() {
            self.edits_open(c);
        }
    }

    fn edits_open(&mut self, c: &mut Compare) {
        let Some(home) = &self.home else { return };
        c.editing.error = None;
        match edits::read(&home.root) {
            Ok(all) => c.editing.list = Some(all),
            Err(e) => c.said = Some((e, true)),
        }
    }

    // ---- The boxes

    pub(super) fn edit_boxes(&mut self, ctx: &egui::Context, c: &mut Compare) {
        if let Some((program, copy)) = c.editing.ask {
            self.edit_ask(ctx, c, program, &copy);
        } else if c.editing.list.is_some() {
            self.edit_list(ctx, c);
        }
    }

    /// Where the program is, with the buttons that set it.
    fn program_line(&mut self, ui: &mut egui::Ui, c: &mut Compare, program: Program) {
        let Some(home) = self.home.clone() else { return };
        let there = c.editing.setup.of(program).path.clone().filter(|p| p.is_file());
        match &there {
            Some(p) => ui.add(egui::Label::new(small(p.display().to_string())).truncate()).on_hover_text(p.display().to_string()),
            None => ui.add(egui::Label::new(small(format!("The launcher doesn't know where {} is yet.", program.name()))).wrap()),
        };
        if program == Program::BodySlide && there.as_deref().is_some_and(for_another_game) {
            ui.add(egui::Label::new(RichText::new("It's set up for another game. Open its Settings and pick Fallout New Vegas, or it looks for that game's skeleton.").small().color(theme::p().caution())).wrap());
        }
        ui.horizontal(|ui| {
            let words = if there.is_some() { "Change…".to_string() } else { format!("I have {}…", program.name()) };
            if ui.add(theme::button(theme::Kind::Regular, RichText::new(words).small())).clicked() {
                if let Some(picked) = pick_file(&format!("Where is {}? Pick its .exe", program.name())) {
                    match program.picked(&picked) {
                        Some(path) => {
                            c.editing.setup.of(program).path = Some(path);
                            c.editing.error = c.editing.setup.save(&home.root).err();
                        }
                        None => c.editing.error = Some(format!("That isn't {}. Pick {}.", program.name(), if program == Program::NifSkope { "NifSkope.exe" } else { "OutfitStudio.exe, in BodySlide's folder" })),
                    }
                }
            }
            if there.is_none() && ui.add(theme::button(theme::Kind::Regular, RichText::new("Get it").small())).on_hover_text("Opens its download page. Unpack it anywhere, then press the button beside this one.").clicked() {
                launch::open_url(program.page());
            }
        });
    }

    fn edit_ask(&mut self, ctx: &egui::Context, c: &mut Compare, program: Program, copy: &Copy) {
        let Some(source) = self.home.as_ref().and_then(|h| c.source(h, copy)) else {
            c.editing.ask = None;
            return;
        };
        let (mut here, mut window, mut cancel) = (false, false, false);
        let escape = ask_box(ctx, "box-model-tool", &format!("Change {}", source.name()), 520.0, |ui| {
            ui.add(egui::Label::new(small(format!("The copy from {}. Nothing changes until you save it, and Model edits can put it back.", source.who()))).wrap());
            ui.add_space(10.0);
            if program == Program::NifSkope {
                here = ui.add(gold_button("In Top Model", true)).clicked();
                ui.add(egui::Label::new(small("Hide a piece, swap its textures, move or size it, and see it as you go. Nothing to install.")).wrap());
                ui.add_space(12.0);
            }
            let ready = c.editing.setup.of(program).path.as_ref().is_some_and(|p| p.is_file());
            window = ui.add_enabled(ready, gold_button(&format!("In {}", program.window()), ready)).on_disabled_hover_text("Show the launcher where it is first.").clicked();
            let what = match program {
                Program::NifSkope => "Its own window, for everything else a model has inside.",
                Program::BodySlide => "Its own window. Push and pull the shape with brushes, and fit an outfit to a body.",
            };
            ui.add(egui::Label::new(small(what)).wrap());
            self.program_line(ui, c, program);
            ui.add_space(8.0);
            if program == Program::NifSkope || ready {
                ui.checkbox(&mut c.editing.always, RichText::new("Always do it this way").small()).on_hover_text("You can change this in Model edits.");
            }
            if let Some(e) = &c.editing.error {
                ui.add(egui::Label::new(RichText::new(e).small().color(theme::p().bad)).wrap());
            }
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| cancel = ui.add(theme::button(theme::Kind::Regular, "Cancel")).clicked());
        });
        if (here || window) && c.editing.always {
            c.editing.setup.of(program).window = Some(window);
            if let Some(home) = &self.home {
                let _ = c.editing.setup.save(&home.root);
            }
        }
        if here || window || cancel || escape {
            c.editing.ask = None;
        }
        if here {
            self.edit_here(c, copy);
        } else if window {
            self.edit_outside(c, program, copy);
        }
    }

    fn edit_list(&mut self, ctx: &egui::Context, c: &mut Compare) {
        let Some(all) = c.editing.list.take() else { return };
        let running = self.running();
        let (mut close, mut flip) = (false, None);
        let escape = ask_box(ctx, "box-model-edits", "Model edits", 600.0, |ui| {
            let mine: Vec<&Edit> = all.iter().rev().filter(|e| e.by != "xFix").collect();
            if mine.is_empty() {
                ui.label("You haven't changed any models yet.");
            } else {
                ui.add(egui::Label::new(small("Each one can be put back by itself, and done again.")).wrap());
            }
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(300.0).auto_shrink([false, true]).show(ui, |ui| {
                for (n, e) in mine.iter().enumerate() {
                    row_frame(theme::box_fill(ui, row_fill(n % 2 == 1)), Stroke::NONE).inner_margin(Margin::symmetric(10, 4)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let covered = edits::covered(&all, &e.id);
                            let word = if e.undone { "Do again" } else { "Put back" };
                            let why = if running { "The game is running. Close it first." } else { "Put back the newer change to this model first." };
                            if ui.add_enabled(!covered && !running, theme::button(theme::Kind::Regular, RichText::new(word).small())).on_disabled_hover_text(why).clicked() {
                                flip = Some(e.id.clone());
                            }
                            ui.vertical(|ui| {
                                let ink = if e.undone { theme::p().weak } else { theme::p().text };
                                ui.add(egui::Label::new(RichText::new(split(&e.file).1).color(ink)).truncate()).on_hover_text(&e.file);
                                let when = log_tab::local_time(e.id.split("--").next().unwrap_or(&e.id));
                                ui.add(egui::Label::new(small(format!("{}, in {}, {when}{}", e.by, columns::short_name(&e.owner), if e.undone { ", put back" } else { "" }))).truncate());
                            });
                        });
                    });
                }
            });
            ui.add_space(10.0);
            for program in [Program::NifSkope, Program::BodySlide] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(program.name()).strong());
                    let now = c.editing.setup.of(program).window;
                    let words = |w: Option<bool>| match w {
                        None => "Ask each time".to_string(),
                        Some(true) => format!("Always in {}", program.window()),
                        Some(false) => format!("Always in {HERE}"),
                    };
                    let mut pick = now;
                    egui::ComboBox::from_id_salt(("model-tool", program.name())).width(190.0).selected_text(RichText::new(words(now)).small()).show_ui(ui, |ui| {
                        for w in [None, Some(false), Some(true)] {
                            if !(program == Program::BodySlide && w == Some(false)) {
                                theme::selectable_value(ui, &mut pick, w, words(w));
                            }
                        }
                    });
                    if pick != now {
                        c.editing.setup.of(program).window = pick;
                        if let Some(home) = &self.home {
                            c.editing.error = c.editing.setup.save(&home.root).err();
                        }
                    }
                });
                self.program_line(ui, c, program);
                ui.add_space(6.0);
            }
            if let Some(e) = &c.editing.error {
                ui.add(egui::Label::new(RichText::new(e).small().color(theme::p().bad)).wrap());
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| close = ui.add(theme::button(theme::Kind::Regular, "Close")).clicked());
        });
        if let Some(id) = flip {
            self.edit_flip(ctx, c, &id);
        } else if !close && !escape {
            c.editing.list = Some(all);
        }
    }

    fn edit_flip(&mut self, ctx: &egui::Context, c: &mut Compare, id: &str) {
        let Some(home) = self.home.clone() else { return };
        match edits::flip(&home.root, id) {
            Ok(e) => {
                let name = split(&e.file).1.to_string();
                let said = if e.undone { format!("{name} is as it was before.") } else { format!("{name} is changed again.") };
                self.log_mod(&format!("Top Model: {said}"));
                self.edited(ctx, c, &e, !(e.fresh && e.undone));
                c.said = Some((said, false));
                self.edits_open(c);
            }
            Err(why) => {
                self.edits_open(c);
                c.editing.error = Some(why);
            }
        }
    }

    /// A model's file changed, came or went: the lists and pictures of it are made again.
    fn edited(&mut self, ctx: &egui::Context, c: &mut Compare, e: &Edit, there: bool) {
        let lower = e.file.to_ascii_lowercase();
        // Below `Data` in some mods.
        let key = lower.find("meshes/").map_or(lower.clone(), |i| lower[i..].to_string());
        if e.fresh {
            c.index.write().unwrap_or_else(PoisonError::into_inner).loose_file(&e.owner, &key, there);
            let files = self.folder_files.entry(e.owner.clone()).or_default();
            match (files.binary_search(&key), there) {
                (Err(at), true) => files.insert(at, key.clone()),
                (Ok(at), false) => {
                    files.remove(at);
                }
                _ => {}
            }
        }
        c.touched.insert(top::base(&key));
        self.compare_settle(ctx, c);
    }

    /// Saves a changed model into its mod. A model from an archive becomes a file of the mod, and
    /// the game's own one of the mod for them.
    fn edit_save(&mut self, ctx: &egui::Context, c: &mut Compare, source: &Source, by: &str, before: &[u8], after: &[u8]) -> Result<String, String> {
        if self.running() {
            return Err("The game is running. Close it first.".into());
        }
        if before == after {
            return Err("Nothing in it is different.".into());
        }
        let Some(home) = self.home.clone() else { return Err("There is no home folder.".into()) };
        let owner = match &source.owner {
            Some(o) => o.clone(),
            None if self.mod_rows.iter().any(|r| r.name == OWN) => OWN.to_string(),
            None => self.free_mod_name(&home, OWN),
        };
        let root = home.mods().join(&owner);
        guard_write(&root, self.game().as_ref()).map_err(|e| e.to_string())?;
        let file = match &source.file {
            Some(f) => f.clone(),
            None => {
                let inner = plugins::mod_content_root(&root);
                let inner = inner.strip_prefix(&root).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
                if inner.is_empty() { source.key.clone() } else { format!("{inner}/{}", source.key) }
            }
        };
        let fresh = source.file.is_none();
        let edit = Edit { id: backup_stamp(), by: by.into(), what: format!("changed {}", source.name()), owner: owner.clone(), file, fresh, undone: false };
        edits::make(&home.root, edit.clone(), (!fresh).then_some(before), after)?;
        if !self.mod_rows.iter().any(|r| r.name == owner) {
            self.mod_rows.push(ModRow::module(owner.clone(), true));
            c.index.write().unwrap_or_else(PoisonError::into_inner).mods.push((owner.clone(), true));
            self.mods_dirty = true;
        }
        self.log_mod(&format!("Top Model: changed {} in {owner} with {by}", source.name()));
        self.edited(ctx, c, &edit, true);
        Ok(format!("Saved {} into {}. Model edits can put it back.", source.name(), columns::short_name(&owner)))
    }

    // ---- In another program

    fn edit_outside(&mut self, c: &mut Compare, program: Program, copy: &Copy) {
        c.said = Some(match self.edit_start(c, program, copy) {
            Ok(said) => (said, false),
            Err(e) => (e, true),
        });
    }

    fn edit_start(&mut self, c: &mut Compare, program: Program, copy: &Copy) -> Result<String, String> {
        if let Some(job) = &c.editing.job {
            return Err(format!("{} is still open in {}. Use its changes or throw them away first.", job.source.name(), job.program.window()));
        }
        let home = self.home.clone().ok_or("There is no home folder.")?;
        let source = c.source(&home, copy).ok_or("Pick a model first.")?;
        let exe = c.editing.setup.of(program).path.clone().ok_or("The launcher doesn't know where it is.")?;
        let dir = job_dir(&home.root);
        guard_write(&dir, self.game().as_ref()).map_err(|e| e.to_string())?;
        let at = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| at(&dir, e))?;
        }
        let bytes = c.index().read(&source.key, copy)?;
        // With `meshes` and `textures` beside each other, as both programs look for them.
        c.index().stage(&dir.join("Data"), &source.key, copy)?;
        std::fs::write(dir.join("before.nif"), &bytes).map_err(|e| at(&dir, e))?;
        let job = Job { program, source };
        std::fs::write(dir.join("job.json"), serde_json::to_vec(&job).map_err(|e| e.to_string())?).map_err(|e| at(&dir, e))?;
        let mut command = std::process::Command::new(&exe);
        command.arg(job_file(&home.root, &job));
        if let Some(folder) = exe.parent() {
            command.current_dir(folder);
        }
        if let Err(e) = command.spawn() {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(at(&exe, e));
        }
        self.log_mod(&format!("Top Model: opened {} in {}", job.source.name(), program.window()));
        c.editing.looked = None;
        let said = format!("Opening {} in {}…", job.source.name(), program.window());
        c.editing.job = Some(job);
        Ok(said)
    }

    /// The line over the page while a model is open elsewhere.
    pub(super) fn edit_strip(&mut self, ui: &mut egui::Ui, c: &mut Compare) {
        let (Some(job), Some(home)) = (c.editing.job.clone(), self.home.clone()) else { return };
        let dir = job_dir(&home.root);
        let file = job_file(&home.root, &job);
        let changed = match c.editing.looked {
            Some((when, changed)) if when.elapsed() < Duration::from_millis(800) => changed,
            _ => {
                let changed = matches!((std::fs::read(&file), std::fs::read(dir.join("before.nif"))), (Ok(a), Ok(b)) if a != b);
                c.editing.looked = Some((Instant::now(), changed));
                changed
            }
        };
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        let (mut save, mut drop) = (false, false);
        row_frame(theme::box_fill(ui, theme::p().selected), Stroke::new(1.0, theme::p().gold_dim)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let words = if changed { format!("{} was saved in {}.", job.source.name(), job.program.window()) } else { format!("{} is open in {}. Save it there over the same file, then come back here.", job.source.name(), job.program.window()) };
                ui.label(words);
                save = ui.add_enabled(changed, gold_button("Use my changes", changed)).on_hover_text(format!("Puts it into {}. The old one is kept.", job.source.saved_into())).on_disabled_hover_text("Nothing was saved there yet.").clicked();
                drop = ui.add(theme::button(theme::Kind::Regular, if changed { "Throw them away" } else { "Never mind" })).clicked();
            });
        });
        ui.add_space(4.0);
        if save {
            let both = std::fs::read(&file).and_then(|a| Ok((a, std::fs::read(dir.join("before.nif"))?))).map_err(|e| e.to_string());
            let done = both.and_then(|(after, before)| {
                pieces::pieces(&after).map_err(|e| format!("What {} saved can't be read, so nothing was changed. {e}", job.program.window()))?;
                self.edit_save(ui.ctx(), c, &job.source, job.program.window(), &before, &after)
            });
            drop = done.is_ok();
            c.said = Some(done.map_or_else(|e| (e, true), |said| (said, false)));
        }
        if drop {
            // The program may hold a file of it; what is left goes when the next one is opened.
            let _ = std::fs::remove_file(dir.join("job.json"));
            let _ = std::fs::remove_dir_all(&dir);
            c.editing.job = None;
        }
    }

    // ---- Here

    fn edit_here(&mut self, c: &mut Compare, copy: &Copy) {
        let Some(source) = self.home.as_ref().and_then(|h| c.source(h, copy)) else { return };
        let read = c.index().read(&source.key, copy).and_then(|b| pieces::pieces(&b).map(|p| (b, p)));
        match read {
            Ok((bytes, was)) => {
                let shot = Shot { key: source.key.clone(), copy: *copy, game: false };
                let model = c.picture(&shot).and_then(|p| if let Ok(Seen::Model(m, _)) = p { Some(m.clone()) } else { None });
                let turn = u64::from(model.is_none());
                c.editing.here = Some(Here { source, copy: *copy, bytes: Arc::new(bytes), now: was.clone(), was, model, why: None, trying: None, turn, shown: 0, pick: None, find: String::new() });
                c.drawn = [None, None];
            }
            Err(e) => c.said = Some((e, true)),
        }
    }

    /// The page's right side while a model is changed here: its picture, and its pieces.
    pub(super) fn edit_page(&mut self, ui: &mut egui::Ui, c: &mut Compare, running: bool) {
        let Some(mut h) = c.editing.here.take() else { return };
        h.follow(ui.ctx(), c);
        ui.horizontal(|ui| {
            ui.label(RichText::new(h.source.name()).strong());
            ui.add(egui::Label::new(small(format!("The copy from {}", h.source.who()))).truncate());
        });
        let room = ui.available_size();
        let side = (room.x * 0.42).clamp(220.0, 420.0);
        let (mut save, mut cancel, mut back) = (false, false, false);
        ui.allocate_ui_with_layout(room, Layout::left_to_right(Align::Min), |ui| {
            let wide = (room.x - side - 16.0).max(120.0);
            ui.allocate_ui_with_layout(Vec2::new(wide, room.y), Layout::top_down(Align::Min), |ui| {
                ui.set_width(wide);
                h.picture(ui, c, Vec2::new(wide, (room.y - 40.0).max(120.0)));
                ui.label(small("Drag to turn, scroll to zoom, double-click to reset."));
            });
            ui.separator();
            ui.allocate_ui_with_layout(Vec2::new(side, room.y), Layout::top_down(Align::Min), |ui| {
                ui.set_width(side);
                let changed = h.now != h.was;
                let fine = h.trying.is_none() && h.shown == h.turn && h.why.as_deref().is_none_or(|w| w == model_read::EMPTY);
                ui.horizontal_wrapped(|ui| {
                    save = ui.add_enabled(changed && !running && fine, gold_button("Save", changed)).on_hover_text(format!("Puts it into {}. The old one is kept.", h.source.saved_into())).on_disabled_hover_text(if running { "The game is running. Close it first." } else { "Nothing is changed yet." }).clicked();
                    back = ui.add_enabled(changed, theme::button(theme::Kind::Regular, "Start over")).clicked();
                    cancel = ui.add(theme::button(theme::Kind::Regular, if changed { "Cancel" } else { "Back" })).clicked();
                });
                ui.add_space(4.0);
                if h.pick.is_some() {
                    pick_texture(ui, c, &mut h);
                } else {
                    egui::ScrollArea::vertical().id_salt("model-pieces").auto_shrink([false, false]).show(ui, |ui| {
                        for i in 0..h.now.len() {
                            piece_rows(ui, &mut h, i);
                        }
                    });
                }
            });
        });
        if back {
            h.now.clone_from(&h.was);
            h.pick = None;
            h.turn += 1;
        }
        if save {
            let done = pieces::apply(&h.bytes, &h.now).and_then(|after| self.edit_save(ui.ctx(), c, &h.source, HERE, &h.bytes, &after));
            cancel = done.is_ok();
            c.said = Some(done.map_or_else(|e| (e, true), |said| (said, false)));
        }
        if cancel {
            c.drawn = [None, None];
        } else {
            c.editing.here = Some(h);
        }
    }
}

impl Here {
    /// Takes the picture that was asked for, and asks for the next when something changed since.
    fn follow(&mut self, ctx: &egui::Context, c: &mut Compare) {
        if let Some((turn, made)) = self.trying.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.trying = None;
            self.shown = turn;
            c.drawn[0] = None;
            match made {
                Ok(m) => (self.model, self.why) = (Some(Arc::new(m)), None),
                Err(e) => (self.model, self.why) = (None, Some(e)),
            }
        }
        if self.trying.is_none() && self.shown != self.turn {
            let (tx, rx) = channel();
            let (bytes, now, turn, index, ctx) = (self.bytes.clone(), self.now.clone(), self.turn, c.index.clone(), ctx.clone());
            std::thread::spawn(move || {
                let made = pieces::apply(&bytes, &now).and_then(|b| model_read::read(&b, &mut |key| index.read().unwrap_or_else(PoisonError::into_inner).used(key)));
                let _ = tx.send((turn, made));
                ctx.request_repaint();
            });
            self.trying = Some(rx);
        }
    }

    fn picture(&self, ui: &mut egui::Ui, c: &mut Compare, size: Vec2) {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let before = c.view;
        let (by, wheel) = (resp.drag_delta(), if resp.hovered() { ui.input(|i| i.smooth_scroll_delta().y) } else { 0.0 });
        c.view = c.view.turned(by.x, by.y).closer((wheel * 0.004).exp());
        if resp.double_clicked() {
            c.view = View::START;
        }
        if c.view != before {
            c.moved = ui.input(|i| i.time);
        }
        ui.painter().rect_filled(rect, theme::p().radius(4), Color32::from_rgb(46, 48, 53));
        if let Some(model) = &self.model {
            let shot = Shot { key: format!("{}#{}", self.source.key, self.shown), copy: self.copy, game: false };
            let picture = c.draw(ui.ctx(), 0, &shot, model, rect.size());
            ui.painter().image(picture, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        } else if let Some(why) = &self.why {
            let ink = Color32::from_gray(210);
            let words = ui.painter().layout(why.clone(), egui::TextStyle::Body.resolve(ui.style()), ink, rect.width() - 30.0);
            ui.painter().galley(rect.center() - words.size() / 2.0, words, ink);
        }
        if self.trying.is_some() {
            egui::Spinner::new().paint_at(ui, egui::Rect::from_center_size(rect.right_top() + Vec2::new(-20.0, 20.0), Vec2::splat(20.0)));
        }
    }
}

/// One piece: whether it shows, its textures, and where it stands.
fn piece_rows(ui: &mut egui::Ui, h: &mut Here, i: usize) {
    let (mut changed, mut pick) = (false, None);
    let few = h.now.len() <= 3;
    let edited = h.now[i] != h.was[i];
    let p = &mut h.now[i];
    ui.horizontal_top(|ui| {
        let mut shown = !p.hidden;
        if ui.checkbox(&mut shown, "").on_hover_text("Untick to hide this piece. It stays in the file.").changed() {
            p.hidden = !shown;
            changed = true;
        }
        let ink = if edited { theme::p().accent_text } else { theme::p().text };
        ui.vertical(|ui| {
            egui::CollapsingHeader::new(RichText::new(&p.name).color(ink)).id_salt(("piece", i)).default_open(few).show(ui, |ui| {
                if let Some((_, names)) = &p.textures {
                    // The places that shapes mostly leave empty only take room.
                    for (slot, name) in names.iter().enumerate().filter(|(slot, name)| *slot < 3 || !name.is_empty()) {
                        let what = pieces::SLOTS.get(slot).copied().unwrap_or("Texture");
                        ui.horizontal(|ui| {
                            if ui.add(theme::button(theme::Kind::Regular, RichText::new("Swap…").small())).on_hover_text(format!("Pick another texture for: {what}.")).clicked() {
                                pick = Some((i, slot));
                            }
                            ui.vertical(|ui| {
                                ui.label(small(what));
                                let file = name.rsplit(['\\', '/']).next().unwrap_or(name);
                                ui.add(egui::Label::new(RichText::new(if name.is_empty() { "None" } else { file }).small()).truncate()).on_hover_text(name.as_str());
                            });
                        });
                    }
                } else {
                    ui.label(small("Its textures can't be swapped here."));
                }
                if p.worn {
                    ui.add(egui::Label::new(small("It's worn, so the skeleton places it. It can't be moved here.")).wrap());
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(small("Move"));
                        for (v, axis) in p.at.iter_mut().zip(["Left and right", "Front and back", "Up and down"]) {
                            changed |= ui.add(egui::DragValue::new(v).speed(0.1).max_decimals(2)).on_hover_text(format!("{axis}. Drag, or click and type.")).changed();
                        }
                        ui.label(small("Size"));
                        changed |= ui.add(egui::DragValue::new(&mut p.scale).speed(0.01).range(0.01..=100.0).max_decimals(3)).on_hover_text("1 is its own size. Drag, or click and type.").changed();
                    });
                }
            });
        });
    });
    ui.add_space(2.0);
    if changed {
        h.turn += 1;
    }
    if pick.is_some() {
        h.pick = pick;
        h.find = String::new();
    }
}

/// The list of textures to pick one from.
fn pick_texture(ui: &mut egui::Ui, c: &Compare, h: &mut Here) {
    let Some((i, slot)) = h.pick else { return };
    ui.label(RichText::new(format!("{}: {}", h.now[i].name, pieces::SLOTS.get(slot).copied().unwrap_or("Texture"))).strong());
    let (mut to, mut leave) = (None, false);
    ui.horizontal(|ui| {
        leave = ui.add(theme::button(theme::Kind::Regular, RichText::new("Back to the pieces").small())).clicked();
        if slot > 0 && ui.add(theme::button(theme::Kind::Regular, RichText::new("Use none").small())).clicked() {
            to = Some(String::new());
        }
    });
    ui.add(theme::text_line(&mut h.find).hint_text("Find a texture").desired_width(f32::INFINITY));
    let find = h.find.trim().to_lowercase().replace('\\', "/");
    let words: Vec<&str> = find.split_whitespace().collect();
    // Before anything is typed, those in the same folder as the one it has.
    let now = h.now[i].textures.as_ref().map(|(_, t)| t[slot].to_lowercase().replace('\\', "/")).unwrap_or_default();
    let near = now.rsplit_once('/').map(|(d, _)| format!("{d}/")).unwrap_or_default();
    let index = c.index();
    let fits = |k: &&String| k.ends_with(".dds") && if words.is_empty() { !near.is_empty() && k.contains(&near) } else { words.iter().all(|w| k.contains(w)) };
    let found: Vec<&String> = index.all.iter().filter(fits).take(200).collect();
    ui.label(small(match (found.len(), words.is_empty()) {
        (0, true) => "Type part of a name.".to_string(),
        (0, false) => "Nothing has that name.".into(),
        (_, true) => "In the same folder:".into(),
        (200, _) => "The first 200. Type more to narrow it down.".into(),
        (n, _) => many(n, "texture"),
    }));
    egui::ScrollArea::vertical().id_salt("model-textures").auto_shrink([false, false]).show(ui, |ui| {
        for key in found {
            if ui.add(theme::selectable(theme::Kind::Regular, *key == now, RichText::new(split(key).1).small())).on_hover_text(key).clicked() {
                to = Some(key.replace('/', "\\"));
            }
        }
    });
    if let Some(name) = to {
        if let Some((set, _)) = h.now[i].textures {
            // Pieces with the same set wear the same.
            for (_, names) in h.now.iter_mut().filter_map(|p| p.textures.as_mut()).filter(|(s, _)| *s == set) {
                names[slot].clone_from(&name);
            }
        }
        h.turn += 1;
        leave = true;
    }
    if leave {
        h.pick = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_known_by_its_file() {
        let nif = |p: &str| Program::NifSkope.picked(Path::new(p)).is_some();
        assert!(nif("C:/x/NifSkope.exe") && nif("C:/x/NifSkope 2.exe") && !nif("C:/x/NifSkope.zip") && !nif("C:/x/OutfitStudio.exe"));
        assert!(Program::BodySlide.picked(Path::new("C:/x/OutfitStudio x64.exe")).is_some());
        assert!(Program::BodySlide.picked(Path::new("C:/not/there/BodySlide.exe")).is_none(), "Outfit Studio isn't beside it");
        assert!(Program::BodySlide.picked(Path::new("C:/x/NifSkope.exe")).is_none());
    }

    #[test]
    fn a_bodyslide_for_another_game_is_noticed() {
        let dir = std::env::temp_dir().join(format!("nvf-bodyslide-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("OutfitStudio.exe");
        let with = |n: &str| {
            std::fs::write(dir.join("Config.xml"), format!("<Config>\n    <TargetGame>{n}</TargetGame>\n</Config>")).unwrap();
            for_another_game(&exe)
        };
        assert!(with("3") && !with("1") && !with("-1"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!for_another_game(&exe), "it was never set up");
    }

    #[test]
    fn an_older_setup_file_reads() {
        let s: Setup = serde_json::from_str(r#"{"nifskope":{"window":true}}"#).unwrap();
        assert_eq!((s.nifskope.window, s.bodyslide.window, s.nifskope.path), (Some(true), None, None));
    }
}
