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
                "target" | "node_modules" | ".git" | "gen" | "dist" | "releases"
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

fn config() -> serde_json::Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn product_name_equals_the_app_name() {
    assert_eq!(
        config()["productName"],
        proximity_master::branding::branding().app_name.as_str()
    );
}

/// Renaming must not move or rename existing data (acceptance test 14).
#[test]
fn data_is_stored_under_neutral_names() {
    assert_eq!(config()["identifier"], "dev.proximity.master");
    assert_eq!(env!("CARGO_PKG_NAME"), "proximity-master");
    assert_eq!(proximity_master::store::DATABASE_FILE, "master.db");
    // The window title is set from the branding file when the app starts.
    assert!(config()["app"]["windows"][0].get("title").is_none());
}
