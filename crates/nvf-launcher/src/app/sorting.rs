//! Sort: puts the mod list and the load order in order by `crate::sorter`'s rules. Its box shows
//! what would change first, each change of a winner with its reason and a tick, and the rules can
//! be changed there. A backup is made before anything moves.

use super::ask_boxes::{ask_box, buttons, small};
use super::config::Area;
use super::*;
use crate::beats::Beats;
use crate::plugin_facts;
use crate::sorter::{self, Cost, Reason, Rules, Verdict, OTHER};
use crate::values::{self, Costs};

/// Two mods or plugins whose winner changes, by name: `above` is over `below` now.
#[derive(Clone, Debug, PartialEq)]
struct Flip {
    above: String,
    below: String,
    count: usize,
    plugins: bool,
    /// Its reason has the numbers in it.
    told: bool,
    why: String,
    /// Whether it is ticked.
    on: bool,
}

/// A clash as it is to be: by name for the player's ticks, and why.
struct Way {
    clash: sorter::Clash,
    turn: bool,
    told: bool,
    why: Option<String>,
}

/// What pressing Sort would do.
#[derive(Default)]
struct Plan {
    rows: Vec<ModRow>,
    /// The load order's old places, in the new order.
    entries: Vec<usize>,
    flips: Vec<Flip>,
    /// Each one that gets another number: its name, the number it has and the new one.
    moves: Vec<(String, usize, usize)>,
    mods: usize,
    plugins: usize,
    /// Locked plugins that cannot keep their number, and why.
    held: Vec<String>,
}

impl Plan {
    /// What `order` changes: the moves, and the clashes with something to say about them.
    fn note(&mut self, names: &[&str], order: &[usize], ways: Vec<Way>, plugins: bool) {
        let mut now = vec![0; names.len()];
        for (at, &i) in order.iter().enumerate() {
            now[i] = at;
        }
        // One that only made room has not moved to the player: those are the ones that keep
        // their order to each other.
        let stay = longest_kept(order);
        self.moves.extend(order.iter().filter(|i| !stay.contains(i)).map(|&i| (names[i].to_string(), i, now[i])));
        for way in ways {
            let on = now[way.clash.above] > now[way.clash.below];
            let why = way.why.or_else(|| on.then(|| "It moves because the others do.".to_string()));
            if let Some(mut why) = why {
                if way.turn && !on {
                    why += " It can't, because of what others need or where you hold them.";
                }
                self.flips.push(Flip { above: names[way.clash.above].to_string(), below: names[way.clash.below].to_string(), count: way.clash.count, plugins, told: way.told, why, on });
            }
        }
    }
}

impl Open {
    /// Each clash by the rules and the player's ticks.
    fn ways(&self, rules: &Rules, beats: &Beats, clashes: &[sorter::Clash], items: &[sorter::Item], names: &[&str], word: &dyn Fn(usize) -> String) -> Vec<Way> {
        let way = |&clash: &sorter::Clash| {
            let (above, below) = (items[clash.above], items[clash.below]);
            let (upper, lower) = (names[clash.above], names[clash.below]);
            let (verdict, reason) = rules.judge(above, below, clash.cost, beats.says(upper, lower));
            let lost = clash.cost.map(|c| lost(c, upper, lower));
            let why = match (verdict, reason) {
                (Verdict::Stay, _) => None,
                (_, Reason::Said) => Some(format!("You said {upper} wins.")),
                (_, Reason::Kinds) => Some(format!("The rules put {} below {}. {}", word(above.kind), word(below.kind), lost.unwrap_or_default()).trim_end().to_string()),
                (Verdict::Turn, _) => lost,
                (_, Reason::Values) => lost.map(|l| format!("{l} More than that would change hands too, so it's your call.")),
                _ => Some("Much smaller, so it may be meant to win. Your call.".to_string()),
            };
            let turn = (verdict == Verdict::Turn) != self.ticked.contains(&(names[clash.above].to_string(), names[clash.below].to_string()));
            let told = reason != Reason::Small && clash.cost.is_some() && reason != Reason::Said;
            Way { clash, turn: turn && why.is_some(), told, why }
        };
        clashes.iter().map(way).collect()
    }
}

