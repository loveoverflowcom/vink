//! The checked-in, provenance-pinned catalogue is the only authority for selectable IDs.
use serde::Deserialize;
use std::sync::OnceLock;

const MANIFEST: &str =
    include_str!("../../../../infra/cloudflare/production/avatar-catalogue/catalogue-r2.json");

#[derive(Deserialize)]
struct Catalogue {
    avatars: Vec<Preset>,
}

#[derive(Deserialize)]
pub(crate) struct Preset {
    pub id: String,
    pub name: String,
    pub accessible_name: String,
    pub collection: String,
    pub selectable: bool,
    pub retired: bool,
    variants: Vec<Variant>,
}

#[derive(Deserialize)]
struct Variant {
    width: u16,
    sha256: String,
}

impl Preset {
    pub fn url(&self, width: u16) -> Option<String> {
        if !(self.selectable || self.retired) {
            return None;
        }
        let variant = self
            .variants
            .iter()
            .find(|variant| variant.width == width)?;
        Some(format!(
            "/_h/{}/avatars/{}-{width}.webp",
            variant.sha256, self.id
        ))
    }
}

pub(crate) fn catalogue() -> &'static [Preset] {
    static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
    &CATALOGUE
        .get_or_init(|| serde_json::from_str(MANIFEST).expect("checked avatar manifest"))
        .avatars
}

pub(crate) fn find(id: &str) -> Option<&'static Preset> {
    catalogue().iter().find(|preset| preset.id == id)
}

pub(crate) fn valid_id(id: &str) -> bool {
    id.len() <= 64
        && id.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_and_serving_are_distinct_lifecycle_decisions() {
        let mut preset: Preset = serde_json::from_value(
            serde_json::from_str::<serde_json::Value>(MANIFEST).unwrap()["avatars"][0].clone(),
        )
        .unwrap();
        assert!(preset.selectable);
        assert!(preset.url(128).is_some());
        preset.selectable = false;
        preset.retired = true;
        assert!(preset.url(256).is_some());
        preset.retired = false;
        assert!(preset.url(128).is_none());
        assert!(find("unknown").is_none());
        assert!(!valid_id("https://example.test/a.webp"));
    }
}
