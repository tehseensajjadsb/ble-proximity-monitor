fn main() {
    println!("cargo:rerun-if-changed=../branding.json");
    #[cfg(feature = "app")]
    tauri_build::build();
}
