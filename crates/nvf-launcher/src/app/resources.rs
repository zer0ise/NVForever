//! The Resources tab's own links: the player pastes one, the field finds the address in it and
//! offers a name, and it becomes a button. Kept in `resources.txt` in the home, one a line:
//! the name, a tab, the address.

use super::*;

const FILE: &str = "resources.txt";
const HINT: &str = "Add a link to a mod, mod author, youtube video, whatever you like.";
const LONGEST_NAME: usize = 60;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Link {
    name: String,
    url: String,
}

#[derive(Default)]
pub(super) struct Resources {
    /// Read when the tab opens first.
    links: Option<Vec<Link>>,
    typed: String,
    /// The name offered for the link in the field, until the player writes one.
    name: String,
    named: bool,
    /// The link being changed, by its place.
    editing: Option<usize>,
}

/// The address in `text`, and the name that goes with it: `[Name](https://...)`, `Name https://...`,
/// or an address alone, with or without its `https://`.
fn link_in(text: &str) -> Option<Link> {
    let text = text.trim();
    let start = ["https://", "http://"].iter().filter_map(|s| text.to_ascii_lowercase().find(s)).min();
    let (before, rest) = match start {
        Some(at) => (text.get(..at)?, text.get(at..)?),
        // `youtube.com/watch?v=...`: one word with a dot in its first part.
        None if !text.contains(char::is_whitespace) => ("", text),
        None => return None,
    };
    let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '|')).unwrap_or(rest.len());
    let mut address = &rest[..end];
    // The bracket of `(https://...)`, not one of the address's own.
    while address.ends_with([',', '.', ';', '!', ']', '\'']) || (address.ends_with(')') && address.matches(')').count() > address.matches('(').count()) {
        address = &address[..address.len() - 1];
    }
    let bare = address.split_once("://").map_or(address, |(_, a)| a);
    let host = bare.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    let good = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    // A name with a dot: no user name, no port, no bare number.
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() < 2 || !parts.iter().all(|p| good(p)) || !parts.last()?.bytes().all(|b| b.is_ascii_alphabetic()) || address.len() > 2000 || address.chars().any(char::is_control) {
        return None;
    }
    let url = format!("https://{host}{}", &bare[host.len()..]);
    let own = before.trim().trim_end_matches(['(', '<', '-', ':', '|']).trim().trim_start_matches('[').trim_end_matches(']').trim();
    let name = if own.is_empty() { name_of(&host, &url) } else { own.to_string() };
    Some(Link { name: tidy(&name), url })
}

/// The address of a page in `text`, always `https://`.
pub(super) fn page_in(text: &str) -> Option<String> {
    link_in(text).map(|l| l.url).filter(|u| launch::is_web_url(u))
}

/// The site an address is on, as people say it.
pub(super) fn site_of(url: &str) -> &str {
    let host = url.split_once("://").map_or(url, |(_, a)| a).split(['/', '?', '#']).next().unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host)
}

/// A name for an address that came without one.
fn name_of(host: &str, url: &str) -> String {
    let site = host.strip_prefix("www.").unwrap_or(host);
    let after = url.splitn(4, '/').nth(3).unwrap_or_default();
    let path: Vec<&str> = after.split(['?', '#']).next().unwrap_or_default().split('/').filter(|p| !p.is_empty()).collect();
    match (site, &path[..]) {
        ("nexusmods.com", [.., "mods", id]) => format!("Nexus mod {id}"),
        ("nexusmods.com", [.., "users", _] | ["profile", ..]) => format!("Nexus: {}", path.last().unwrap_or(&"author")),
        ("youtube.com" | "m.youtube.com", [at, ..]) if at.starts_with('@') => format!("YouTube: {}", &at[1..]),
        ("youtube.com" | "m.youtube.com" | "youtu.be", [_, ..]) => "YouTube video".into(),
        ("github.com", [owner, repo, ..]) => format!("{owner}/{repo}"),
        ("discord.gg", _) => "Discord".into(),
        _ => site.to_string(),
    }
}

/// One line, and not longer than a button should be.
fn tidy(name: &str) -> String {
    let name = name.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    name.chars().take(LONGEST_NAME).collect::<String>().trim().to_string()
}

fn read(text: &str) -> Vec<Link> {
    text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(name, url)| {
        let url = link_in(url)?.url;
        Some(Link { name: Some(tidy(name)).filter(|n| !n.is_empty())?, url })
    }).collect()
}

fn text(links: &[Link]) -> String {
    links.iter().map(|l| format!("{}\t{}\n", l.name, l.url)).collect()
}

impl App {
    /// The player's own links, as more buttons after the project's.
    pub(super) fn own_links(&mut self, ui: &mut egui::Ui) {
        if self.resources.links.is_none() {
            let kept = self.home.as_ref().and_then(|h| std::fs::read_to_string(h.root.join(FILE)).ok()).unwrap_or_default();
            self.resources.links = Some(read(&kept));
        }
        let (mut edit, mut remove) = (None, None);
        for (i, link) in self.resources.links.iter().flatten().enumerate() {
            let button = ui.add(theme::button(theme::Kind::Regular, &link.name)).on_hover_text(format!("{}\nRight-click to change or remove it.", link.url));
            if button.clicked() {
                launch::open_url(&link.url);
            }
            button.context_menu(|ui| {
                if ui.add(theme::button(theme::Kind::Regular, "Change")).on_hover_text("Puts it back in the field below.").clicked() {
                    edit = Some(i);
                    ui.close();
                }
                if ui.add(theme::button(theme::Kind::Regular, "Copy the link")).clicked() {
                    ui.ctx().copy_text(link.url.clone());
                    ui.close();
                }
                if ui.add(theme::button(theme::Kind::Regular, "Remove")).clicked() {
                    remove = Some(i);
                    ui.close();
                }
            });
        }
        if let Some(link) = edit.and_then(|i| self.resources.links.as_ref()?.get(i).cloned()) {
            (self.resources.typed, self.resources.name, self.resources.named, self.resources.editing) = (link.url, link.name, true, edit);
        } else if let Some(i) = remove {
            let mut links = self.resources.links.clone().unwrap_or_default();
            let gone = links.remove(i);
            self.keep_links(links, format!("Removed {}.", gone.name));
        }
    }

