//! Changes to a model that Top Model makes itself: a piece shown or hidden, moved or sized, and
//! which textures it wears. Only the blocks that change are written anew; the rest of the file
//! stays byte for byte. A block that can't be written back exactly as it was is never touched.

use fnv_nif::codec::{Codec, Path};
use fnv_nif::scene::{scene_objects, Decoded};
use fnv_nif::{NifFile, Schema, Struct, Value};
use std::collections::{BTreeMap, HashMap};

/// The nine places of a texture set [documented: nif.xml BSShaderTextureSet].
pub const SLOTS: [&str; 9] = ["Picture", "Bumps and shine", "Skin or glow", "Height", "Reflection", "Reflection mask", "Seventh", "Eighth", "Ninth"];

/// A shape of a model, and what can be changed about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    block: usize,
    pub name: String,
    pub hidden: bool,
    pub at: [f32; 3],
    pub scale: f32,
    /// A worn piece stands where the skeleton puts it, so it can't be moved by itself.
    pub worn: bool,
    /// The texture set's block and its names. Pieces that share one change together.
    pub textures: Option<(usize, Vec<String>)>,
}

fn open(bytes: &[u8]) -> Result<(&'static Schema, NifFile), String> {
    let schema = crate::model_read::schema()?;
    let file = NifFile::parse(bytes, Some(schema)).map_err(|e| e.to_string())?;
    Ok((schema, file))
}

fn names(set: &Struct) -> Option<Vec<String>> {
    set.list("textures")?.iter().map(|t| if let Value::Str { index: None, text } = t { Some(text.clone().unwrap_or_default()) } else { None }).collect()
}

/// The pieces of the model, in the file's order.
pub fn pieces(bytes: &[u8]) -> Result<Vec<Piece>, String> {
    let (schema, file) = open(bytes)?;
    let dec = Decoded::new(&file, bytes, schema);
    let objects = scene_objects(&file, &dec);
    let mut out: Vec<Piece> = objects
        .iter()
        .filter(|o| !o.is_node)
        .filter_map(|o| {
            let s = dec.get(o.block as i32)?;
            let set = s.refs("properties").unwrap_or_default().iter().filter_map(|&p| dec.get(p)?.block_ref("texture_set")).find_map(|t| Some((usize::try_from(t).ok()?, names(dec.get(t)?)?)));
            Some(Piece {
                block: o.block,
                name: o.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Piece {}", o.block)),
                hidden: s.int("flags").unwrap_or(0) & 1 == 1,
                at: o.transform.translation,
                scale: o.transform.scale,
                worn: s.block_ref("skin_instance").is_some_and(|r| r >= 0),
                textures: set,
            })
        })
        .collect();
    out.sort_by_key(|p| p.block);
    if out.is_empty() { Err("There is nothing in this model to change here.".into()) } else { Ok(out) }
}

fn set(s: &mut Struct, name: &str, to: Value) -> Result<(), String> {
    let field = s.fields.iter_mut().rev().find(|(n, _)| &**n == name).ok_or_else(|| format!("This model has no {name} to change."))?;
    field.1 = to;
    Ok(())
}

