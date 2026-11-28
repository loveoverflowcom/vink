//! Entry-local navigation hints. The current route still owns authority and revalidation.
#[cfg(feature = "browser")]
mod browser;
#[cfg(feature = "browser")]
pub(crate) use browser::*;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Locator {
    id: String,
    source: String,
    href: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cursor: Option<String>,
}

impl Locator {
    fn at(&self, address: &str) -> bool {
        self.source == address
            && !self.id.is_empty()
            && self.href.starts_with('/')
            && !self.href.starts_with("//")
    }

    fn cursor(&self, prefix: &str, limit: usize) -> Option<String> {
        self.cursor.clone().filter(|cursor| {
            self.id.starts_with(prefix) && !cursor.is_empty() && cursor.len() <= limit
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn history_fields_and_scoped_cursor_are_checked_before_use() {
        for (prefix, limit) in [("rel-person-", 1024), ("search-author-", 80)] {
            let value = json!({"id": format!("{prefix}1"), "source": "/", "href": "/@mua", "cursor": "next"});
            let locator: Locator = serde_json::from_value(value.clone()).unwrap();
            assert!(locator.at("/"));
            assert!(!locator.at("/toi"));
            assert_eq!(locator.cursor(prefix, limit).as_deref(), Some("next"));
            for field in ["id", "source", "href", "cursor"] {
                let mut malformed = value.clone();
                malformed[field] = json!(42);
                assert!(serde_json::from_value::<Locator>(malformed.clone()).is_err());
                malformed.as_object_mut().unwrap().remove(field);
                let partial = serde_json::from_value::<Locator>(malformed);
                assert!(partial.is_err() || partial.unwrap().cursor(prefix, limit).is_none());
            }
        }
    }
}
