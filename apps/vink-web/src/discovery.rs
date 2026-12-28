//! URL and request identity for Khám phá. No catalog authority or local corpus filter.
use crate::contract::WorkList;
use crate::public_list::work_anchor;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

pub mod branch;

const COMPONENT: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

pub fn encode(value: &str) -> String {
    utf8_percent_encode(value, COMPONENT).to_string()
}

/// Only the URL spelling equivalence from TagSlug::parse (NFC + lowercase). This is
/// not accent folding, validation, alias lookup or tag identity; the provider owns those.
pub fn requested_slug(raw: &str) -> String {
    raw.nfc()
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .nfc()
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ExploreQuery {
    pub q: String,
    pub tags: Vec<String>,
    pub cursor: Option<String>,
}

impl ExploreQuery {
    /// Normalize representation only. Validation and tag identity remain server-owned.
    pub fn new(q: String, mut tags: Vec<String>, cursor: Option<String>) -> Self {
        tags.retain(|t| !t.is_empty());
        tags.sort();
        tags.dedup();
        Self {
            q,
            tags,
            cursor: cursor.filter(|c| !c.is_empty()),
        }
    }
    pub fn search(&self) -> String {
        let mut pairs = Vec::new();
        if !self.q.is_empty() {
            pairs.push(format!("q={}", encode(&self.q)));
        }
        pairs.extend(self.tags.iter().map(|t| format!("tag={}", encode(t))));
        if let Some(cursor) = &self.cursor {
            pairs.push(format!("cursor={}", encode(cursor)));
        }
        if pairs.is_empty() {
            String::new()
        } else {
            format!("?{}", pairs.join("&"))
        }
    }
    pub fn api_path(&self) -> String {
        format!("/api/v1/works{}", self.search())
    }
    pub fn first(&self) -> Self {
        Self {
            cursor: None,
            ..self.clone()
        }
    }
    pub fn without_tag(&self, slug: &str) -> Self {
        Self::new(
            self.q.clone(),
            self.tags
                .iter()
                .filter(|t| requested_slug(t) != requested_slug(slug))
                .cloned()
                .collect(),
            None,
        )
    }
    pub fn canonical(&self, list: &WorkList) -> Self {
        Self::new(
            list.filters.q.clone().unwrap_or_default(),
            list.filters
                .tags
                .iter()
                .map(|filter| {
                    filter
                        .tag
                        .as_ref()
                        .filter(|t| t.status == "active")
                        .map(|t| t.slug.clone())
                        .unwrap_or_else(|| filter.requested.clone())
                })
                .collect(),
            self.cursor.clone(),
        )
    }
}

/// The route owns the mode, each mode owns its own query and results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExploreMode {
    #[default]
    Works,
    Following,
    Ranking,
}

impl ExploreMode {
    pub const FOLLOWING_HREF: &str = "/?mode=following";
    pub const RANKING_HREF: &str = "/?mode=ranking";

    pub fn from_param(value: Option<&str>) -> Self {
        match value {
            Some("following") => Self::Following,
            Some("ranking") => Self::Ranking,
            _ => Self::Works,
        }
    }
}

/// Who may enter Đang theo dõi now (#704). One answer serves the mode link, the effective mode
/// and the URL; the private feed API still authorizes every read on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FollowingAccess {
    /// A confirmed principal with a current private scope, and the feed is enabled.
    Member,
    /// The member's session is being rechecked: keep the mode and its link, show no rows.
    Rechecking,
    /// Nothing confirmed yet (SSR, first check, unavailable, a check in flight): public Tất cả,
    /// the requested URL is kept so a valid member can still arrive.
    Unconfirmed,
    /// Confirmed guest, missing pen name, suspended, or the feed is off: public Tất cả and the
    /// canonical public URL. Never a sign-in invitation.
    Denied,
}

impl FollowingAccess {
    pub(crate) fn resolve(
        enabled: bool,
        standing: &crate::session::Standing,
        private_scope: bool,
        checking: bool,
    ) -> Self {
        use crate::session::Standing;
        match standing {
            _ if !enabled => Self::Denied,
            Standing::Active(_) if private_scope => Self::Member,
            Standing::Active(_) => Self::Rechecking,
            Standing::Unknown | Standing::Unavailable => Self::Unconfirmed,
            _ if checking => Self::Unconfirmed,
            Standing::Anonymous | Standing::NeedsPrincipal | Standing::Suspended => Self::Denied,
        }
    }

    /// The Following link and mode exist only for a member, also while the session rechecks.
    pub(crate) fn admits(self) -> bool {
        matches!(self, Self::Member | Self::Rechecking)
    }