    /// The field that takes a new one.
    pub(super) fn link_field(&mut self, ui: &mut egui::Ui) {
        let field = ui.add(egui::TextEdit::singleline(&mut self.resources.typed).hint_text(HINT).desired_width(f32::INFINITY));
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if self.resources.typed.trim().is_empty() {
            (self.resources.named, self.resources.editing) = (false, None);
            return;
        }
        let Some(found) = link_in(&self.resources.typed) else {
            ui.label(RichText::new("No link in that yet. Paste the page's address.").small().color(theme::p().weak));
            return;
        };
        if !self.resources.named {
            self.resources.name.clone_from(&found.name);
        }
        ui.label(RichText::new(&found.url).small().color(theme::p().good));
        let mut add = enter;
        ui.horizontal(|ui| {
            ui.label("Name");
            let name = ui.add(egui::TextEdit::singleline(&mut self.resources.name).char_limit(LONGEST_NAME).desired_width((ui.available_width() - 90.0).clamp(80.0, 260.0)));
            self.resources.named |= name.changed();
            add |= name.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            add |= ui.add(gold_button(if self.resources.editing.is_some() { "Save" } else { "Add" }, true)).clicked();
        });
        if add {
            self.add_link(found);
        }
    }

    fn add_link(&mut self, found: Link) {
        let name = Some(tidy(&self.resources.name)).filter(|n| !n.is_empty()).unwrap_or(found.name);
        let link = Link { name, url: found.url };
        let mut links = self.resources.links.clone().unwrap_or_default();
        let place = self.resources.editing.filter(|&i| i < links.len());
        if let Some(there) = links.iter().enumerate().find(|(i, l)| Some(*i) != place && l.url == link.url) {
            self.message = Some((format!("You have that link already: {}.", there.1.name), false));
            return;
        }
        let said = match place {
            Some(i) => {
                links[i] = link.clone();
                format!("Saved {}.", link.name)
            }
            None => {
                links.push(link.clone());
                format!("Added {}.", link.name)
            }
        };
        if self.keep_links(links, said) {
            let links = self.resources.links.take();
            self.resources = Resources { links, ..Resources::default() };
        }
    }

    fn keep_links(&mut self, links: Vec<Link>, said: String) -> bool {
        let Some(path) = self.home.as_ref().map(|h| h.root.join(FILE)) else { return false };
        match guard_write(&path, self.game().as_ref()).map_err(|e| e.to_string()).and_then(|_| write_whole(&path, text(&links).as_bytes()).map_err(|e| format!("{}: {e}", path.display()))) {
            Ok(()) => {
                self.resources.links = Some(links);
                self.resources.editing = None;
                self.message = Some((said, false));
                true
            }
            Err(e) => {
                self.message = Some((e, true));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_found_in_what_was_pasted() {
        let is = |text: &str, name: &str, url: &str| assert_eq!(link_in(text), Some(Link { name: name.into(), url: url.into() }), "{text}");
        is("https://www.nexusmods.com/newvegas/mods/85459?tab=files", "Nexus mod 85459", "https://www.nexusmods.com/newvegas/mods/85459?tab=files");
        is("youtube.com/watch?v=abc_D-1", "YouTube video", "https://youtube.com/watch?v=abc_D-1");
        is("https://www.youtube.com/@SomeModder", "YouTube: SomeModder", "https://www.youtube.com/@SomeModder");
        is("[Best guns](https://example.com/guns)", "Best guns", "https://example.com/guns");
        is("  My favourite: HTTP://Example.com/A_(b) ", "My favourite", "https://example.com/A_(b)");
        is("see (https://github.com/a/b).", "see", "https://github.com/a/b");
        is("https://github.com/LootJunkieAzza/NVForever/issues", "LootJunkieAzza/NVForever", "https://github.com/LootJunkieAzza/NVForever/issues");
        for none in ["", "hello", "two words.com here", "file:///c:/x.exe", "javascript:alert(1)", "https://", "https://user@evil.com/", "https://evil.com:99/", "1.5", "C:\\a.exe"] {
            assert_eq!(link_in(none), None, "{none}");
        }
    }

    #[test]
    fn links_are_kept_and_a_broken_line_is_left_out() {
        let links = vec![Link { name: "A b".into(), url: "https://a.com/x".into() }, Link { name: "É".into(), url: "https://b.org".into() }];
        assert_eq!(read(&text(&links)), links);
        assert_eq!(read("no tab\n\thttps://a.com\nx\tfile:///c:/a.exe\nok\thttps://a.com\n"), [Link { name: "ok".into(), url: "https://a.com".into() }]);
        assert_eq!(tidy(&format!(" a\tb\n{}", "c".repeat(99))).chars().count(), LONGEST_NAME);
    }
}
