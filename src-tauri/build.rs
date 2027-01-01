use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir.parent().unwrap().to_path_buf();
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let apps_dir = repo_root.join("apps");
    let bundled_dir = out_dir.join("bundled_apps");

    fs::create_dir_all(&bundled_dir).unwrap();

    let mirrors = repo_root.join("mirrors.json");
    println!("cargo:rerun-if-changed={}", mirrors.display());
    fs::copy(&mirrors, out_dir.join("bundled_mirrors.json")).unwrap();

    let index = apps_dir.join("index.json");
    println!("cargo:rerun-if-changed={}", index.display());
    fs::copy(&index, out_dir.join("bundled_index.json")).unwrap();

    let mut entries: Vec<String> = Vec::new();
    let mut files: Vec<_> = fs::read_dir(&apps_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    files.sort_by_key(|e| e.file_name());
    for entry in files {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "index.json" || !name.ends_with(".json") {
            continue;
        }
        println!("cargo:rerun-if-changed={}", entry.path().display());
        let id = name.trim_end_matches(".json").to_string();
        fs::copy(entry.path(), bundled_dir.join(&name)).unwrap();
        entries.push(format!(
            "    (\"{}\", include_str!(concat!(env!(\"OUT_DIR\"), \"/bundled_apps/{}\"))),",
            id, name
        ));
    }
    let generated = format!(
        "pub const BUNDLED_APP_FILES: &[(&str, &str)] = &[\n{}\n];\n",
        entries.join("\n")
    );
    fs::write(out_dir.join("bundled_apps.rs"), generated).unwrap();

    tauri_build::build()
}