/// What an order costs, in words. `upper` is over `lower` now.
fn lost(c: Cost, upper: &str, lower: &str) -> String {
    let of = |n: usize, who: &str| if n == 0 { "nothing is lost".to_string() } else { format!("{who} loses {}", many(n, "change")) };
    format!("Now {}. The other way round, {}.", of(c.above, upper), of(c.below, lower))
}

/// The clashes the values tell of: those of two in the same part of the load order. `at` has each
/// compared plugin's place there.
fn weighed(costs: &Costs, at: &[usize], keys: &[String]) -> Vec<sorter::Clash> {
    let pairs = costs.iter().filter(|(_, c)| !c.harmless()).map(|(&(a, b), &cost)| (at[a], at[b], cost));
    pairs.filter(|(a, b, _)| keys[*a].ends_with(".esm") == keys[*b].ends_with(".esm")).map(|(above, below, cost)| sorter::Clash { above, below, count: cost.values(), cost: Some(cost) }).collect()
}

/// What of the lists the plan is made from; read when the box opens.
struct Seen {
    clashes: Vec<sorter::Clash>,
    plugin_clashes: Vec<sorter::Clash>,
    facts: Vec<Option<Arc<plugin_facts::Facts>>>,
    /// The plugins that are on, by their places in the load order, and what holding their values
    /// against each other came to. Until then `plugin_clashes` goes by the records' numbers.
    compared: Vec<usize>,
    reading: Option<Receiver<Arc<Costs>>>,
}

struct Open {
    mods: bool,
    plugins: bool,
    /// Each kind together, and with a separator over it in a list that has none.
    kinds: bool,
    all_moves: bool,
    /// Clashes the player ticked or unticked, against what the rules say.
    ticked: HashSet<(String, String)>,
    seen: Seen,
    plan: Plan,
}

#[derive(Default)]
pub(super) struct Sorting {
    rules: Option<Rules>,
    pub(super) beats: Option<Beats>,
    open: Option<Open>,
}

impl Sorting {
    pub(super) fn asks(&self) -> bool {
        self.open.is_some()
    }
}

/// A kind as the box writes it.
fn kind_word(tag: &str) -> &str {
    if tag == OTHER { "everything else" } else { tag }
}

/// A kind's separator.
fn heading(tag: &str) -> String {
    match tag {
        OTHER => "Everything else".into(),
        "script" => "Scripts and frameworks".into(),
        "ui" => "Menus and HUD".into(),
        "sound" | "video" | "animation" | "texture" | "model" | "creature" | "weapon" | "place" => plural(tag) + "s",
        "patch" => "Patches".into(),
        _ => plural(tag),
    }
}

