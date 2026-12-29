//! Spec section 2: the working names live in `branding.json` and nowhere else
//! in source or configuration.

use std::path::Path;

fn check(folder: &Path, names: &[String], found: &mut Vec<String>) {
    const SOURCE: [&str; 9] = [
        "rs", "toml", "json", "ts", "js", "svelte", "html", "css", "plist",
    ];
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_string_lossy().to_string();
        if path.is_dir() {
            if !matches!(
                file.as_str(),
                "target" | "node_modules" | ".git" | "gen" | "dist"
            ) {
                check(&path, names, found);
            }
        } else if !matches!(file.as_str(), "branding.json" | "tauri.conf.json")
            && path
                .extension()
                .is_some_and(|e| SOURCE.iter().any(|s| e == *s))
        {
            let text = std::fs::read_to_string(&path).unwrap().to_lowercase();
            if names.iter().any(|name| text.contains(name)) {
                found.push(path.display().to_string());
            }
        }
    }
}

#[test]
fn working_names_appear_only_in_branding() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let branding = std::fs::read_to_string(app.join("branding.json")).unwrap();
    let branding: serde_json::Value = serde_json::from_str(&branding).unwrap();
    let names: Vec<String> = ["appName", "counterpartName"]
        .iter()
        .map(|key| branding[key].as_str().unwrap().to_lowercase())
        .collect();
    let mut found = Vec::new();
    check(app, &names, &mut found);
    assert!(found.is_empty(), "names found in: {found:#?}");
}
