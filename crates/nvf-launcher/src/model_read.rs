//! A model as triangles with their textures, read from its file. `crate::model_draw` draws it on
//! Top Model's page. It is plainer than the game: textures, bumps, see-through parts and glow, but
//! no reflections, moving parts or effects. A worn thing is in the pose its own file has.

use crate::texture_view;
use fnv_nif::scene::{mesh_data, scene_objects, Decoded, SceneObject, Transform};
use fnv_nif::{NifFile, Schema, Struct, Value};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// The longest side of a texture on a model.
const SIDE: u32 = 1024;

pub type V3 = [f32; 3];

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `a` with length 1, or as it is when it has none.
pub fn unit(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    if l > 1e-12 { a.map(|v| v / l) } else { a }
}

/// A place in the world: turned and scaled, then moved.
#[derive(Clone, Copy)]
struct Place {
    turn: [V3; 3],
    by: V3,
}

impl Place {
    const HERE: Place = Place { turn: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], by: [0.0; 3] };

    fn of(t: &Transform) -> Place {
        let row = |i: usize| [t.rotation[3 * i] * t.scale, t.rotation[3 * i + 1] * t.scale, t.rotation[3 * i + 2] * t.scale];
        Place { turn: [row(0), row(1), row(2)], by: t.translation }
    }

    fn turned(&self, v: V3) -> V3 {
        self.turn.map(|row| dot(row, v))
    }

    fn put(&self, v: V3) -> V3 {
        let p = self.turned(v);
        [p[0] + self.by[0], p[1] + self.by[1], p[2] + self.by[2]]
    }

    /// `inner`, then this.
    fn with(&self, inner: &Place) -> Place {
        let column = |c: usize| self.turned([inner.turn[0][c], inner.turn[1][c], inner.turn[2][c]]);
        let c = [column(0), column(1), column(2)];
        let row = |r: usize| [c[0][r], c[1][r], c[2][r]];
        Place { turn: [row(0), row(1), row(2)], by: self.put(inner.by) }
    }
}

struct Level {
    wide: usize,
    tall: usize,
    pixels: Vec<[u8; 4]>,
}

/// A texture with its smaller levels, down to one pixel.
pub struct Texture {
    levels: Vec<Level>,
}

impl Texture {
    pub fn new(bytes: &[u8]) -> Result<Texture, String> {
        let p = texture_view::pixels(bytes, SIDE)?;
        Ok(Texture::from_pixels(p.width, p.height, p.rgba.as_chunks::<4>().0.to_vec()))
    }

    pub fn from_pixels(wide: usize, tall: usize, pixels: Vec<[u8; 4]>) -> Texture {
        let mut levels = vec![Level { wide: wide.max(1), tall: tall.max(1), pixels }];
        while let Some(l) = levels.last().filter(|l| l.wide > 1 || l.tall > 1) {
            let (wide, tall) = ((l.wide / 2).max(1), (l.tall / 2).max(1));
            let at = |x: usize, y: usize| l.pixels[y.min(l.tall - 1) * l.wide + x.min(l.wide - 1)];
            let mut pixels = Vec::with_capacity(wide * tall);
            for y in 0..tall {
                for x in 0..wide {
                    let four = [at(2 * x, 2 * y), at(2 * x + 1, 2 * y), at(2 * x, 2 * y + 1), at(2 * x + 1, 2 * y + 1)];
                    pixels.push(std::array::from_fn(|c| (four.iter().map(|p| u32::from(p[c])).sum::<u32>().div_ceil(4)) as u8));
                }
            }
            levels.push(Level { wide, tall, pixels });
        }
        Texture { levels }
    }

    /// The level for a triangle that has `share` of the whole texture on each pixel of the page.
    pub fn level(&self, share: f32) -> usize {
        let texels = share * (self.levels[0].wide * self.levels[0].tall) as f32;
        let level = if texels > 1.0 { 0.5 * texels.log2() } else { 0.0 };
        (level.round() as usize).min(self.levels.len() - 1)
    }