fn plural(tag: &str) -> String {
    let mut c = tag.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn many(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

/// Every two mods that are on and both have a file the game reads, by their rows.
fn mod_clashes(rows: &[ModRow], files: &HashMap<String, Vec<String>>, among: &dyn Fn(&str) -> bool) -> Vec<sorter::Clash> {
    let mut owners: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, row) in rows.iter().enumerate().filter(|(_, r)| r.on && !r.separator && among(&r.name)) {
        for file in files.get(&row.name).into_iter().flatten() {
            owners.entry(file.as_str()).or_default().push(i);
        }
    }
    let mut pairs: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (_, who) in owners.into_iter().filter(|(file, who)| who.len() > 1 && !crate::mod_flags::not_for_the_game(file)) {
        for (n, &above) in who.iter().enumerate() {
            for &below in who[n + 1..].iter().filter(|&&b| b != above) {
                *pairs.entry((above, below)).or_default() += 1;
            }
        }
    }
    pairs.into_iter().map(|((above, below), count)| sorter::Clash { above, below, count, cost: None }).collect()
}

impl App {
    pub(super) fn sort_rules(&mut self) -> &Rules {
        let home = self.home.as_ref().map(|h| h.root.join(sorter::FILE));
        self.sorting.rules.get_or_insert_with(|| Rules::read(&home.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default()))
    }

    pub(super) fn keep_sort_rules(&mut self, rules: Rules) -> Result<(), String> {
        let home = self.home.as_ref().ok_or("There is no home folder to keep them in.")?;
        let path = home.root.join(sorter::FILE);
        guard_write(&path, self.game().as_ref()).map_err(|e| e.to_string())?;
        std::fs::write(&path, rules.text()).map_err(|e| format!("{}: {e}", path.display()))?;
        self.sorting.rules = Some(rules);
        Ok(())
    }

    /// Opens the box. `mods`: with the mod list ticked too, not only the plugins.
    pub(super) fn open_sort(&mut self, mods: bool) {
        let with_mods = mods;
        self.ensure_master_checks();
        let mods = self.home.as_ref().map(|h| h.mods());
        let paths = master_sources(mods.as_deref(), &self.mod_rows, &self.data_plugins);
        let facts: Vec<_> = self
            .mods
            .iter()
            .flat_map(|l| &l.entries)
            .map(|e| Some(e.name.to_ascii_lowercase()).filter(|k| !plugins::is_base_game_plugin(k)).and_then(|k| plugin_facts::read(paths.get(&k)?)))
            .collect();
        let on: Vec<bool> = self.mods.iter().flat_map(|l| &l.entries).map(|e| e.active).collect();
        let names: Vec<String> = self.mods.iter().flat_map(|l| &l.entries).map(|e| e.name.to_ascii_lowercase()).collect();
        let mut plugin_clashes = Vec::new();
        for (above, a) in facts.iter().enumerate().filter(|(i, _)| on[*i]) {
            for (below, b) in facts.iter().enumerate().skip(above + 1).filter(|(i, _)| on[*i]) {
                // The masters and the other plugins are two lists.
                if names[above].ends_with(".esm") != names[below].ends_with(".esm") {
                    continue;
                }
                let count = a.as_ref().zip(b.as_ref()).map_or(0, |(a, b)| plugin_facts::shared(a, b));
                if count > 0 {
                    plugin_clashes.push(sorter::Clash { above, below, count, cost: None });
                }
            }
        }
        let clashes = mod_clashes(&self.mod_rows, &self.folder_files, &|name| self.clashes.contains_key(name));
        // A list with separators has an order of the player's own.
        let kinds = !self.mod_rows.iter().any(|r| r.separator || r.locked);
        self.box_error = None;
        let compared: Vec<usize> = (0..names.len()).filter(|&i| on[i] && paths.contains_key(&names[i])).collect();
        let list: Vec<values::Source> = compared.iter().map(|&i| values::Source { name: names[i].clone(), path: paths[&names[i]].clone(), own: plugins::is_base_game_plugin(&names[i]), last: self.plugin_pins.anchored(&names[i]) }).collect();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(values::compare(&list));
        });
        let mut open = Open { mods: with_mods, plugins: true, kinds, all_moves: false, ticked: HashSet::new(), seen: Seen { clashes, plugin_clashes, facts, compared, reading: Some(rx) }, plan: Plan::default() };
        open.plan = self.sort_plan(&open);
        self.sorting.open = Some(open);
    }

    /// Makes the plan again, after the rules changed.
    pub(super) fn sort_again(&mut self) {
        if let Some(mut open) = self.sorting.open.take() {
            open.plan = self.sort_plan(&open);
            self.sorting.open = Some(open);
        }
    }

    /// Takes the values' answer when it is there.
    fn sort_values(&mut self, ctx: &egui::Context, open: &mut Open) {
        let Some(rx) = &open.seen.reading else { return };
        match rx.try_recv() {
            Ok(costs) => {
                let keys: Vec<String> = self.mods.iter().flat_map(|l| &l.entries).map(|e| e.name.to_ascii_lowercase()).collect();
                open.seen.plugin_clashes = weighed(&costs, &open.seen.compared, &keys);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => return ctx.request_repaint_after(Duration::from_millis(50)),
            // Nothing came of it: the records' numbers have to do.
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
        }
        open.seen.reading = None;
        open.plan = self.sort_plan(open);
    }

    /// The kind of plugin `key` in the rules. Only fixes, weather and lighting count: among the others the
    /// order is the player's own.
    fn plugin_kind(&self, rules: &Rules, key: &str, facts: Option<&plugin_facts::Facts>) -> usize {
        let own = self.plugin_home.get(key).and_then(|name| self.mod_tags.get(&name.to_ascii_lowercase()));
        rules.rank(match own {
            Some(tags) => ["fixes", "weather", "lighting"].into_iter().find(|t| tags.iter().any(|o| o.eq_ignore_ascii_case(t))),
            None => facts.and_then(plugin_facts::Facts::kind).filter(|k| *k != "patch"),
        })
    }

    fn sort_plan(&mut self, open: &Open) -> Plan {
        let rules = self.sort_rules().clone();
        let beats = self.beats().clone();
        let mut plan = Plan { rows: self.mod_rows.clone(), ..Plan::default() };
        if open.mods {
            self.plan_mods(open, &rules, &beats, &mut plan);
        }
        plan.entries = (0..self.mods.as_ref().map_or(0, |l| l.entries.len())).collect();
        if open.plugins {
            self.plan_plugins(open, &rules, &beats, &mut plan);
        }
        // What is ticked first, then the biggest.
        plan.flips.sort_by_key(|f| (!f.on, std::cmp::Reverse(f.count)));
        plan
    }

    fn plan_mods(&self, open: &Open, rules: &Rules, beats: &Beats, plan: &mut Plan) {
        let rows = &self.mod_rows;
        let item = |r: &ModRow| sorter::Item {
            kind: rules.rank(if r.separator { Vec::new() } else { self.shown_tags(&r.name) }),
            size: self.folder_files.get(&r.name).map_or(0, |f| f.iter().filter(|f| crate::mod_types::file_type(f).is_some()).count()),
        };
        let items: Vec<sorter::Item> = rows.iter().map(item).collect();
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        let ranks: Vec<usize> = items.iter().map(|i| if open.kinds && rules.kinds { i.kind } else { 0 }).collect();
        // Each separator's mods stay under it: of two in different groups nothing is said.
        let mut group = vec![0; rows.len()];
        for i in 1..rows.len() {
            group[i] = group[i - 1] + usize::from(rows[i].separator);
        }
        let near: Vec<sorter::Clash> = open.seen.clashes.iter().filter(|c| group[c.above] == group[c.below]).copied().collect();
        let ways = open.ways(rules, beats, &near, &items, &names, &|kind| kind_word(&rules.tags[kind]).to_string());
        let mut order: Vec<usize> = Vec::with_capacity(rows.len());
        let mut start = 0;
        while start < rows.len() {
            if rows[start].separator {
                order.push(start);
                start += 1;
                continue;
            }
            let end = (start..rows.len()).find(|&i| rows[i].separator).unwrap_or(rows.len());
            let pairs: Vec<(usize, usize)> = ways.iter().filter(|w| (start..end).contains(&w.clash.above)).map(|w| (w.clash.above - start, w.clash.below - start, w.turn)).map(|(a, b, turn)| if turn { (b, a) } else { (a, b) }).collect();
            let locked = (start..end).filter(|&i| rows[i].locked).map(|i| i - start).collect();
            order.extend(sorter::around(&sorter::sort(&ranks[start..end], &pairs, &[]), &locked).into_iter().map(|i| i + start));
            start = end;
        }
        let order = self.grouping.groups.together(rows, &order);
        plan.note(&names, &order, ways, false);
        plan.mods = plan.moves.len();
        let heads = open.kinds && rules.kinds && !rows.iter().any(|r| r.separator || r.locked);
        plan.rows.clear();
        let mut over = None;
        for &i in &order {
            if heads && over.is_none_or(|kind| items[i].kind > kind) {
                over = Some(items[i].kind);
                plan.rows.push(ModRow::divider(heading(&rules.tags[items[i].kind])));
            }
            plan.rows.push(rows[i].clone());
        }
    }

    fn plan_plugins(&self, open: &Open, rules: &Rules, beats: &Beats, plan: &mut Plan) {
        let names: Vec<&str> = self.mods.iter().flat_map(|l| &l.entries).map(|e| e.name.as_str()).collect();
        let keys: Vec<String> = names.iter().map(|n| n.to_ascii_lowercase()).collect();
        let items: Vec<sorter::Item> = keys.iter().zip(&open.seen.facts).map(|(key, facts)| sorter::Item { kind: self.plugin_kind(rules, key, facts.as_deref()), size: facts.as_ref().map_or(0, |f| f.changes.len()) }).collect();
        // The game's own first, then the masters, then the others.
        let part = |i: usize| if plugins::is_base_game_plugin(&keys[i]) { 0 } else { 1 + usize::from(!keys[i].ends_with(".esm")) };
        let ranks: Vec<usize> = (0..keys.len()).map(|i| part(i) * (rules.tags.len() + 1) + if part(i) == 0 { 0 } else { items[i].kind }).collect();
        let place: HashMap<&str, usize> = keys.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
        let mut needs = Vec::new();
        for (i, key) in keys.iter().enumerate() {
            if let Some(plugins::Masters::Listed(list)) = self.plugin_masters.get(key) {
                needs.extend(list.iter().filter_map(|m| place.get(m.to_ascii_lowercase().as_str())).map(|&m| (m, i)));
            }
        }
        let word = |kind: usize| if rules.tags[kind] == OTHER { "other plugins".to_string() } else { rules.tags[kind].clone() };
        let mut ways = open.ways(rules, beats, &open.seen.plugin_clashes, &items, &names, &word);
        // One that needs the other is below it for good.
        ways.retain(|w| !needs.contains(&(w.clash.above, w.clash.below)));
        let pairs: Vec<(usize, usize)> = ways.iter().map(|w| if w.turn { (w.clash.below, w.clash.above) } else { (w.clash.above, w.clash.below) }).collect();
        let sorted = sorter::sort(&ranks, &pairs, &needs);
        // The locked and the anchored ones go where the player holds them.
        let listed: Vec<String> = sorted.iter().map(|&i| names[i].to_string()).collect();
        let settled = plugin_pins::settle(&listed, &self.plugin_pins, &self.plugin_masters);
        plan.held = settled.moved.iter().map(|(key, why)| format!("{} is locked, but can't keep its number. {why}", place.get(key.as_str()).map_or(key.as_str(), |&i| names[i]))).collect();
        plan.held.sort();
        plan.entries = settled.order.iter().map(|&i| sorted[i]).collect();
        let before = plan.moves.len();
        let entries = plan.entries.clone();
        plan.note(&names, &entries, ways, true);
        plan.plugins = plan.moves.len() - before;
    }

    pub(super) fn sort_box(&mut self, ctx: &egui::Context) {
        let Some(mut open) = self.sorting.open.take() else { return };
        self.sort_values(ctx, &mut open);
        let reading = open.seen.reading.is_some();
        let (mut answer, mut rules, mut again) = ((false, false), false, false);
        let grouped = self.mod_rows.iter().any(|r| r.separator);
        let escape = ask_box(ctx, "box-sort", "Sort your mods and plugins?", 640.0, |ui| {
            ui.add(egui::Label::new("A tool, not a bible. It goes by what each mod is, says why, and you have the last word. Nothing moves until you press Sort, and a backup is made first.").wrap());
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                again |= ui.checkbox(&mut open.mods, "Mods").changed();
                again |= ui.checkbox(&mut open.plugins, "Plugins").changed();
                let heads = !grouped && !self.mod_rows.iter().any(|r| r.locked);
                let (words, tip) = if heads { ("Group by kind", "Puts mods of a kind together, with a separator over each kind.") } else { ("Put each kind together", "Under each separator, textures go with textures and so on. It's only tidier: the game still uses the same files.") };
                again |= ui.add_enabled(open.mods, egui::Checkbox::new(&mut open.kinds, words)).on_hover_text(tip).changed();
                rules = ui.add(theme::button(theme::Kind::Regular, "Config…")).on_hover_text("How Sort decides, your own answers, and what you hold in place.").clicked();
            });
            if grouped && open.mods {
                ui.label(small("Your separators stay, and every mod stays under its own."));
            }
            ui.add_space(8.0);
            if reading {
                // What there is of the plan goes by records only: not worth reading.
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Comparing what your plugins change…");
                    answer.1 = ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add(theme::button(theme::Kind::Regular, "Cancel")).clicked()).inner;
                });
                return;
            }
            let plan = &open.plan;
            let title = match plan.flips.iter().filter(|f| f.on).count() {
                0 => "The game uses the same files as now".to_string(),
                1 => "1 winner changes".to_string(),
                n => format!("{n} changes to which mod the game uses"),
            };
            ui.label(RichText::new(title).strong());
            if plan.flips.is_empty() {
                ui.label(small("Where two mods have the same file or record, the same mod is still used."));
            } else {
                ui.label(small("In each line, two of them have the same thing. Ticked: the game will use the other one. Not ticked: it stays as it is. A tick you change is remembered in Config."));
                egui::ScrollArea::vertical().id_salt("sort-flips").max_height((fit_to_screen(ctx).y - 420.0).clamp(150.0, 420.0)).auto_shrink([false, true]).show(ui, |ui| {
                    for flip in &plan.flips {
                        let pair = (flip.above.clone(), flip.below.clone());
                        let mut on = flip.on;
                        let text = format!("{} wins over {}", flip.above, flip.below);
                        let ticked = ui.horizontal(|ui| {
                            let tick = ui.add(egui::Checkbox::without_text(&mut on)).changed();
                            let label = ui.add(egui::Label::new(&text).truncate().sense(Sense::click())).on_hover_text(&text);
                            if label.clicked() {
                                on = !on;
                            }
                            tick || label.clicked()
                        });
                        if ticked.inner {
                            if !open.ticked.remove(&pair) {
                                open.ticked.insert(pair);
                            }
                            again = true;
                        }
                        let what = many(flip.count, if flip.plugins { "value" } else { "file" });
                        ui.horizontal(|ui| {
                            ui.add_space(24.0);
                            let line = if flip.told { flip.why.clone() } else { format!("{what}. {}", flip.why) };
                            ui.add(egui::Label::new(small(line)).truncate()).on_hover_text(&flip.why);
                        });
                    }
                });
            }
            for line in &plan.held {
                ui.add(egui::Label::new(RichText::new(line).small().color(theme::p().caution())).wrap());
            }
            ui.add_space(8.0);
            let moves = plan.moves.len();
            ui.label(RichText::new(if moves == 0 { "Nothing to move: it's all in order".into() } else { format!("{} and {} move", many(plan.mods, "mod"), many(plan.plugins, "plugin")) }).strong());
            if moves > 0 {
                ui.checkbox(&mut open.all_moves, RichText::new("Show them").small());
                if open.all_moves {
                    let tall = ui.text_style_height(&egui::TextStyle::Small);
                    egui::ScrollArea::vertical().id_salt("sort-moves").max_height(130.0).auto_shrink([false, true]).show_rows(ui, tall, moves, |ui, shown| {
                        for (name, from, to) in &plan.moves[shown] {
                            ui.add(egui::Label::new(small(format!("{name}: {} from {from} to {to}", if to < from { "up" } else { "down" }))).truncate());
                        }
                    });
                }
            }
            self.box_error_line(ui);
            answer = buttons(ui, "Sort", "Cancel");
        });
        if rules {
            self.open_config(Area::Sorting);
        }
        if answer.0 {
            match self.do_sort(&mut open.plan, &open.ticked) {
                Ok(()) => return,
                Err(e) => self.box_error = Some(e),
            }
        }
        if answer.1 || escape {
            return;
        }
        if again {
            open.plan = self.sort_plan(&open);
        }
        self.sorting.open = Some(open);
    }

    /// Backs the lists up, or says why nothing may move.
    pub(super) fn backup_first(&mut self) -> Result<(), String> {
        self.message = None;
        self.save_dated_backup();
        match self.message.take() {
            Some((said, true)) => Err(format!("Nothing was changed, because the backup could not be made. {said}")),
            _ => Ok(()),
        }
    }

    fn do_sort(&mut self, plan: &mut Plan, ticked: &HashSet<(String, String)>) -> Result<(), String> {
        // What the player ticked against the rules is an answer for the next time too.
        let mine: Vec<(String, String)> = plan.flips.iter().filter(|f| ticked.contains(&(f.above.clone(), f.below.clone()))).map(|f| if f.on { (f.above.clone(), f.below.clone()) } else { (f.below.clone(), f.above.clone()) }).collect();
        if !mine.is_empty() {
            mine.iter().for_each(|(winner, loser)| self.beats().set(winner, loser));
            self.keep_beats()?;
        }
        if plan.rows.iter().map(|r| &r.name).eq(self.mod_rows.iter().map(|r| &r.name)) && plan.entries.is_sorted() {
            self.message = Some(("Everything was in order already.".into(), false));
            return Ok(());
        }
        self.backup_first()?;
        self.mod_rows = std::mem::take(&mut plan.rows);
        if let Some(list) = &mut self.mods {
            list.entries = plan.entries.iter().map(|&i| list.entries[i].clone()).collect();
        }
        self.mod_sort = None;
        self.plugin_row_h.clear();
        self.mods_dirty = true;
        self.recompute_clashes();
        let said = format!("{} and {}", many(plan.mods, "mod"), many(plan.plugins, "plugin"));
        self.log_mod(&format!("sorted: moved {said}, {} winners changed", plan.flips.iter().filter(|f| f.on).count()));
        self.message = Some((format!("Sorted: {said} moved. Restore goes back to the list as it was."), false));
        Ok(())
    }
}

