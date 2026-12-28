//! CommonMark AST to a closed set of Leptos nodes. The same projection runs in SSR and WASM.
use leptos::prelude::*;
use url::Url;
use vink_markdown_text::media::{ImageTarget, image_target};
use vink_markdown_text::{Event, HeadingLevel, Tag, commonmark};
use vink_ui::{Button, ButtonVariant, Heading, TypeRole};

/// Each host constructs these only from its own authorized manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPicture {
    pub asset: String,
    pub url: String,
    pub width: u32,
    pub height: u32,
}

impl StoredPicture {
    /// Hosts cap the reading frame against their column and the small viewport.
    pub fn frame_style(&self) -> String {
        format!(
            "--image-width:{}px;--image-ratio:calc({} / {})",
            self.width, self.width, self.height
        )
    }
}

/// Keep a complete opening paragraph or stanza when it fits. Short blocks can
/// share the description. Never split a word (including combining marks or emoji).
#[derive(Default)]
struct Snippet {
    text: String,
    length: usize,
    new_block: bool,
}

impl Snippet {
    const TARGET: usize = 120;
    const MAX: usize = 160;

    fn append(&mut self, source: &str) -> bool {
        for line in source.lines().flat_map(|line| line.split('\r')) {
            if line.trim().is_empty() {
                self.new_block = true;
                continue;
            }
            // Prefer the last whole line to a fragment of the next one.
            if self.length >= Self::TARGET
                && (self.new_block
                    || self.length + 3 + line.trim().chars().take(Self::MAX).count() > Self::MAX)
            {
                return false;
            }
            let mut separator = if self.text.is_empty() {
                ""
            } else if self.new_block {
                " "
            } else {
                " / "
            };
            self.new_block = false;
            for word in line.split_whitespace() {
                let length =
                    separator.len() + word.chars().take(Self::MAX - self.length + 1).count();
                if self.length + length > Self::MAX {
                    return false;
                }
                self.text.push_str(separator);
                self.text.push_str(word);
                self.length += length;
                separator = " ";
            }
        }
        self.new_block = true;
        self.length < Self::TARGET
    }
}

pub fn excerpt(source: &str) -> String {
    let mut snippet = Snippet::default();
    snippet.append(source);
    snippet.text
}

// Bound both the Rust/DOM recursion and the indentation of very deeply nested manuscripts.
// Fall back to literal presentation, with the source H1 still in its position.
const MAX_NESTING: usize = 24;

pub struct Markdown {
    nodes: Vec<Node>,
    pub has_h1: bool,
}

/// A heading that will actually be rendered, with its original anchor even after title extraction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub id: String,
    pub level: u8,
    pub label: String,
}

enum Node {
    Text(String),
    RawHtml(String),
    Code(String),
    SoftBreak,
    HardBreak,
    Rule,
    Group(Element, Vec<Node>),
}

enum Element {
    Paragraph,
    Title(usize),
    CompactHeading,
    Heading(HeadingLevel, usize),
    Quote,
    CodeBlock,
    HtmlBlock,
    BulletList,
    OrderedList(u64),
    Item,
    Emphasis,
    Strong,
    Link(Option<String>),
    /// The id of an internal reference. An authored URL is never kept.
    Image(Option<String>),
    /// A linked image of the author's own draft, drawn where its reference stands.
    Picture(Box<PicturePlace>),
    Review(usize, ReviewSlot),
}

type ReviewSlot = std::sync::Arc<dyn Fn(usize) -> AnyView + Send + Sync>;

struct PicturePlace {
    picture: StoredPicture,
    /// Which drawn picture this is, from 1, when there are several.
    number: Option<usize>,
    /// A link already takes the press here.
    in_link: bool,
}

impl Markdown {
    pub fn parse(source: &str) -> Self {
        Self::parse_document(source, true)
    }