    /// The colour at `uv`, from 0 to 1. The texture repeats.
    pub fn at(&self, level: usize, uv: [f32; 2]) -> [f32; 4] {
        let l = &self.levels[level];
        let place = |v: f32, n: usize| {
            let v = (v - v.floor()) * n as f32 - 0.5;
            let low = v.floor();
            let first = if low < 0.0 { n - 1 } else { (low as usize).min(n - 1) };
            (first, if first + 1 == n { 0 } else { first + 1 }, v - low)
        };
        let ((x0, x1, fx), (y0, y1, fy)) = (place(uv[0], l.wide), place(uv[1], l.tall));
        let (a, b, c, d) = (l.pixels[y0 * l.wide + x0], l.pixels[y0 * l.wide + x1], l.pixels[y1 * l.wide + x0], l.pixels[y1 * l.wide + x1]);
        std::array::from_fn(|i| {
            let mix = |a: u8, b: u8| f32::from(a) + (f32::from(b) - f32::from(a)) * fx;
            let (over, under) = (mix(a[i], b[i]), mix(c[i], d[i]));
            (over + (under - over) * fy) / 255.0
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Blend {
    #[default]
    Solid,
    /// See-through by its alpha.
    Over,
    /// Light on top of what is behind it.
    Add,
}

/// How a part looks.
#[derive(Clone)]
pub struct Look {
    pub picture: Option<Arc<Texture>>,
    pub bumps: Option<Arc<Texture>>,
    pub glow: Option<Arc<Texture>>,
    pub blend: Blend,
    /// Below this alpha there is nothing.
    pub cut: Option<f32>,
    pub opacity: f32,
    pub lit: bool,
    pub shiny: f32,
    pub both_sides: bool,
    pub vertex_alpha: bool,
    /// Lies on another part: wins over it when they are equally near.
    pub on_top: bool,
}

impl Default for Look {
    fn default() -> Look {
        Look { picture: None, bumps: None, glow: None, blend: Blend::Solid, cut: None, opacity: 1.0, lit: true, shiny: 0.0, both_sides: false, vertex_alpha: false, on_top: false }
    }
}

#[derive(Clone, Default)]
pub struct Part {
    pub points: Vec<V3>,
    pub normals: Vec<V3>,
    pub uvs: Vec<[f32; 2]>,
    /// Empty when it has none.
    pub colours: Vec<[f32; 4]>,
    pub triangles: Vec<[u32; 3]>,
    pub look: Look,
}

pub struct Model {
    pub parts: Vec<Part>,
    pub middle: V3,
    pub radius: f32,
    /// The textures it names, and those of them that nothing has.
    pub textures: usize,
    pub missing: Vec<String>,
}

pub fn schema() -> Result<&'static Schema, String> {
    static SCHEMA: OnceLock<Result<Schema, String>> = OnceLock::new();
    macro_rules! file {
        ($name:literal) => {
            ($name, include_str!(concat!("../../../schemas/nif/", $name)))
        };
    }
    SCHEMA.get_or_init(|| Schema::from_strs([file!("anim.json"), file!("core.json"), file!("havok.json"), file!("particles.json"), file!("scene.json")]).map_err(|e| e.to_string())).as_ref().map_err(Clone::clone)
}

/// A texture's name in a model as a key: `textures/…`, `/`, lower case.
fn texture_key(name: &str) -> Option<String> {
    let name = name.trim_matches(['\0', ' ']).to_ascii_lowercase().replace('\\', "/");
    let name = name.trim_start_matches('/');
    if name.is_empty() || name.contains(':') || name.contains("..") {
        return None;
    }
    Some(match name.find("textures/") {
        Some(i) => name[i..].to_string(),
        None => format!("textures/{name}"),
    })
}

/// The two numbers of an alpha property [documented: nif.xml AlphaFlags]: bit 0 blends, bits 5-8
/// are what it does to what is behind (0 adds), bit 9 cuts, bits 10-12 how it compares.
fn alpha(flags: i64, threshold: i64) -> (Blend, Option<f32>) {
    let blend = match (flags & 1, flags >> 5 & 15) {
        (0, _) => Blend::Solid,
        (_, 0) => Blend::Add,
        _ => Blend::Over,
    };
    let cuts = flags >> 9 & 1 == 1 && matches!(flags >> 10 & 7, 4 | 6);
    (blend, cuts.then_some(threshold.clamp(0, 255) as f32 / 255.0))
}

/// Shapes the game doesn't show until a limb is off [documented: nif.xml BSDismemberBodyPartType].
fn is_wound(skin: &Struct) -> bool {
    let parts = skin.list("partitions").unwrap_or_default();
    !parts.is_empty() && parts.iter().all(|p| matches!(p, Value::Struct(p) if p.int("body_part").is_some_and(|b| (100..1000).contains(&b))))
}

struct Reader<'a> {
    file: &'a NifFile,
    dec: &'a Decoded,
    objects: HashMap<usize, &'a SceneObject>,
    places: HashMap<usize, Place>,
    find: &'a mut dyn FnMut(&str) -> Option<Vec<u8>>,
    /// Each texture once, `None` when nothing has it or it can't be read.
    textures: HashMap<String, Option<Arc<Texture>>>,
    missing: Vec<String>,
}

impl Reader<'_> {
    /// The objects from the root down to `block`.
    fn above(&self, block: usize) -> Vec<usize> {
        let mut chain = vec![block];
        while let Some(up) = self.objects.get(chain.last().unwrap_or(&block)).and_then(|o| o.parent).filter(|_| chain.len() < 512) {
            chain.push(up);
        }
        chain.reverse();
        chain
    }

    fn place(&mut self, block: usize) -> Place {
        let mut here = Place::HERE;
        for b in self.above(block) {
            here = match (self.places.get(&b), self.objects.get(&b)) {
                (Some(p), _) => *p,
                (None, Some(o)) => here.with(&Place::of(&o.transform)),
                _ => here,
            };
            self.places.insert(b, here);
        }
        here
    }

    fn texture(&mut self, name: &str) -> Option<Arc<Texture>> {
        let key = texture_key(name)?;
        if let Some(known) = self.textures.get(&key) {
            return known.clone();
        }
        let bytes = (self.find)(&key);
        if bytes.is_none() {
            self.missing.push(key.clone());
        }
        let made = bytes.and_then(|b| Texture::new(&b).ok()).map(Arc::new);
        self.textures.insert(key, made.clone());
        made
    }

    /// `None` when nothing of the shape is to be seen.
    fn look(&mut self, block: usize) -> Option<Look> {
        let mut look = Look::default();
        // Slots: the picture, bumps, glow.
        let mut names: [String; 3] = Default::default();
        let (mut own_picture, mut specular) = (false, false);
        for above in self.above(block) {
            let refs: Vec<i32> = self.dec.get(above as i32).and_then(|s| s.refs("properties")).unwrap_or_default().to_vec();
            for r in refs {
                let (Some(s), Some(raw)) = (self.dec.get(r), usize::try_from(r).ok().and_then(|r| self.file.blocks.get(r))) else { continue };
                let shader = self.dec.is_a(r as usize, "BSShaderProperty");
                let flags = s.int("shader_flags").unwrap_or(0);
                if shader {
                    // It only bends what is behind it.
                    if flags >> 15 & 1 == 1 {
                        return None;
                    }
                    specular = flags & 1 == 1;
                    look.vertex_alpha = flags >> 3 & 1 == 1 || flags >> 19 & 1 == 1;
                    look.on_top = flags >> 26 & 3 != 0;
                }
                if let Some(set) = s.block_ref("texture_set").and_then(|t| self.dec.get(t)) {
                    let list: Vec<&str> = set.list("textures").unwrap_or_default().iter().map(|t| if let Value::Str { text: Some(t), .. } = t { t.as_str() } else { "" }).collect();
                    // The third is skin or hair on faces and hair.
                    let glows = flags >> 10 & 1 == 0 && flags >> 18 & 1 == 0;
                    for (i, name) in names.iter_mut().enumerate() {
                        *name = list.get(i).filter(|_| i < 2 || glows).unwrap_or(&"").to_string();
                    }
                }
                match raw.type_name.as_str() {
                    "NiTexturingProperty" if !own_picture => {
                        let source = s.strukt("base_texture").and_then(|b| b.block_ref("source")).and_then(|r| self.dec.get(r));
                        if let Some(name) = source.and_then(|t| t.text("file_name")) {
                            names = [name.to_string(), String::new(), String::new()];
                        }
                    }
                    "NiAlphaProperty" => (look.blend, look.cut) = alpha(s.int("flags").unwrap_or(0), s.int("threshold").unwrap_or(128)),
                    "NiMaterialProperty" => {
                        look.opacity = s.float("alpha").unwrap_or(1.0);
                        look.shiny = s.float("glossiness").unwrap_or(10.0);
                    }
                    "NiStencilProperty" => {
                        let mode = s.int("draw_mode").or_else(|| s.int("flags").map(|f| f >> 10 & 3)).unwrap_or(0);
                        look.both_sides = mode == 3;
                    }
                    _ if shader => {
                        if let Some(name) = s.text("file_name").filter(|n| !n.is_empty()) {
                            names = [name.to_string(), String::new(), String::new()];
                            own_picture = true;
                            look.lit = false;
                        }
                    }
                    _ => {}
                }
            }
        }
        if !specular {
            look.shiny = 0.0;
        }
        look.picture = self.texture(&names[0]);
        look.bumps = self.texture(&names[1]);
        look.glow = self.texture(&names[2]);
        Some(look)
    }

    /// The points and normals of a worn shape, moved by the bones of the file.
    fn worn(&mut self, skin: &Struct, points: &[V3], normals: &[V3]) -> Option<(Vec<V3>, Vec<V3>)> {
        let data = skin.block_ref("data").and_then(|r| self.dec.get(r))?;
        let (bones, list) = (skin.refs("bones")?, data.list("bone_list")?);
        if bones.len() != list.len() {
            return None;
        }
        let (mut at, mut up, mut sum) = (vec![[0.0f32; 3]; points.len()], vec![[0.0f32; 3]; points.len()], vec![0.0f32; points.len()]);
        for (&bone, how) in bones.iter().zip(list) {
            let Value::Struct(how) = how else { return None };
            let bone = usize::try_from(bone).ok().filter(|b| self.objects.contains_key(b))?;
            let place = self.place(bone).with(&Place::of(&Transform::from_struct(how.strukt("skin_transform")?)?));
            for w in how.list("vertex_weights").unwrap_or_default() {
                let Value::Struct(w) = w else { continue };
                let (Some(i), Some(weight)) = (w.int("index").and_then(|i| usize::try_from(i).ok()).filter(|&i| i < points.len()), w.float("weight")) else { continue };
                let p = place.put(points[i]);
                let n = normals.get(i).map_or([0.0; 3], |n| place.turned(*n));
                for c in 0..3 {
                    at[i][c] += p[c] * weight;
                    up[i][c] += n[c] * weight;
                }
                sum[i] += weight;
            }
        }
        if sum.iter().any(|s| *s < 1e-3) {
            return None;
        }
        for (p, s) in at.iter_mut().zip(&sum) {
            *p = p.map(|v| v / s);
        }
        Some((at, up))
    }

    fn part(&mut self, o: &SceneObject) -> Option<Part> {
        let shape = self.dec.get(o.block as i32)?;
        let data = shape.block_ref("data").and_then(|r| self.dec.get(r))?;
        let mesh = mesh_data(data);
        let count = mesh.positions.len();
        let triangles: Vec<[u32; 3]> = mesh.triangles.into_iter().filter(|t| t.iter().all(|&i| (i as usize) < count)).collect();
        if triangles.is_empty() || !mesh.positions.iter().flatten().all(|v| v.is_finite()) {
            return None;
        }
        let skin = shape.block_ref("skin_instance").and_then(|r| self.dec.get(r));
        if skin.is_some_and(is_wound) {
            return None;
        }
        let look = self.look(o.block)?;
        let mut normals = mesh.normals;
        if normals.len() != count {
            normals = smooth(&mesh.positions, &triangles);
        }
        let place = self.place(o.block);
        let (points, normals) = skin.and_then(|s| self.worn(s, &mesh.positions, &normals)).unwrap_or_else(|| (mesh.positions.iter().map(|p| place.put(*p)).collect(), normals.iter().map(|n| place.turned(*n)).collect()));
        let uvs = mesh.uv_sets.into_iter().next().filter(|u| u.len() == count).unwrap_or_else(|| vec![[0.0; 2]; count]);
        let colours = if mesh.colors.len() == count { mesh.colors } else { Vec::new() };
        Some(Part { points, normals: normals.into_iter().map(unit).collect(), uvs, colours, triangles, look })
    }
}

/// Normals for a shape that has none.
fn smooth(points: &[V3], triangles: &[[u32; 3]]) -> Vec<V3> {
    let mut out = vec![[0.0; 3]; points.len()];
    for t in triangles {
        let [a, b, c] = t.map(|i| points[i as usize]);
        let n = cross(sub(b, a), sub(c, a));
        for &i in t {
            for k in 0..3 {
                out[i as usize][k] += n[k];
            }
        }
    }
    out
}

/// Why there is no picture of a model that can be read.
pub const EMPTY: &str = "Nothing to see in this one. It may be a skeleton, glass or an effect.";

/// Reads the model `bytes`. `find` gives a texture's file by its key (`textures/…`).
pub fn read(bytes: &[u8], find: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Result<Model, String> {
    let schema = schema()?;
    let file = NifFile::parse(bytes, Some(schema)).map_err(|e| e.to_string())?;
    let dec = Decoded::new(&file, bytes, schema);
    let objects = scene_objects(&file, &dec);
    let mut reader = Reader { file: &file, dec: &dec, objects: objects.iter().map(|o| (o.block, o)).collect(), places: HashMap::new(), find, textures: HashMap::new(), missing: Vec::new() };
    let mut parts = Vec::new();
    for o in objects.iter().filter(|o| !o.is_node) {
        let unseen = |b: &usize| {
            let flagged = dec.get(*b as i32).and_then(|s| s.int("flags")).unwrap_or(0) & 1 == 1;
            flagged || reader.objects.get(b).and_then(|o| o.name.as_deref()).is_some_and(|n| n.to_ascii_lowercase().starts_with("editormarker"))
        };
        if !reader.above(o.block).iter().any(unseen) {
            parts.extend(reader.part(o));
        }
    }
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in parts.iter().flat_map(|p| p.triangles.iter().flatten().map(|&i| p.points[i as usize])) {
        for c in 0..3 {
            low[c] = low[c].min(p[c]);
            high[c] = high[c].max(p[c]);
        }
    }
    if parts.is_empty() {
        return Err(EMPTY.into());
    }
    let size = sub(high, low);
    let radius = dot(size, size).sqrt() / 2.0;
    if !radius.is_finite() || radius <= 0.0 {
        return Err(EMPTY.into());
    }
    let middle = std::array::from_fn(|c| (low[c] + high[c]) / 2.0);
    let (textures, missing) = (reader.textures.len(), reader.missing);
    Ok(Model { parts, middle, radius, textures, missing })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textures_are_found_however_they_are_written() {
        assert_eq!(texture_key(r"Textures\Armor\A.dds").as_deref(), Some("textures/armor/a.dds"));
        assert_eq!(texture_key(r"data\textures\a.dds").as_deref(), Some("textures/a.dds"));
        assert_eq!(texture_key(r"armor\a.dds").as_deref(), Some("textures/armor/a.dds"));
        assert!([r"C:\x\a.dds", "", r"..\a.dds"].iter().all(|n| texture_key(n).is_none()));
    }

    #[test]
    fn alpha_says_what_is_see_through() {
        // 0x12ED blends and cuts, 0x100D adds (6, 0), 0x12EC only cuts.
        assert_eq!(alpha(0x12ED, 255), (Blend::Over, Some(1.0)));
        assert_eq!(alpha(0x100D, 0), (Blend::Add, None));
        assert_eq!(alpha(0x12EC, 51), (Blend::Solid, Some(0.2)));
        assert_eq!(alpha(0, 128), (Blend::Solid, None));
    }

    #[test]
    fn places_follow_each_other() {
        // A quarter turn about the up axis, twice the size, then moved.
        let turn = Place { turn: [[0.0, -2.0, 0.0], [2.0, 0.0, 0.0], [0.0, 0.0, 2.0]], by: [10.0, 0.0, 0.0] };
        let step = Place { by: [1.0, 0.0, 0.0], ..Place::HERE };
        assert_eq!(turn.with(&step).put([0.0; 3]), [10.0, 2.0, 0.0]);
        assert_eq!(turn.put(step.put([0.0, 1.0, 3.0])), turn.with(&step).put([0.0, 1.0, 3.0]));
    }

    #[test]
    fn the_schema_in_the_launcher_reads() {
        assert!(schema().is_ok_and(|s| s.block("NiTriShape").is_some()));
        assert!(read(b"not a model", &mut |_| None).is_err());
    }

    /// Every loose model below the folder `NVF_MODELS`: how many can be drawn, and what fails.
    #[test]
    #[ignore = "reads a real mods folder named by NVF_MODELS"]
    fn every_real_model() {
        let root = std::path::PathBuf::from(std::env::var_os("NVF_MODELS").unwrap());
        let mut todo = vec![root];
        let mut files = Vec::new();
        while let Some(dir) = todo.pop() {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() { todo.push(p) } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("nif")) { files.push(p) }
            }
        }
        files.sort();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let out = std::sync::Mutex::new((0usize, HashMap::<String, Vec<String>>::new(), Vec::<(f32, String)>::new()));
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    while let Some(path) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let Ok(bytes) = std::fs::read(path) else { continue };
                        let began = std::time::Instant::now();
                        let done = std::panic::catch_unwind(|| read(&bytes, &mut |_| None).map(|m| crate::model_draw::draw(&m, &crate::model_draw::View::START, 320, 240, false).len()));
                        let took = began.elapsed().as_secs_f32();
                        let mut out = out.lock().unwrap();
                        out.2.push((took, path.display().to_string()));
                        match done {
                            Ok(Ok(_)) => out.0 += 1,
                            Ok(Err(why)) => out.1.entry(why).or_default().push(path.display().to_string()),
                            Err(_) => out.1.entry("PANIC".into()).or_default().push(path.display().to_string()),
                        }
                    }
                });
            }
        });
        let (good, bad, mut times) = out.into_inner().unwrap();
        times.sort_by(|a, b| b.0.total_cmp(&a.0));
        println!("{} models, {good} drawn, median {:.1} ms, slowest {:?}", files.len(), times[times.len() / 2].0 * 1000.0, &times[..3]);
        for (why, who) in bad {
            println!("{} x {why}: {:?}", who.len(), &who[..who.len().min(6)]);
        }
    }
}