/// The model `bytes` with its pieces as they are in `to` (from [`pieces`] of the same bytes).
pub fn apply(bytes: &[u8], to: &[Piece]) -> Result<Vec<u8>, String> {
    let was = pieces(bytes)?;
    let (schema, mut file) = open(bytes)?;
    if file.header.block_sizes.is_none() || file.size_table_ignored {
        return Err("This model was made for another version of the game, so it can't be changed here.".into());
    }
    let mut changed: BTreeMap<usize, Struct> = BTreeMap::new();
    let block = |changed: &mut BTreeMap<usize, Struct>, i: usize| -> Result<(), String> {
        if let std::collections::btree_map::Entry::Vacant(place) = changed.entry(i) {
            if !matches!(file.reencode_block(schema, bytes, i), Ok(true)) {
                return Err("Part of this model can't be written back exactly, so nothing was changed.".to_string());
            }
            place.insert(file.decode_block(schema, bytes, i).map_err(|e| e.code().to_string())?);
        }
        Ok(())
    };
    let old: HashMap<usize, &Piece> = was.iter().map(|p| (p.block, p)).collect();
    let mut sets: HashMap<usize, Vec<String>> = HashMap::new();
    for p in to {
        let Some(o) = old.get(&p.block) else { return Err("This isn't the same model any more.".into()) };
        if p.hidden != o.hidden || p.at != o.at || p.scale != o.scale {
            block(&mut changed, p.block)?;
            let s = changed.get_mut(&p.block).ok_or("lost")?;
            if p.hidden != o.hidden {
                let flags = s.int("flags").ok_or("This piece has no flags to change.")?;
                set(s, "flags", Value::Int(if p.hidden { flags | 1 } else { flags & !1 }))?;
            }
            if p.at != o.at {
                set(s, "translation", Value::Floats(p.at.to_vec()))?;
            }
            if p.scale != o.scale {
                set(s, "scale", Value::Float(p.scale))?;
            }
        }
        if let (Some((i, new)), Some((_, was))) = (&p.textures, &o.textures) {
            if new != was {
                sets.insert(*i, new.clone());
            }
        }
    }
    for (i, new) in sets {
        block(&mut changed, i)?;
        let s = changed.get_mut(&i).ok_or("lost")?;
        set(s, "textures", Value::List(new.into_iter().map(|t| Value::Str { index: None, text: Some(t) }).collect()))?;
    }
    if changed.is_empty() {
        return Ok(bytes.to_vec());
    }
    let mut data: HashMap<usize, Vec<u8>> = HashMap::new();
    for (i, s) in &changed {
        let kind = &file.blocks[*i].type_name;
        let def = schema.block(kind).ok_or("A part of this model isn't known.")?;
        let mut out = Vec::new();
        Codec { schema, file: file.ctx(), lineage: &def.lineage }.encode_fields(&def.fields, s, 0, None, &Path::Root(kind), &mut out).map_err(|e| format!("{}: {}", e.path, e.msg))?;
        data.insert(*i, out);
    }
    if let Some(sizes) = &mut file.header.block_sizes {
        for (i, d) in &data {
            sizes[*i] = d.len() as u32;
        }
    }
    let mut out = Vec::with_capacity(bytes.len() + 256);
    file.header.write(&mut out);
    for (i, b) in file.blocks.iter().enumerate() {
        out.extend_from_slice(data.get(&i).map_or(&bytes[b.range.clone()], |d| d));
    }
    file.footer.write(&mut out);
    out.extend_from_slice(&bytes[bytes.len() - file.trailing..]);
    // Read back: the pieces are as they were asked for.
    let mut asked = to.to_vec();
    asked.sort_by_key(|p| p.block);
    // One set worn by several has what the last of them says.
    let after = pieces(&out)?;
    let same = after.len() == asked.len() && after.iter().zip(&asked).all(|(a, b)| (a.block, a.hidden, a.at, a.scale) == (b.block, b.hidden, b.at, b.scale) && a.textures.as_ref().map(|t| t.0) == b.textures.as_ref().map(|t| t.0));
    if !same {
        return Err("The changed model didn't read back right, so nothing was changed.".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every model below NVF_NIF_DIR: each piece hidden and its first texture renamed, and back.
    #[test]
    #[ignore = "needs a folder of models in NVF_NIF_DIR (none are committed)"]
    fn every_real_model_goes_there_and_back() {
        let root = std::path::PathBuf::from(std::env::var("NVF_NIF_DIR").unwrap());
        let mut todo = vec![root];
        let (mut n, mut exact, mut none, mut bad) = (0, 0, 0, BTreeMap::<String, (usize, String)>::new());
        while let Some(dir) = todo.pop() {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = e.path();
                if path.is_dir() {
                    todo.push(path);
                } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("nif")) {
                    let bytes = std::fs::read(&path).unwrap();
                    n += 1;
                    let Ok(was) = pieces(&bytes) else { none += 1; continue };
                    let mut to = was.clone();
                    for p in &mut to {
                        p.hidden = !p.hidden;
                        if !p.worn {
                            p.scale *= 2.0;
                            p.at[1] += 5.0;
                        }
                        if let Some((_, t)) = &mut p.textures {
                            t[0] = "textures\\a longer name than before\\made up.dds".into();
                        }
                    }
                    let back = apply(&bytes, &to).and_then(|there| {
                        if there == bytes {
                            return Err("nothing changed".into());
                        }
                        apply(&there, &was)
                    });
                    match back {
                        Ok(b) if b == bytes => exact += 1,
                        Ok(_) => { bad.entry("came back different".into()).or_default().0 += 1; }
                        Err(e) => {
                            let b = bad.entry(e).or_default();
                            b.0 += 1;
                            b.1 = path.display().to_string();
                        }
                    }
                }
            }
        }
        println!("MODELS {n}: {exact} exact, {none} with nothing to change, bad {bad:#?}");
    }
}