    /// Untitled drafts keep every H1 as part of the body. In particular the literal
    /// fallback must not cut out a late H1 and lose its text on deeply nested documents.
    pub fn parse_untitled(source: &str) -> Self {
        Self::parse_document(source, false)
    }

    fn parse_document(source: &str, use_first_h1: bool) -> Self {
        let mut heading_count = 0;
        let mut has_h1 = !use_first_h1;
        match parse_nodes(
            &mut commonmark(source),
            0,
            false,
            &mut heading_count,
            &mut has_h1,
        ) {
            Some(nodes) => Self {
                nodes,
                has_h1: use_first_h1 && has_h1,
            },
            None if use_first_h1 => Self::literal_fallback(source),
            None => Self {
                nodes: vec![Node::Group(
                    Element::HtmlBlock,
                    vec![Node::Text(source.to_owned())],
                )],
                has_h1: false,
            },
        }
    }

    fn literal_fallback(source: &str) -> Self {
        let heading = commonmark(source)
            .into_offset_iter()
            .filter_map(|(event, range)| match event {
                Event::Start(Tag::Heading { level, .. }) => Some((level, range)),
                _ => None,
            })
            .enumerate()
            .find(|(_, (level, _))| *level == HeadingLevel::H1);
        let verbatim =
            |text: &str| Node::Group(Element::HtmlBlock, vec![Node::Text(text.to_owned())]);
        let nodes = match &heading {
            Some((index, (_, range))) => vec![
                verbatim(&source[..range.start]),
                Node::Group(Element::Title(index + 1), Vec::new()),
                verbatim(&source[range.end..]),
            ],
            None => vec![verbatim(source)],
        };
        Self {
            nodes,
            has_h1: heading.is_some(),
        }
    }

    /// Use exactly the rendered anchors, excluding the title and empty entries.
    pub fn sections(&self) -> Vec<Section> {
        fn visit(nodes: &[Node], out: &mut Vec<Section>) {
            for node in nodes {
                match node {
                    Node::Group(Element::Heading(level, index), children) => {
                        let mut text = String::new();
                        plain_text(children, &mut text);
                        let label = text.split_whitespace().collect::<Vec<_>>().join(" ");
                        if !label.is_empty() {
                            out.push(Section {
                                id: heading_id(*index),
                                level: *level as u8,
                                label,
                            });
                        }
                    }
                    Node::Group(
                        Element::Quote
                        | Element::Item
                        | Element::BulletList
                        | Element::OrderedList(_),
                        children,
                    ) => visit(children, out),
                    _ => {}
                }
            }
        }
        let mut sections = Vec::new();
        visit(&self.nodes, &mut sections);
        sections
    }