    pub(crate) fn effective(self, requested: ExploreMode) -> ExploreMode {
        match requested {
            ExploreMode::Following if !self.admits() => ExploreMode::Works,
            mode => mode,
        }
    }
}

/// Search scope is independent of the outer Explore mode. Old author URLs
/// enter the Authors scope; old work URLs retain their original results.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchScope {
    All,
    Works,
    Authors,
}

impl SearchScope {
    pub(crate) const fn param(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Works => "works",
            Self::Authors => "authors",
        }
    }

    pub(crate) fn from_params(search: Option<&str>, mode: Option<&str>) -> Option<Self> {
        match search {
            Some("all") => Some(Self::All),
            Some("works") => Some(Self::Works),
            Some("authors") => Some(Self::Authors),
            _ if mode == Some("authors") => Some(Self::Authors),
            _ => None,
        }
    }
}

pub(crate) const SEARCH_GROUP_LIMIT: usize = 4;

#[cfg(feature = "browser")]
pub(crate) fn author_search_href(q: &str, cursor: Option<&str>) -> String {
    ExploreContext {
        scope: Some(SearchScope::Authors),
        query: ExploreQuery::new(q.into(), Vec::new(), cursor.map(str::to_owned)),
        ..Default::default()
    }
    .href(None)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExploreContext {
    #[serde(default)]
    pub mode: ExploreMode,
    #[serde(default)]
    pub scope: Option<SearchScope>,
    pub query: ExploreQuery,
    pub tag_page: Option<String>,
    #[serde(default)]
    pub tag_document: Option<(String, String)>,
}

impl ExploreContext {
    pub fn tag_path(&self, slug: &str) -> String {
        self.tag_document.as_ref().map_or_else(
            || tag_href(slug),
            |(id, title)| crate::routes::Page::Tag.href(id, Some(title)),
        )
    }

    pub fn href(&self, work: Option<&str>) -> String {
        let mut query = self.query.clone();
        let base = match &self.tag_page {
            Some(slug) => {
                query
                    .tags
                    .retain(|tag| requested_slug(tag) != requested_slug(slug));
                self.tag_path(slug)
            }
            None => "/".into(),
        };
        let mut href = match (self.mode, self.scope) {
            (ExploreMode::Following, None) => ExploreMode::FOLLOWING_HREF.to_owned(),
            (ExploreMode::Ranking, None) => ExploreMode::RANKING_HREF.to_owned(),
            _ => format!("{base}{}", self.route_query(&query)),
        };
        if let Some(work) = work {
            href.push('#');
            href.push_str(&work_anchor(work));
        }
        href
    }
    /// Carry the public work search back to its own results and anchor.
    pub fn reader_href(&self, id: &str, title: Option<&str>) -> String {
        let path = crate::routes::Page::Work.href(id, title);
        if self.mode == ExploreMode::Following && self.scope.is_none() {
            return format!("{path}?mode=following");
        }
        let mut query = self.route_query(&self.query);
        if let Some(slug) = &self.tag_page {
            push_param(&mut query, &format!("from_tag={}", encode(slug)));
        }
        format!("{path}{query}")
    }

    fn route_query(&self, query: &ExploreQuery) -> String {
        let mut params = query.search();
        if let Some(scope) = self.scope {
            push_param(&mut params, &format!("search={}", scope.param()));
            match self.mode {
                ExploreMode::Following => push_param(&mut params, "mode=following"),
                ExploreMode::Ranking => push_param(&mut params, "mode=ranking"),
                ExploreMode::Works => (),
            }
        }
        params
    }

    pub(crate) fn search_in(&self, scope: SearchScope) -> Self {
        Self {
            scope: Some(scope),
            query: self.query.first(),
            ..self.clone()
        }
    }
    /// The first page of `scope` for the text now in the search field, submitted or not (#1250).
    pub(crate) fn search_for(&self, scope: SearchScope, q: String) -> Self {
        let mut next = self.search_in(scope);
        next.query.q = q;
        next
    }
    pub fn canonical(&self, list: &WorkList) -> Self {
        let tag_page = self.tag_page.as_ref().map(|slug| {
            list.filters
                .tags
                .iter()
                .find(|f| f.requested == requested_slug(slug))
                .and_then(|f| f.tag.as_ref())
                .filter(|t| t.status == "active")
                .map(|t| t.slug.clone())
                .unwrap_or_else(|| requested_slug(slug))
        });
        Self {
            mode: self.mode,
            scope: self.scope,
            query: self.query.canonical(list),
            tag_document: self.tag_document.clone(),
            tag_page,
        }
    }
}

fn push_param(query: &mut String, pair: &str) {
    query.push(if query.is_empty() { '?' } else { '&' });
    query.push_str(pair);
}

pub fn tag_href(slug: &str) -> String {
    format!("/the/{}", encode(slug))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn url_context_encodes_once_preserves_all_filters_and_page_and_stays_local() {
        let context = ExploreContext {
            mode: ExploreMode::Works,
            scope: None,
            query: ExploreQuery::new(
                "Đ & 100% + #".into(),
                vec!["ky-uc".into(), "tho".into()],
                Some("opaque+/?".into()),
            ),
            tag_document: None,
            tag_page: Some("tho".into()),
        };
        assert_eq!(
            context.href(None),
            "/the/tho?q=%C4%90%20%26%20100%25%20%2B%20%23&tag=ky-uc&cursor=opaque%2B%2F%3F"
        );
        assert!(context.reader_href("id", None).ends_with("&from_tag=tho"));
        assert!(context.href(Some("id")).ends_with("#work-id"));
        let hostile = ExploreContext {
            tag_document: None,
            tag_page: Some("//outside/a?x=y".into()),
            ..context
        };
        assert!(
            hostile
                .href(None)
                .starts_with("/the/%2F%2Foutside%2Fa%3Fx%3Dy?")
        );
        assert!(!hostile.query.first().search().contains("cursor="));
        assert_eq!(hostile.query.without_tag("tho").tags, ["ky-uc"]);
    }
    #[test]
    fn search_scope_is_independent_of_mode_and_cursor() {
        let context = ExploreContext {
            mode: ExploreMode::Following,
            scope: Some(SearchScope::Works),
            query: ExploreQuery::new("Mưa & nắng".into(), vec!["tho".into()], Some("w+".into())),
            tag_document: None,
            tag_page: None,
        };
        assert_eq!(
            context.search_in(SearchScope::Authors).href(None),
            "/?q=M%C6%B0a%20%26%20n%E1%BA%AFng&tag=tho&search=authors&mode=following"
        );
        // #1250: a scope link follows the text in the field, also when it was emptied.
        assert_eq!(
            context
                .search_for(SearchScope::Works, "manh".into())
                .href(None),
            "/?q=manh&tag=tho&search=works&mode=following"
        );
        assert_eq!(
            context
                .search_for(SearchScope::Authors, String::new())
                .href(None),
            "/?tag=tho&search=authors&mode=following"
        );
        assert!(
            context
                .reader_href("id", None)
                .contains("cursor=w%2B&search=works")
        );
        assert_eq!(
            SearchScope::from_params(None, Some("authors")),
            Some(SearchScope::Authors)
        );
        assert_eq!(
            SearchScope::from_params(Some("all"), Some("authors")),
            Some(SearchScope::All)
        );
        assert_eq!(ExploreMode::from_param(Some("authors")), ExploreMode::Works);
    }

    #[test]
    fn following_mode_round_trips_without_public_query_or_private_cursor() {
        let context = ExploreContext {
            mode: ExploreMode::from_param(Some("following")),
            scope: None,
            query: ExploreQuery::new("mưa".into(), vec!["tho".into()], Some("opaque".into())),
            tag_document: None,
            tag_page: Some("tho".into()),
        };
        assert_eq!(context.href(Some("abc")), "/?mode=following#work-abc");
        assert_eq!(context.reader_href("abc", None), "/w/abc?mode=following");
    }

    #[test]
    fn following_access_admits_only_a_confirmed_member_and_denies_only_confirmed_others() {
        use crate::contract::CurrentAccount;
        use crate::session::Standing;
        let member = Standing::Active(CurrentAccount {
            moderation: None,
            avatar: None,
            principal_id: "p".into(),
            display_name: "Lan".into(),
            notification_scope: None,
            web_push_available: false,
            account_kind: None,
        });
        let access = |enabled, standing: &Standing, scope, checking| {
            FollowingAccess::resolve(enabled, standing, scope, checking)
        };
        assert_eq!(access(true, &member, true, false), FollowingAccess::Member);
        assert_eq!(access(true, &member, true, true), FollowingAccess::Member);
        assert_eq!(
            access(true, &member, false, true),
            FollowingAccess::Rechecking
        );
        for standing in [Standing::Unknown, Standing::Unavailable] {
            assert_eq!(
                access(true, &standing, false, false),
                FollowingAccess::Unconfirmed
            );
        }
        for standing in [
            Standing::Anonymous,
            Standing::NeedsPrincipal,
            Standing::Suspended,
        ] {
            // A check in flight (a sign-in returning to Following) is not yet a denial.
            assert_eq!(
                access(true, &standing, false, true),
                FollowingAccess::Unconfirmed
            );
            assert_eq!(
                access(true, &standing, false, false),
                FollowingAccess::Denied
            );
        }
        assert_eq!(access(false, &member, true, false), FollowingAccess::Denied);

        for (state, admits) in [
            (FollowingAccess::Member, true),
            (FollowingAccess::Rechecking, true),
            (FollowingAccess::Unconfirmed, false),
            (FollowingAccess::Denied, false),
        ] {
            assert_eq!(state.admits(), admits);
            let expected = if admits {
                ExploreMode::Following
            } else {
                ExploreMode::Works
            };
            assert_eq!(state.effective(ExploreMode::Following), expected);
            assert_eq!(state.effective(ExploreMode::Ranking), ExploreMode::Ranking);
            assert_eq!(state.effective(ExploreMode::Works), ExploreMode::Works);
        }
    }

    #[test]
    fn keys_differ_for_query_filter_and_page_and_are_order_independent() {
        let base = ExploreQuery::default();
        let a = ExploreQuery::new("mưa".into(), vec!["ky-uc".into(), "tho".into()], None);
        let b = ExploreQuery::new(
            "mưa".into(),
            vec!["tho".into(), "ky-uc".into(), "tho".into()],
            None,
        );
        assert_eq!(a, b);
        assert_ne!(base.api_path(), a.api_path());
        assert_ne!(
            a.api_path(),
            ExploreQuery {
                cursor: Some("next".into()),
                ..a.clone()
            }
            .api_path()
        );
        assert_ne!(a.api_path(), a.without_tag("tho").api_path());
    }
    #[test]
    fn authoritative_removal_fences_old_responses_in_every_retained_search() {
        use crate::freshness::{Applied, Outcome, Policy, Store, Trigger};
        let a = ExploreQuery::new("a".into(), vec!["thơ".into()], None);
        let b = ExploreQuery::new("b".into(), vec![], Some("page".into()));
        let mut store = Store::new(Policy::V1);
        store.seed(&a, vec!["withdrawn", "a-only"], 0.0, 0.0);
        store.seed(&b, vec!["withdrawn", "b-only"], 0.0, 0.0);
        let old_a = store.begin(&a, Trigger::Manual, 1.0).unwrap();
        let old_b = store.begin(&b, Trigger::Manual, 1.0).unwrap();
        let c = ExploreQuery::new("not-loaded-yet".into(), vec![], None);
        let crate::freshness::Load::Fetch(old_c) = store.load(&c, 1.0) else {
            panic!("must fetch");
        };
        store.mark_stale_where(|_| true);
        store.edit_all(|_, works| works.retain(|id| *id != "withdrawn"));
        assert_eq!(
            store.complete(&c, old_c, Outcome::Fresh(vec!["withdrawn"]), 2.0, 0.0),
            Applied::Discarded
        );
        assert_eq!(
            store.complete(&a, old_a, Outcome::Fresh(vec!["withdrawn"]), 2.0, 0.0),
            Applied::Discarded
        );
        assert_eq!(
            store.complete(&b, old_b, Outcome::Fresh(vec!["withdrawn"]), 2.0, 0.0),
            Applied::Discarded
        );
        assert_eq!(store.status(&a).unwrap().data.unwrap(), ["a-only"]);
        assert_eq!(store.status(&b).unwrap().data.unwrap(), ["b-only"]);
    }
    #[test]
    fn uppercase_nfd_route_uses_the_providers_canonical_identity_without_folding_accents() {
        use crate::contract::{TagFilter, TagList, WorkFilters};
        let catalog: TagList = serde_json::from_str(include_str!(
            "../../../services/vink-app/contracts/http/v1/fixtures/tags.list.json"
        ))
        .unwrap();
        let tag = catalog.tags.into_iter().find(|t| t.label == "Thơ").unwrap();
        let raw: String = "THƠ".nfd().collect();
        let context = ExploreContext {
            mode: ExploreMode::Works,
            scope: None,
            query: ExploreQuery::new(String::new(), vec![raw.clone()], None),
            tag_document: None,
            tag_page: Some(raw.clone()),
        };
        let list = WorkList {
            works: vec![],
            next_cursor: None,
            filters: WorkFilters {
                q: None,
                tags: vec![TagFilter {
                    requested: "thơ".into(),
                    resolution: "canonical".into(),
                    tag: Some(tag),
                }],
            },
        };
        assert_eq!(context.canonical(&list).href(None), "/the/th%C6%A1");
        assert!(context.query.without_tag("thơ").tags.is_empty());
        assert_ne!(requested_slug("má"), requested_slug("ma"));
        assert_eq!(requested_slug(&"KÝ-ỨC".nfd().collect::<String>()), "ký-ức");
    }
}
