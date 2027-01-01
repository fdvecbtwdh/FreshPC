use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    // 发版构建版本注入：CI 在 `tauri build` 前设置 `FRESHPC_BUILD_VERSION`（= tag 去掉 v，如 `0.1.0.7`），
    // 编译期由 `selfupdate.rs::current_version()` 的 `option_env!` 读进 exe；本地 dev 不设时回退 `CARGO_PKG_VERSION`。
    // 这里只做「设了就必须合法」的校验（格式 X.Y.Z 或 X.Y.Z.N，数字段），并声明 rerun-if-env-changed，
    // 以免增量/缓存的 target 里残留上一次构建的版本字符串。
    println!("cargo:rerun-if-env-changed=FRESHPC_BUILD_VERSION");
    if let Ok(raw) = env::var("FRESHPC_BUILD_VERSION") {
        let v = raw.trim();
        if !v.is_empty() {
            let parts: Vec<&str> = v.split('.').collect();
            let valid = (parts.len() == 3 || parts.len() == 4)
                && parts
                    .iter()
                    .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
            if !valid {
                panic!(
                    "FRESHPC_BUILD_VERSION '{}' 非法：必须是 X.Y.Z 或 X.Y.Z.N（纯数字段）",
                    raw
                );
            }
        }
    }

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