    /// Remove the work's title when it is the opening block and return its stable anchor.
    /// The source and every other heading anchor stay as authored.
    pub fn take_leading_title(&mut self) -> Option<String> {
        let Some(Node::Group(Element::Title(index), _)) = self.nodes.first() else {
            return None;
        };
        let anchor = heading_id(*index);
        self.nodes.remove(0);
        self.has_h1 = false;
        Some(anchor)
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn description(&self) -> String {
        let mut snippet = Snippet::default();
        append_description(&self.nodes, &mut snippet);
        snippet.text
    }

    /// Draws the images the App linked to this draft (#1220). Every other reference, every external
    /// image and everything written as code stays text and requests nothing.
    pub fn show_pictures(&mut self, pictures: &[StoredPicture]) {
        if pictures.is_empty() {
            return;
        }
        let mut places = Vec::new();
        collect_pictures(&mut self.nodes, pictures, false, &mut places);
        let several = places.len() > 1;
        for (index, element) in places.into_iter().enumerate() {
            if let Element::Picture(place) = element {
                place.number = several.then_some(index + 1);
            }
        }
    }

    /// Use exactly the same parsed nodes as Product. The host owns all authorized
    /// URLs, load status and interactions. An authored link must not wrap a control.
    pub fn review_pictures(
        &mut self,
        pictures: &[StoredPicture],
        slot: impl Fn(usize) -> AnyView + Send + Sync + 'static,
    ) -> Vec<(StoredPicture, String)> {
        self.place_pictures(pictures, slot, true)
    }

    /// Reader preserves ordinary text links. Only unwrap one around an
    /// actual image slot, so that a retry button is never inside an anchor.
    pub fn reader_pictures(
        &mut self,
        pictures: &[StoredPicture],
        slot: impl Fn(usize) -> AnyView + Send + Sync + 'static,
    ) -> Vec<(StoredPicture, String)> {
        self.place_pictures(pictures, slot, false)
    }

    fn place_pictures(
        &mut self,
        pictures: &[StoredPicture],
        slot: impl Fn(usize) -> AnyView + Send + Sync + 'static,
        review: bool,
    ) -> Vec<(StoredPicture, String)> {
        fn visit(
            nodes: &mut [Node],
            pictures: &[StoredPicture],
            slot: &ReviewSlot,
            placed: &mut Vec<(StoredPicture, String)>,
            review: bool,
        ) {
            for node in nodes {
                let Node::Group(element, children) = node else {
                    continue;
                };
                match element {
                    Element::Image(Some(id)) => {
                        if let Some(image) = pictures.iter().find(|picture| picture.asset == *id) {
                            let mut alt = String::new();
                            plain_text(children, &mut alt);
                            *element = Element::Review(placed.len(), slot.clone());
                            placed.push((image.clone(), alt));
                        }
                    }
                    Element::Image(None) => {}
                    _ => {
                        let start = placed.len();
                        visit(children, pictures, slot, placed, review);
                        if let Element::Link(href) = element
                            && (review || placed.len() > start)
                        {
                            *href = None;
                        }
                    }
                }
            }
        }
        let mut placed = Vec::new();
        visit(
            &mut self.nodes,
            pictures,
            &(std::sync::Arc::new(slot) as ReviewSlot),
            &mut placed,
            review,
        );
        placed
    }

    pub fn render(self, title: &str) -> AnyView {
        let content = render_nodes(self.nodes, title);
        view! { <div class="vk-document vk-markdown" data-format="markdown">{content}</div> }
            .into_any()
    }
}

pub fn render_comment(source: String) -> AnyView {
    let nodes = parse_nodes(&mut commonmark(&source), 0, true, &mut 0, &mut false)
        .unwrap_or_else(|| vec![Node::Group(Element::HtmlBlock, vec![Node::Text(source)])]);
    let children = render_nodes(nodes, "");
    view! { <div class="vk-discussion-body vk-comment-markdown">{children}</div> }.into_any()
}

fn parse_nodes<'a>(
    events: &mut impl Iterator<Item = Event<'a>>,
    depth: usize,
    compact: bool,
    heading_count: &mut usize,
    has_h1: &mut bool,
) -> Option<Vec<Node>> {
    let mut nodes = Vec::new();
    while let Some(event) = events.next() {
        let node = match event {
            Event::Start(tag) => {
                if depth == MAX_NESTING {
                    return None;
                }
                let element = match tag {
                    Tag::Paragraph => Element::Paragraph,
                    Tag::Heading { .. } if compact => Element::CompactHeading,
                    Tag::Heading { level, .. } => {
                        *heading_count += 1;
                        if level == HeadingLevel::H1 && !*has_h1 {
                            *has_h1 = true;
                            Element::Title(*heading_count)
                        } else {
                            Element::Heading(level, *heading_count)
                        }
                    }
                    Tag::BlockQuote(_) => Element::Quote,
                    Tag::CodeBlock(_) => Element::CodeBlock,
                    Tag::HtmlBlock => Element::HtmlBlock,
                    Tag::List(None) => Element::BulletList,
                    Tag::List(Some(start)) => Element::OrderedList(start),
                    Tag::Item => Element::Item,
                    Tag::Emphasis => Element::Emphasis,
                    Tag::Strong => Element::Strong,
                    Tag::Link { dest_url, .. } => Element::Link(safe_href(&dest_url)),
                    Tag::Image { dest_url, .. } => Element::Image(match image_target(&dest_url) {
                        ImageTarget::Media(id) => Some(id.to_owned()),
                        ImageTarget::External | ImageTarget::Malformed => None,
                    }),
                    // Extension-only tags have no mapping. If exposed by a parser change, fail
                    // closed to the literal projection.
                    _ => return None,
                };
                Node::Group(
                    element,
                    parse_nodes(events, depth + 1, compact, heading_count, has_h1)?,
                )
            }
            Event::End(_) => break,
            Event::Text(text) => Node::Text(text.into_string()),
            Event::Code(code) => Node::Code(code.into_string()),
            Event::Html(html) | Event::InlineHtml(html) => Node::RawHtml(html.into_string()),
            Event::SoftBreak => Node::SoftBreak,
            Event::HardBreak => Node::HardBreak,
            Event::Rule => Node::Rule,
            _ => return None,
        };
        nodes.push(node);
    }
    Some(nodes)
}

