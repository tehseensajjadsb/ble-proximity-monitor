//! Every user-visible name comes from `branding.json` (spec section 2).

use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Branding {
    pub app_name: String,
    pub counterpart_name: String,
    pub subtitle: String,
}

pub fn branding() -> &'static Branding {
    static BRANDING: OnceLock<Branding> = OnceLock::new();
    BRANDING.get_or_init(|| {
        // Built into the program, and checked by a test.
        serde_json::from_str(include_str!("../../branding.json"))
            .expect("branding.json is not valid")
    })
}