/// The most places that keep their order to each other in `order`: what did not move.
fn longest_kept(order: &[usize]) -> HashSet<usize> {
    // The longest rising run, by the smallest end of each length.
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; order.len()];
    for (at, &value) in order.iter().enumerate() {
        let len = ends.partition_point(|&e| order[e] < value);
        before[at] = len.checked_sub(1).map(|l| ends[l]);
        if len == ends.len() { ends.push(at) } else { ends[len] = at }
    }
    std::iter::successors(ends.last().copied(), |&at| before[at]).map(|at| order[at]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_left_its_place_counts_as_moved() {
        assert_eq!(longest_kept(&[0, 1, 2]).len(), 3);
        // One went from the top to the bottom: the others only made room.
        assert_eq!(longest_kept(&[1, 2, 3, 0]), HashSet::from([1, 2, 3]));
        assert_eq!(longest_kept(&[]).len(), 0);
    }

    #[test]
    fn every_two_mods_that_share_a_file_are_a_clash() {
        let mut rows: Vec<ModRow> = ["a", "b", "c", "off"].map(|n| ModRow::module(n, n != "off")).to_vec();
        rows.insert(1, ModRow::divider("b"));
        let files: HashMap<String, Vec<String>> = [("a", vec!["meshes/x.nif", "readme.txt"]), ("b", vec!["meshes/x.nif", "readme.txt"]), ("c", vec!["meshes/x.nif", "meshes/y.nif"]), ("off", vec!["meshes/x.nif"])]
            .into_iter()
            .map(|(n, f)| (n.to_string(), f.into_iter().map(str::to_string).collect()))
            .collect();
        let found: Vec<_> = mod_clashes(&rows, &files, &|_| true).into_iter().map(|c| (c.above, c.below, c.count)).collect();
        assert_eq!(found, [(0, 2, 1), (0, 3, 1), (2, 3, 1)]);
    }

    #[test]
    fn values_tell_only_of_two_in_the_same_part_of_the_list() {
        let keys = ["falloutnv.esm", "a.esm", "off.esp", "b.esp", "c.esp"].map(String::from);
        let some = Cost { above: 3, below: 1, both: 0 };
        let costs: Costs = [((1, 2), some), ((2, 3), some), ((1, 3), Cost::default())].into();
        let found = weighed(&costs, &[0, 1, 3, 4], &keys);
        assert_eq!(found, [sorter::Clash { above: 3, below: 4, count: 4, cost: Some(some) }]);
        assert_eq!(lost(some, "B", "C"), "Now B loses 3 changes. The other way round, C loses 1 change.");
    }

    #[test]
    fn every_kind_has_a_heading_of_its_own() {
        let rules = Rules::default();
        let heads: HashSet<String> = rules.tags.iter().map(|t| heading(t)).collect();
        assert_eq!(heads.len(), rules.tags.len());
        assert!(heads.contains("Textures") && heads.contains("Weather") && heads.contains("Patches"));
        assert!(heads.iter().all(|h| fnv_install::mod_order::is_listable(h)));
    }
}
