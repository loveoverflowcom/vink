//! Reading UI only. Never use this preference for an author's document or account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Language {
    Vi,
    En,
}

impl Language {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Vi => "vi",
            Self::En => "en",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "vi" => Some(Self::Vi),
            "en" => Some(Self::En),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Persistence {
    Loaded,
    Unknown,
    Saved,
    Unsaved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReadingLanguage {
    pub(crate) manual: Option<Language>,
    device: Option<Language>,
    pub(crate) persistence: Persistence,
}

impl ReadingLanguage {
    /// The platform already ordered the tags. Never split or rank a raw HTTP header.
    fn load(
        stored: Result<Option<String>, ()>,
        mut languages: impl Iterator<Item = String>,
    ) -> Self {
        let device = languages.find_map(|tag| {
            let locale = icu_locale_core::Locale::try_from_str(&tag).ok()?;
            Language::parse(locale.id.language.as_str())
        });
        Self {
            device,
            persistence: if stored.is_err() {
                Persistence::Unknown
            } else {
                Persistence::Loaded
            },
            manual: stored.ok().flatten().as_deref().and_then(Language::parse),
        }
    }

    pub(crate) fn automatic(self) -> Language {
        self.device.unwrap_or(Language::Vi)
    }

    pub(crate) fn effective(self) -> Language {
        self.manual.unwrap_or_else(|| self.automatic())
    }

    /// One synchronous operation per intent. Retrying uses the current mode, never an old value.
    pub(crate) fn select(
        &mut self,
        manual: Option<Language>,
        write: impl FnOnce(Option<&str>) -> bool,
    ) {
        self.manual = manual;
        self.persistence = if write(manual.map(Language::code)) {
            Persistence::Saved
        } else {
            Persistence::Unsaved
        };
    }
}

fn pilot(
    enabled: bool,
    complete: bool,
    read: impl FnOnce() -> ReadingLanguage,
) -> Option<ReadingLanguage> {
    (enabled && complete).then(read)
}

#[cfg(feature = "csr")]
pub(crate) mod browser {
    use super::*;
    use leptos::prelude::*;

    const KEY: &str = "vink.ui.reading-language";

    fn storage() -> Result<web_sys::Storage, ()> {
        window().local_storage().ok().flatten().ok_or(())
    }

    pub(crate) fn write(value: Option<&str>) -> bool {
        storage().is_ok_and(|store| match value {
            Some(code) => store.set_item(KEY, code).is_ok(),
            None => store.remove_item(KEY).is_ok(),
        })
    }

    /// Only the verification host declares the complete *picker* scope. No Reader rollout.
    pub(crate) fn bootstrap() -> Option<ReadingLanguage> {
        let marker = document()
            .query_selector("head meta[name='vink-reading-language']")
            .ok()??;
        let local = matches!(
            window().location().hostname().as_deref(),
            Ok("127.0.0.1" | "localhost" | "[::1]")
        );
        pilot(
            local,
            marker.get_attribute("content").as_deref() == Some("picker"),
            || {
                let stored = storage().and_then(|store| store.get_item(KEY).map_err(|_| ()));
                let languages = window().navigator().languages();
                ReadingLanguage::load(stored, languages.iter().filter_map(|tag| tag.as_string()))
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn open(
        case: &Value,
        stored: Option<String>,
        languages: &Value,
        failed: bool,
    ) -> Option<ReadingLanguage> {
        let enabled = case["enabled"].as_bool().unwrap_or(true);
        let complete = case["complete"].as_bool().unwrap_or(true);
        pilot(enabled, complete, || {
            assert!(enabled && complete, "disabled pilot must not touch storage");
            let tags = languages
                .as_array()
                .unwrap()
                .iter()
                .map(|tag| tag.as_str().unwrap().to_owned());
            ReadingLanguage::load(if failed { Err(()) } else { Ok(stored) }, tags)
        })
    }

    fn check(id: &str, state: Option<ReadingLanguage>, expected: &Value) {
        let Some(state) = state else {
            assert_eq!(expected, "off/vi/default", "{id}");
            return;
        };
        let mode = match state.persistence {
            Persistence::Unknown => "unknown",
            _ => state.manual.map_or("auto", Language::code),
        };
        let source = match (state.manual, state.device) {
            (Some(_), _) => "manual",
            (_, Some(_)) => "device",
            _ => "default",
        };
        assert_eq!(
            expected,
            &format!("{mode}/{}/{source}", state.effective().code()),
            "{id}"
        );
    }

    #[test]
    fn replay_shared_language_vectors() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../docs/domains/public-reading/reading-language-vectors.json"
        ))
        .unwrap();
        assert_eq!(fixture["format"], "vink-reading-language-v1");
        let mut ids = std::collections::BTreeSet::new();
        for case in fixture["cases"].as_array().unwrap() {
            let id = case["id"].as_str().unwrap();
            assert!(ids.insert(id));
            let mut stored = case["stored"].as_str().map(str::to_owned);
            let mut state = open(
                case,
                stored.clone(),
                &case["languages"],
                case["readError"] == true,
            );
            check(id, state, &case["expect"]);
            for step in case["steps"].as_array().into_iter().flatten() {
                if step["reopen"].is_array() {
                    state = open(case, stored.clone(), &step["reopen"], false);
                } else {
                    let current = state.as_mut().unwrap();
                    let mode = match step["select"].as_str() {
                        Some("auto") => None,
                        Some(code) => Some(Language::parse(code).unwrap()),
                        None => {
                            assert_eq!(step["retry"], true);
                            assert_eq!(current.persistence, Persistence::Unsaved);
                            current.manual
                        }
                    };
                    let failed = step["failed"] == true;
                    let mut operation = None;
                    current.select(mode, |code| {
                        operation = Some(
                            code.map_or_else(|| "remove".to_owned(), |code| format!("set:{code}")),
                        );
                        if !failed {
                            stored = code.map(str::to_owned);
                        }
                        !failed
                    });
                    assert_eq!(step["operation"], operation.unwrap(), "{id}");
                    assert_eq!(current.persistence == Persistence::Unsaved, failed, "{id}");
                }
                check(id, state, &step["expect"]);
            }
        }
        assert_eq!(ids.len(), 20);
    }
}
