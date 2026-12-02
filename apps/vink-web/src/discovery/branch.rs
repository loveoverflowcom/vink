//! Taxonomy V2 (#738): which tag conditions a Khám phá URL holds and the `tag` list each choice
//! of the “Lọc thẻ” sheet leads to. Facts (facet, root of a child, status) come from the
//! provider: the root catalog page and the slug resolution. Matching, limits and canonical
//! identity stay server-owned; this only decides URLs.
//!
//! A URL in the V2 shape holds at most one form and one theme condition (a root, meaning its
//! whole branch, or one child). Choices then replace within their facet and keep `q` and the
//! other facet. Any other URL (V1 links with several themes, a retired or unknown slug) is kept
//! as an AND of everything it names: a choice adds to it and never drops another condition on
//! its own, and one past the provider's limit is refused at the choice.

use super::requested_slug;
use crate::contract::{TagDto, TagRefDto};

/// The provider's limit on distinct `tag` filters of `GET /api/v1/works`.
pub const MAX_FILTER_TAGS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Form,
    Root,
    Child(TagRefDto),
}

/// An active catalog tag as the sheet needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    pub kind: Kind,
    pub tag: TagRefDto,
}

impl Known {
    /// Only an active form or theme is a selectable condition; a retired tag stays a plain
    /// requested slug with its own recovery.
    pub fn of(tag: &TagDto) -> Option<Self> {
        if tag.status != "active" {
            return None;
        }
        let kind = match (tag.facet.as_str(), &tag.parent) {
            ("form", _) => Kind::Form,
            ("theme", None) => Kind::Root,
            ("theme", Some(parent)) => Kind::Child(parent.clone()),
            _ => return None,
        };
        Some(Self {
            kind,
            tag: TagRefDto {
                tag_id: tag.tag_id.clone(),
                label: tag.label.clone(),
                slug: tag.slug.clone(),
            },
        })
    }

    fn is_theme(&self) -> bool {
        matches!(self.kind, Kind::Root | Kind::Child(_))
    }

    fn in_branch(&self, root: &TagRefDto) -> bool {
        match &self.kind {
            Kind::Root => self.tag.tag_id == root.tag_id,
            Kind::Child(parent) => parent.tag_id == root.tag_id,
            Kind::Form => false,
        }
    }
}

/// One `tag` value of the URL and what the provider says it names, when known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Condition {
    pub slug: String,
    pub known: Option<Known>,
}

impl Condition {
    /// The spelling a new URL carries: the canonical slug when known, else the request.
    fn slug(&self) -> String {
        self.known
            .as_ref()
            .map_or_else(|| self.slug.clone(), |known| known.tag.slug.clone())
    }
}

/// The theme condition of a V2-shaped URL: a root (its whole branch) or one of its children.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    pub root: TagRefDto,
    pub child: Option<TagRefDto>,
}

/// How a root chip shows: off, the selected branch, or the root of a selected child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootState {
    Off,
    Selected,
    Path,
}

/// A choice that would pass [`MAX_FILTER_TAGS`]: refused where it was made. It carries the
/// over-limit `tag` list only for the no-JS link, whose server answer explains the refusal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limit(pub Vec<String>);

/// Split URL tags into those the root catalog page lists (facts at hand, by URL spelling) and
/// those that need a slug resolution (children, aliases, retired, unknown, or past page one).
pub fn listed_facts(tags: &[String], listed: &[TagDto]) -> (Vec<(String, TagDto)>, Vec<String>) {
    let mut facts = Vec::new();
    let mut unknown = Vec::new();
    for slug in tags {
        let key = requested_slug(slug);
        match listed.iter().find(|tag| requested_slug(&tag.slug) == key) {
            Some(tag) => facts.push((slug.clone(), tag.clone())),
            None => unknown.push(slug.clone()),
        }
    }
    (facts, unknown)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    conditions: Vec<Condition>,
}