fn collect_pictures<'a>(
    nodes: &'a mut [Node],
    pictures: &[StoredPicture],
    in_link: bool,
    places: &mut Vec<&'a mut Element>,
) {
    for node in nodes {
        let Node::Group(element, children) = node else {
            continue;
        };
        if let Element::Image(Some(id)) = element
            && let Some(picture) = pictures.iter().find(|picture| picture.asset == *id)
        {
            *element = Element::Picture(Box::new(PicturePlace {
                picture: picture.clone(),
                number: None,
                in_link,
            }));
            places.push(element);
        } else {
            let in_link = in_link || matches!(element, Element::Link(_));
            collect_pictures(children, pictures, in_link, places);
        }
    }
}

/// Only authored navigation links are allowed. The shared rule refuses ambiguous characters and
/// other schemes before URL normalization; authored source is not trimmed into something else.
/// Image destinations are never passed here, and no authored URL is used as a resource source:
/// a drawn picture takes its address from the list the App linked to the draft.
fn safe_href(href: &str) -> Option<String> {
    if vink_ui::safe_href(href) != Some(href) {
        return None;
    }
    if (href.starts_with('#') && href.len() > 1) || vink_ui::internal_path(href).is_some() {
        return Some(href.to_owned());
    }
    let (scheme, rest) = href.split_once("://")?;
    if !(scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        || rest.starts_with(['/', '?', '#'])
    {
        return None;
    }
    let url = Url::parse(href).ok()?;
    (url.host().is_some() && url.username().is_empty() && url.password().is_none())
        .then(|| url.into())
}

fn plain_text(nodes: &[Node], output: &mut String) {
    for node in nodes {
        match node {
            Node::Text(text) | Node::Code(text) => output.push_str(text),
            Node::SoftBreak | Node::HardBreak => output.push('\n'),
            Node::Group(Element::HtmlBlock, _) | Node::RawHtml(_) | Node::Rule => {}
            Node::Group(_, children) => plain_text(children, output),
        }
    }
}

fn append_description(nodes: &[Node], snippet: &mut Snippet) -> bool {
    nodes.iter().all(|node| match node {
        Node::Group(Element::Paragraph, children) => {
            let mut text = String::new();
            plain_text(children, &mut text);
            snippet.append(&text)
        }
        Node::Group(
            Element::Quote | Element::BulletList | Element::OrderedList(_) | Element::Item,
            children,
        ) => append_description(children, snippet),
        // A preface before the first H1 stands on its own.
        Node::Group(Element::Title(_) | Element::Heading(..), _) | Node::Rule => {
            snippet.text.is_empty()
        }
        _ => true,
    })
}

fn render_nodes(nodes: Vec<Node>, title: &str) -> Vec<AnyView> {
    nodes.into_iter().map(|node| node.render(title)).collect()
}

impl Node {
    fn render(self, title: &str) -> AnyView {
        match self {
            Self::Text(text) | Self::RawHtml(text) => text.into_any(),
            Self::Code(code) => view! { <code>{code}</code> }.into_any(),
            Self::SoftBreak => "\n".into_any(),
            Self::HardBreak => view! { <br/> }.into_any(),
            Self::Rule => view! { <hr/> }.into_any(),
            Self::Group(element, nodes) => element.render(nodes, title),
        }
    }
}

impl Element {
    fn render(self, nodes: Vec<Node>, title: &str) -> AnyView {
        match self {
            Self::Title(index) => {
                let title = title.to_owned();
                view! { <Heading level=vink_ui::HeadingLevel::H1 role=TypeRole::Display id=heading_id(index)>{title}</Heading> }.into_any()
            }
            Self::Image(_) => {
                view! { <span class="vk-markdown__image">{description(&nodes)}</span> }.into_any()
            }
            Self::Review(index, slot) => slot(index),
            Self::Picture(place) => view! {
                <LinkedPicture place=*place alt=description(&nodes) />
            }
            .into_any(),
            Self::Link(href) => {
                let mut label = String::new();
                plain_text(&nodes, &mut label);
                let children = render_nodes(nodes, title);
                match href.filter(|_| !label.trim().is_empty()) {
                    Some(href) => {
                        view! { <a href=href rel="ugc noreferrer">{children}</a> }.into_any()
                    }
                    None => children.into_any(),
                }
            }
            Self::CompactHeading => {
                view! { <p><strong>{render_nodes(nodes, title)}</strong></p> }.into_any()
            }
            Self::Paragraph => view! { <p>{render_nodes(nodes, title)}</p> }.into_any(),
            Self::Heading(level, index) => heading(level, index, render_nodes(nodes, title)),
            Self::Quote => {
                view! { <blockquote>{render_nodes(nodes, title)}</blockquote> }.into_any()
            }
            Self::CodeBlock => {
                view! { <pre tabindex="0"><code>{render_nodes(nodes, title)}</code></pre> }
                    .into_any()
            }
            Self::HtmlBlock => {
                view! { <div class="vk-markdown__literal">{render_nodes(nodes, title)}</div> }
                    .into_any()
            }
            Self::BulletList => view! { <ul>{render_nodes(nodes, title)}</ul> }.into_any(),
            Self::OrderedList(start) => {
                view! { <ol start=start>{render_nodes(nodes, title)}</ol> }.into_any()
            }
            Self::Item => view! { <li>{render_nodes(nodes, title)}</li> }.into_any(),
            Self::Emphasis => view! { <em>{render_nodes(nodes, title)}</em> }.into_any(),
            Self::Strong => view! { <strong>{render_nodes(nodes, title)}</strong> }.into_any(),
        }
    }
}

fn description(nodes: &[Node]) -> String {
    let mut alt = String::new();
    plain_text(nodes, &mut alt);
    if alt.trim().is_empty() {
        alt = "Ảnh".into();
    }
    alt
}

/// The place is reserved by the stored size, so loading never moves the text. When the bytes do not
/// arrive the description stays, with another try.
#[component]
fn LinkedPicture(place: PicturePlace, alt: String) -> impl IntoView {
    let PicturePlace {
        picture,
        number,
        in_link,
    } = place;
    let failed = RwSignal::new(false);
    let frame = picture.frame_style();
    let picture = StoredValue::new(picture);
    let alt = StoredValue::new(alt);
    let retry_label = StoredValue::new(match number {
        Some(number) => format!("Thử tải lại ảnh {number}"),
        None => "Thử tải lại ảnh".to_owned(),
    });
    view! {
        <span class="vk-markdown__picture" style=frame>
            <Show
                when=move || !failed.get()
                fallback=move || view! {
                    <span class="vk-markdown__image">{alt.get_value()}</span>
                    <span class="vk-markdown__picture-problem" role="status">"Chưa tải được ảnh này."</span>
                    {(!in_link).then(|| view! {
                        <Button
                            variant=ButtonVariant::Tonal
                            accessible_label=Signal::stored(retry_label.get_value())
                            on_press=move |_| failed.set(false)
                        >
                            "Thử lại"
                        </Button>
                    })}
                }
            >
                {move || {
                    let picture = picture.get_value();
                    view! {
                        <img
                            src=picture.url
                            width=picture.width
                            height=picture.height
                            alt=alt.get_value()
                            loading="lazy"
                            decoding="async"
                            on:error=move |_| failed.set(true)
                        />
                    }
                }}
            </Show>
        </span>
    }
}

fn heading_id(index: usize) -> String {
    format!("muc-{index}")
}

fn heading(level: HeadingLevel, index: usize, children: Vec<AnyView>) -> AnyView {
    let id = heading_id(index);
    match level {
        HeadingLevel::H1 => view! { <h1 id=id>{children}</h1> }.into_any(),
        HeadingLevel::H2 => view! { <h2 id=id>{children}</h2> }.into_any(),
        HeadingLevel::H3 => view! { <h3 id=id>{children}</h3> }.into_any(),
        HeadingLevel::H4 => view! { <h4 id=id>{children}</h4> }.into_any(),
        HeadingLevel::H5 => view! { <h5 id=id>{children}</h5> }.into_any(),
        HeadingLevel::H6 => view! { <h6 id=id>{children}</h6> }.into_any(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_follow_rendered_anchors_and_exclude_the_work_title() {
        let mut doc = Markdown::parse(
            "# Tên\n\nBến *cũ*\n---\n\n~~~\n# Ẩn\n~~~\n\n#### Bến cũ\n\n#\n\n### [Sông](/x)",
        );
        assert_eq!(doc.take_leading_title().as_deref(), Some("muc-1"));
        let sections = doc.sections();
        assert_eq!(
            sections
                .iter()
                .map(|s| (s.id.as_str(), s.level, s.label.as_str()))
                .collect::<Vec<_>>(),
            [
                ("muc-2", 2, "Bến cũ"),
                ("muc-3", 4, "Bến cũ"),
                ("muc-5", 3, "Sông")
            ]
        );
        let source = "Mở bài\n\n# Muộn\n\n## Bến";
        assert_eq!(Markdown::parse(source).sections().len(), 1);
        let draft = Markdown::parse_untitled(source);
        assert_eq!(draft.sections()[0].label, "Muộn");
        assert!(!draft.has_h1);
        let deep = format!("Lời dẫn\n\n# Muộn\n\n{}Sâu", "> ".repeat(MAX_NESTING + 2));
        let fallback = Markdown::parse_untitled(&deep);
        assert!(fallback.sections().is_empty());
        assert!(matches!(&fallback.nodes[..],
            [Node::Group(Element::HtmlBlock, children)]
            if matches!(&children[..], [Node::Text(text)] if text == &deep)));
    }

    #[test]
    fn authored_links_follow_the_shared_address_rule_and_stay_stricter() {
        for bad in include!("../../../shared/fixtures/refused-addresses.rs") {
            assert_eq!(safe_href(bad), None, "{bad:?}");
        }
        for ok in ["/tac-pham/1", "/a?tag=tho", "#muc-1", "https://vink.vn/a"] {
            assert_eq!(safe_href(ok).as_deref(), Some(ok), "{ok}");
        }
        for stricter in [
            "#",
            " /toi",
            "tac-pham/1",
            "?tag=tho",
            "mailto:a@b.vn",
            "https:///a",
            "https://ai@vink.vn/",
        ] {
            assert_eq!(safe_href(stricter), None, "{stricter:?}");
        }
    }
}
