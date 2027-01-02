//! Pure rules of the Nét specimen: which tags a list offers, what a tag leaves, what an address
//! means. No Leptos, no DOM. Names follow `docs/domains/sketches/technical-design.md`.

use super::samples::SAMPLES;

/// Whose words a block holds. A passage of a work always names its source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    Work { source: &'static str },
    Editor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub voice: Voice,
    pub verse: bool,
    pub text: &'static str,
}

/// One beat of reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub blocks: &'static [Block],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tag {
    pub slug: &'static str,
    pub label: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Art {
    pub svg: &'static str,
    pub alt: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sketch {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// In the editor's order.
    pub tags: &'static [Tag],
    pub frames: &'static [Frame],
    /// The only ending of the trial: a prompt that opens the writing desk.
    pub prompt: &'static str,
    pub art: Option<Art>,
}

impl Sketch {
    /// The first words of the piece, which stand where a picture would.
    pub fn opening(&self) -> &'static Block {
        &self.frames[0].blocks[0]
    }

    /// Frames a reader turns, the ending included.
    pub const fn sheets(&self) -> usize {
        self.frames.len() + 1
    }

    pub fn has(&self, slug: &str) -> bool {
        self.tags.iter().any(|tag| tag.slug == slug)
    }
}

/// One of three surfaces, from the identity alone. Tags never choose a look.
pub fn tone(id: &str) -> usize {
    id.bytes().map(usize::from).sum::<usize>() % 3
}

/// Tags that hold at least one of `list`, most used first, then by label.
pub fn tag_counts(list: &[Sketch]) -> Vec<(Tag, usize)> {
    let mut counts: Vec<(Tag, usize)> = Vec::new();
    for tag in list.iter().flat_map(|sketch| sketch.tags) {
        match counts.iter_mut().find(|(known, _)| known == tag) {
            Some((_, count)) => *count += 1,
            None => counts.push((*tag, 1)),
        }
    }
    counts.sort_by(|(a, m), (b, n)| {
        n.cmp(m)
            .then_with(|| crate::fold(a.label).cmp(&crate::fold(b.label)))
    });
    counts
}

/// A filter is worth offering when it can shorten the list.
pub fn filter_helps(list: &[Sketch]) -> bool {
    let counts = tag_counts(list);
    counts.len() >= 2 && counts.iter().any(|(_, count)| *count < list.len())
}

pub fn with_tag(list: &[Sketch], slug: &str) -> Vec<Sketch> {
    list.iter().filter(|s| s.has(slug)).copied().collect()
}

/// At most two tags on a row; the applied one leads so the row explains why it is there.
pub fn row_tags(sketch: &Sketch, applied: Option<&str>) -> Vec<Tag> {
    let mut tags: Vec<Tag> = sketch.tags.to_vec();
    tags.sort_by_key(|tag| Some(tag.slug) != applied);
    tags.truncate(2);
    tags
}