impl Selection {
    /// Classify each URL tag with `facts` (keyed by the URL spelling). Unknown stays unknown.
    pub fn classify<'a>(tags: &[String], facts: impl Fn(&str) -> Option<&'a TagDto>) -> Self {
        Self {
            conditions: tags
                .iter()
                .map(|slug| Condition {
                    slug: slug.clone(),
                    known: facts(slug).and_then(Known::of),
                })
                .collect(),
        }
    }

    /// [`Self::classify`] over facts keyed by URL spelling, as [`listed_facts`] and the slug
    /// resolutions produce them.
    pub fn from_facts(tags: &[String], facts: &[(String, TagDto)]) -> Self {
        Self::classify(tags, |slug| {
            facts
                .iter()
                .find(|(key, _)| key == slug)
                .map(|(_, tag)| tag)
        })
    }

    pub fn conditions(&self) -> &[Condition] {
        &self.conditions
    }

    pub fn is_empty(&self) -> bool {
        self.conditions.is_empty()
    }

    fn known(&self) -> impl Iterator<Item = &Known> {
        self.conditions.iter().filter_map(|c| c.known.as_ref())
    }

    /// At most one form and one theme condition, each known: choices replace within a facet.
    pub fn structured(&self) -> bool {
        self.conditions.iter().all(|c| c.known.is_some())
            && self.known().filter(|k| k.kind == Kind::Form).count() <= 1
            && self.known().filter(|k| k.is_theme()).count() <= 1
    }

    /// The single theme condition, when the URL holds exactly one.
    pub fn branch(&self) -> Option<Branch> {
        let mut themes = self.known().filter(|k| k.is_theme());
        let only = themes.next()?;
        if themes.next().is_some() {
            return None;
        }
        Some(match &only.kind {
            Kind::Child(parent) => Branch {
                root: parent.clone(),
                child: Some(only.tag.clone()),
            },
            _ => Branch {
                root: only.tag.clone(),
                child: None,
            },
        })
    }

    /// The root of a URL child, for slug-only callers (applied chip context).
    pub fn parent_of(&self, slug: &str) -> Option<&TagRefDto> {
        self.conditions
            .iter()
            .find(|c| requested_slug(&c.slug) == requested_slug(slug))
            .and_then(|c| match &c.known.as_ref()?.kind {
                Kind::Child(parent) => Some(parent),
                _ => None,
            })
    }

    pub fn form_selected(&self, tag_id: &str) -> bool {
        self.known()
            .any(|k| k.kind == Kind::Form && k.tag.tag_id == tag_id)
    }

    pub fn root_state(&self, tag_id: &str) -> RootState {
        if self
            .known()
            .any(|k| k.kind == Kind::Root && k.tag.tag_id == tag_id)
        {
            RootState::Selected
        } else if self
            .known()
            .any(|k| matches!(&k.kind, Kind::Child(p) if p.tag_id == tag_id))
        {
            RootState::Path
        } else {
            RootState::Off
        }
    }

    pub fn child_selected(&self, tag_id: &str) -> bool {
        self.known()
            .any(|k| matches!(k.kind, Kind::Child(_)) && k.tag.tag_id == tag_id)
    }

    /// Choose a form: replaces the form of a V2-shaped URL, adds to any other.
    pub fn choose_form(&self, form: &TagRefDto) -> Result<Vec<String>, Limit> {
        let structured = self.structured();
        self.next(form, |k| structured && k.kind == Kind::Form)
    }

    /// Choose a root: its whole branch. A selected child of it is dropped (reselecting the root
    /// or “Tất cả” widens again); another branch is replaced in a V2-shaped URL.
    pub fn choose_root(&self, root: &TagRefDto) -> Result<Vec<String>, Limit> {
        let structured = self.structured();
        self.next(root, |k| {
            matches!(&k.kind, Kind::Child(p) if p.tag_id == root.tag_id)
                || (structured && k.is_theme())
        })
    }

    /// Choose a child of `root`: narrows that branch (the root and a sibling give way).
    pub fn choose_child(&self, child: &TagRefDto, root: &TagRefDto) -> Result<Vec<String>, Limit> {
        let structured = self.structured();
        self.next(child, |k| k.in_branch(root) || (structured && k.is_theme()))
    }

    /// “Bỏ lọc <cha>” and × on a child: drop the whole branch, keep every other condition.
    pub fn without_branch(&self, root: &TagRefDto) -> Vec<String> {
        self.conditions
            .iter()
            .filter(|c| !c.known.as_ref().is_some_and(|k| k.in_branch(root)))
            .map(Condition::slug)
            .collect()
    }

    fn next(
        &self,
        chosen: &TagRefDto,
        replaced: impl Fn(&Known) -> bool,
    ) -> Result<Vec<String>, Limit> {
        let mut tags: Vec<String> = self
            .conditions
            .iter()
            .filter(|c| {
                !c.known
                    .as_ref()
                    .is_some_and(|k| k.tag.tag_id == chosen.tag_id || replaced(k))
            })
            .map(Condition::slug)
            .collect();
        tags.push(chosen.slug.clone());
        let mut distinct: Vec<String> = tags.iter().map(|t| requested_slug(t)).collect();
        distinct.sort();
        distinct.dedup();
        if distinct.len() > MAX_FILTER_TAGS {
            return Err(Limit(tags));
        }
        Ok(tags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn reference(id: &str, label: &str, slug: &str) -> TagRefDto {
        TagRefDto {
            tag_id: id.into(),
            label: label.into(),
            slug: slug.into(),
        }
    }

    fn tag(r: &TagRefDto, facet: &str, parent: Option<&TagRefDto>) -> TagDto {
        TagDto {
            tag_id: r.tag_id.clone(),
            facet: facet.into(),
            label: r.label.clone(),
            slug: r.slug.clone(),
            description: None,
            status: "active".into(),
            successor: None,
            parent: parent.cloned(),
        }
    }

    struct World {
        tags: HashMap<String, TagDto>,
        gia_dinh: TagRefDto,
        que_huong: TagRefDto,
        tinh_me: TagRefDto,
        tinh_cha: TagRefDto,
        tho: TagRefDto,
        tan_van: TagRefDto,
    }

    fn world() -> World {
        let gia_dinh = reference("r1", "Gia đình", "gia-đình");
        let que_huong = reference("r2", "Quê hương", "quê-hương");
        let tinh_me = reference("c1", "Tình mẹ", "tình-mẹ");
        let tinh_cha = reference("c2", "Tình cha", "tình-cha");
        let tho = reference("f1", "Thơ", "thơ");
        let tan_van = reference("f2", "Tản văn", "tản-văn");
        let mut tags = HashMap::new();
        for (r, facet, parent) in [
            (&gia_dinh, "theme", None),
            (&que_huong, "theme", None),
            (&tinh_me, "theme", Some(&gia_dinh)),
            (&tinh_cha, "theme", Some(&gia_dinh)),
            (&tho, "form", None),
            (&tan_van, "form", None),
        ] {
            tags.insert(r.slug.clone(), tag(r, facet, parent));
        }
        let mut retired = tag(&reference("x1", "Mùa thu", "mùa-thu"), "theme", None);
        retired.status = "retired".into();
        tags.insert("mùa-thu".into(), retired);
        // An alias spelling resolves to the canonical child.
        tags.insert("mẹ-hiền".into(), tags["tình-mẹ"].clone());
        World {
            tags,
            gia_dinh,
            que_huong,
            tinh_me,
            tinh_cha,
            tho,
            tan_van,
        }
    }

    impl World {
        fn select(&self, url: &[&str]) -> Selection {
            let url: Vec<String> = url.iter().map(|s| (*s).to_owned()).collect();
            Selection::classify(&url, |slug| self.tags.get(slug))
        }
    }

    #[test]
    fn parent_then_child_then_back_to_the_whole_branch_keeps_the_form() {
        let w = world();
        let empty = w.select(&[]);
        assert!(empty.structured() && empty.branch().is_none());
        assert_eq!(empty.choose_root(&w.gia_dinh).unwrap(), ["gia-đình"]);

        let form = w.select(&["thơ"]);
        assert_eq!(form.choose_root(&w.gia_dinh).unwrap(), ["thơ", "gia-đình"]);

        let parent = w.select(&["thơ", "gia-đình"]);
        assert_eq!(
            parent.branch(),
            Some(Branch {
                root: w.gia_dinh.clone(),
                child: None
            })
        );
        assert_eq!(parent.root_state("r1"), RootState::Selected);
        // The child replaces its inferred parent: the URL holds only real conditions.
        assert_eq!(
            parent.choose_child(&w.tinh_me, &w.gia_dinh).unwrap(),
            ["thơ", "tình-mẹ"]
        );

        let child = w.select(&["thơ", "tình-mẹ"]);
        assert_eq!(child.root_state("r1"), RootState::Path);
        assert!(child.child_selected("c1") && !child.child_selected("c2"));
        assert_eq!(child.branch().unwrap().child, Some(w.tinh_me.clone()));
        // Reselecting the root or “Tất cả” drops only the child.
        assert_eq!(child.choose_root(&w.gia_dinh).unwrap(), ["thơ", "gia-đình"]);
        // A sibling replaces the child within the branch.
        assert_eq!(
            child.choose_child(&w.tinh_cha, &w.gia_dinh).unwrap(),
            ["thơ", "tình-cha"]
        );
        // Switching roots drops the old branch condition and keeps the form.
        assert_eq!(
            child.choose_root(&w.que_huong).unwrap(),
            ["thơ", "quê-hương"]
        );
        // Choosing a form replaces the form and keeps the branch.
        assert_eq!(
            child.choose_form(&w.tan_van).unwrap(),
            ["tình-mẹ", "tản-văn"]
        );
        // “Bỏ lọc Gia đình” drops the branch, never the form.
        assert_eq!(child.without_branch(&w.gia_dinh), ["thơ"]);
        assert_eq!(parent.without_branch(&w.gia_dinh), ["thơ"]);
        // Reselecting what is selected is the same URL.
        assert_eq!(
            parent.choose_root(&w.gia_dinh).unwrap(),
            ["thơ", "gia-đình"]
        );
        assert_eq!(parent.choose_form(&w.tho).unwrap(), ["gia-đình", "thơ"]);
    }

    #[test]
    fn a_deep_linked_alias_opens_its_branch_and_new_urls_use_the_canonical_slug() {
        let w = world();
        let alias = w.select(&["mẹ-hiền"]);
        assert!(alias.structured());
        assert_eq!(alias.branch().unwrap().root, w.gia_dinh);
        assert_eq!(alias.parent_of("MẸ-HIỀN"), Some(&w.gia_dinh));
        assert_eq!(alias.choose_form(&w.tho).unwrap(), ["tình-mẹ", "thơ"]);
    }

    #[test]
    fn v1_and_unknown_urls_are_kept_whole_and_refuse_a_fifth_tag_at_the_choice() {
        let w = world();
        // Two themes: a V1 AND link. Choices add; the other conditions stay.
        let legacy = w.select(&["gia-đình", "quê-hương"]);
        assert!(!legacy.structured() && legacy.branch().is_none());
        assert_eq!(
            legacy.choose_form(&w.tho).unwrap(),
            ["gia-đình", "quê-hương", "thơ"]
        );
        // Narrowing one branch of a V1 link still replaces that root, not the other one.
        assert_eq!(
            legacy.choose_child(&w.tinh_me, &w.gia_dinh).unwrap(),
            ["quê-hương", "tình-mẹ"]
        );
        // A retired or unknown slug is never dropped by a choice.
        let retired = w.select(&["mùa-thu"]);
        assert!(!retired.structured());
        assert_eq!(
            retired.choose_root(&w.gia_dinh).unwrap(),
            ["mùa-thu", "gia-đình"]
        );
        let unknown = w.select(&["không-rõ", "thơ"]);
        assert_eq!(
            unknown.choose_form(&w.tan_van).unwrap(),
            ["không-rõ", "thơ", "tản-văn"]
        );
        let full = w.select(&["thơ", "gia-đình", "quê-hương", "mùa-thu"]);
        assert!(matches!(full.choose_form(&w.tan_van), Err(Limit(tags)) if tags.len() == 5));
        // A choice that stays within the limit (reselect, or one replacing a child) passes.
        assert_eq!(full.choose_form(&w.tho).map(|t| t.len()), Ok(4));
        let narrowing = w.select(&["thơ", "gia-đình", "quê-hương", "mùa-thu"]);
        assert_eq!(
            narrowing.choose_child(&w.tinh_me, &w.gia_dinh).unwrap(),
            ["thơ", "quê-hương", "mùa-thu", "tình-mẹ"]
        );
    }
}
