//! The launcher's icon in the Windows executable (Explorer, shortcuts); the window sets the
//! same picture itself (main.rs). Common Controls 6 for the folder picker, as nvforever's
//! build.rs embeds it.
#[cfg(all(windows, feature = "desktop"))]
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>
"#;

/// How many of each script extender plugin's functions NVForever has, for the Resources tab
/// (src/builtin.rs): the plugin (`origin`) from the function list, the status from the
/// engine's reviewed registry. A line a plugin: origin, implemented, partial, stub, all.
fn builtin_counts() {
    use std::collections::{BTreeMap, HashMap};
    const REGISTRY: &str = "../fnv-game/data/extender_registry.tsv";
    const FUNCTIONS: &str = "../../schemas/script/functions.json";
    println!("cargo:rerun-if-changed={REGISTRY}");
    println!("cargo:rerun-if-changed={FUNCTIONS}");
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{p}: {e}"));
    let registry = read(REGISTRY);
    let status: HashMap<String, &str> = registry
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.next()?.to_ascii_lowercase(), f.nth(1)?))
        })
        .collect();
    // Each function by itself, for the flags on the mod list (src/mod_flags.rs).
    let mut each: Vec<String> = status
        .iter()
        .map(|(name, status)| {
            let c = match *status {
                "partial" => 'p',
                "stub" => 'n',
                "review" => 'r',
                _ => 'y',
            };
            format!("{name}\t{c}\n")
        })
        .collect();
    each.sort();
    let out_dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out_dir.join("extender_functions.tsv"), each.concat()).expect("extender_functions.tsv");
    let list: serde_json::Value = serde_json::from_str(&read(FUNCTIONS)).expect(FUNCTIONS);
    let mut counts: BTreeMap<&str, [u32; 4]> = BTreeMap::new();
    for f in list["functions"].as_array().expect("functions") {
        let (Some(name), Some(origin)) = (f["name"].as_str(), f["origin"].as_str()) else { continue };
        let Some(status) = status.get(&name.to_ascii_lowercase()) else { continue };
        let c = counts.entry(origin).or_default();
        c[3] += 1;
        match *status {
            "implemented" => c[0] += 1,
            "partial" => c[1] += 1,
            "stub" => c[2] += 1,
            _ => {}
        }
    }
    let text: String = counts.iter().map(|(o, c)| format!("{o}\t{}\t{}\t{}\t{}\n", c[0], c[1], c[2], c[3])).collect();
    let out = std::path::Path::new(&std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("builtin_plugins.tsv");
    std::fs::write(out, text).expect("builtin_plugins.tsv");
}

fn main() {
    println!("cargo:rerun-if-changed=assets/nvf-launcher.ico");
    if std::env::var_os("CARGO_FEATURE_DESKTOP").is_some() {
        builtin_counts();
    }
    // main.rs `NvOptimusEnablement`: the NVIDIA driver looks for it among the program's exports.
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    if windows && msvc && std::env::var_os("CARGO_FEATURE_DESKTOP").is_some() {
        println!("cargo:rustc-link-arg-bin=nvforever-launcher=/EXPORT:NvOptimusEnablement");
    }
    #[cfg(all(windows, feature = "desktop"))]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/nvf-launcher.ico");
        res.set_manifest(MANIFEST);
        res.compile().expect("embedding the launcher icon (needs the Windows SDK's rc.exe)");
    }
}