/// Two other pieces, those sharing a tag first. Never a member's work.
pub fn others(list: &[Sketch], open: &Sketch) -> Vec<Sketch> {
    let mut rest: Vec<Sketch> = list.iter().filter(|s| s.id != open.id).copied().collect();
    rest.sort_by_key(|s| std::cmp::Reverse(open.tags.iter().filter(|t| s.has(t.slug)).count()));
    rest.truncate(2);
    rest
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    Index,
    Grid,
    #[default]
    Lead,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pictures {
    #[default]
    None,
    First,
    All,
    Broken,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Load {
    #[default]
    Ready,
    Loading,
    Empty,
    Failed,
}

/// What the bench decides; it travels in the address beside the page's own state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bench {
    pub layout: Layout,
    pub count: usize,
    pub pictures: Pictures,
    pub load: Load,
}

impl Default for Bench {
    fn default() -> Self {
        Self {
            layout: Layout::default(),
            count: 6,
            pictures: Pictures::default(),
            load: Load::default(),
        }
    }
}

impl Bench {
    pub fn list(&self) -> &'static [Sketch] {
        match self.load {
            Load::Empty => &[],
            _ => &SAMPLES[..self.count.min(SAMPLES.len())],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    List {
        tag: Option<String>,
    },
    Sketch {
        id: String,
        linear: bool,
    },
    /// A destination the specimen names but does not hold.
    Outside {
        name: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub page: Page,
    pub bench: Bench,
}

const LAYOUTS: [(Layout, &str); 3] = [
    (Layout::Index, "a"),
    (Layout::Grid, "b"),
    (Layout::Lead, "c"),
];
const PICTURES: [(Pictures, &str); 4] = [
    (Pictures::None, "none"),
    (Pictures::First, "first"),
    (Pictures::All, "all"),
    (Pictures::Broken, "broken"),
];
const LOADS: [(Load, &str); 4] = [
    (Load::Ready, "ready"),
    (Load::Loading, "loading"),
    (Load::Empty, "empty"),
    (Load::Failed, "failed"),
];

fn pick<T: Copy + Default>(known: &[(T, &str)], raw: &str) -> T {
    known
        .iter()
        .find(|(_, name)| *name == raw)
        .map_or_else(T::default, |(value, _)| *value)
}

fn name<T: Copy + PartialEq>(known: &[(T, &'static str)], value: T) -> &'static str {
    known
        .iter()
        .find(|(candidate, _)| *candidate == value)
        .map_or("", |(_, name)| *name)
}

impl Address {
    /// `query` is the decoded part after `?`. An unknown value falls back to the default.
    pub fn parse(query: &str) -> Self {
        let mut bench = Bench::default();
        let (mut tag, mut id, mut outside, mut linear) = (None, None, None, false);
        for (key, value) in query
            .trim_start_matches('?')
            .split('&')
            .filter_map(|pair| pair.split_once('='))
        {
            match key {
                "tag" => tag = Some(value.to_owned()),
                "id" => id = Some(value.to_owned()),
                "to" => outside = Some(value.to_owned()),
                "mode" => linear = value == "linear",
                "layout" => bench.layout = pick(&LAYOUTS, value),
                "count" => bench.count = value.parse().unwrap_or(bench.count),
                "pictures" => bench.pictures = pick(&PICTURES, value),
                "load" => bench.load = pick(&LOADS, value),
                _ => {}
            }
        }
        let page = match (outside, id) {
            (Some(name), _) => Page::Outside { name },
            (None, Some(id)) => Page::Sketch { id, linear },
            (None, None) => Page::List { tag },
        };
        Self { page, bench }
    }

    pub fn query(&self) -> String {
        let mut pairs = Vec::new();
        match &self.page {
            Page::List { tag } => pairs.extend(tag.iter().map(|tag| format!("tag={tag}"))),
            Page::Sketch { id, linear } => {
                pairs.push(format!("id={id}"));
                if *linear {
                    pairs.push("mode=linear".into());
                }
            }
            Page::Outside { name } => pairs.push(format!("to={name}")),
        }
        let (bench, usual) = (self.bench, Bench::default());
        if bench.layout != usual.layout {
            pairs.push(format!("layout={}", name(&LAYOUTS, bench.layout)));
        }
        if bench.count != usual.count {
            pairs.push(format!("count={}", bench.count));
        }
        if bench.pictures != usual.pictures {
            pairs.push(format!("pictures={}", name(&PICTURES, bench.pictures)));
        }
        if bench.load != usual.load {
            pairs.push(format!("load={}", name(&LOADS, bench.load)));
        }
        pairs.join("&")
    }

    pub fn to(&self, page: Page) -> Self {
        Self {
            page,
            bench: self.bench,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filter_holds_exactly_what_its_count_says() {
        for count in [1, 3, 6, SAMPLES.len()] {
            let list = &SAMPLES[..count];
            for (tag, n) in tag_counts(list) {
                assert_eq!(with_tag(list, tag.slug).len(), n, "{}", tag.slug);
                assert!(n > 0);
            }
        }
    }

    #[test]
    fn one_piece_offers_no_filter_however_many_tags_it_has() {
        assert!(SAMPLES[0].tags.len() >= 2);
        assert!(!filter_helps(&SAMPLES[..1]));
        assert!(filter_helps(&SAMPLES[..3]));
        assert!(!filter_helps(&[]));
    }

    #[test]
    fn a_tag_of_an_absent_piece_is_gone() {
        let all = tag_counts(&SAMPLES[..6]);
        let fewer = tag_counts(&SAMPLES[..3]);
        assert!(all.iter().any(|(t, _)| t.slug == "nobel-van-hoc"));
        assert!(!fewer.iter().any(|(t, _)| t.slug == "nobel-van-hoc"));
    }

    #[test]
    fn the_applied_tag_leads_its_row() {
        let sketch = SAMPLES.iter().find(|s| s.tags.len() > 2).unwrap();
        let last = sketch.tags[sketch.tags.len() - 1];
        assert_eq!(row_tags(sketch, None)[0], sketch.tags[0]);
        assert_eq!(row_tags(sketch, Some(last.slug))[0], last);
        assert_eq!(row_tags(sketch, Some(last.slug)).len(), 2);
    }

    #[test]
    fn addresses_survive_a_round_trip_and_ignore_nonsense() {
        for query in [
            "",
            "tag=nguyen-du",
            "id=kieu",
            "id=kieu&mode=linear&layout=a&count=3&pictures=all",
            "to=Văn đàn",
            "tag=nobel-van-hoc&load=failed",
        ] {
            assert_eq!(Address::parse(query).query(), query);
        }
        assert_eq!(
            Address::parse("?layout=z&count=x&load=?").bench,
            Bench::default()
        );
    }

    #[test]
    fn samples_keep_the_proposed_limits() {
        for s in SAMPLES {
            assert!((1..=4).contains(&s.tags.len()), "{}", s.id);
            assert!((2..=8).contains(&s.frames.len()), "{}", s.id);
            assert!(s.title.chars().count() <= 120, "{}", s.id);
            assert!(s.description.chars().count() <= 200, "{}", s.id);
            for block in s.frames.iter().flat_map(|f| f.blocks) {
                assert!(block.text.chars().count() <= 600, "{}", s.id);
                if let Voice::Work { source } = block.voice {
                    assert!(!source.is_empty(), "{}", s.id);
                }
            }
        }
        let mut ids: Vec<_> = SAMPLES.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), SAMPLES.len());
    }
}
