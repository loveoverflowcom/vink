//! Identity and media: Icon, Avatar, AvatarGroup, AuthorByline, ImageFrame. Components receive
//! resolved facts — a display name, a stable key, an image state — and never look up a profile,
//! an email or an authorised image. Loading, network and authorisation belong to an adapter.

use leptos::prelude::*;

use crate::href::{safe_href, safe_image_src};
use crate::icons::{IconName, VIEW_BOX};
use crate::identity::{initials, tone};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum IconSize {
    /// `size.icon-sm` (20).
    Small,
    /// `size.icon` (24).
    #[default]
    Medium,
}

impl IconName {
    /// Default glyph for actions, including pressed and pending states.
    pub const fn outlined(self) -> Self {
        self.glyph(false)
    }
}

/// A registry icon drawn in `currentColor`. Without `label` it is decorative (hidden from
/// assistive technology), so a labelled control never announces its icon twice.
#[component]
pub fn Icon(
    name: IconName,
    #[prop(optional, into)] label: Option<String>,
    #[prop(optional)] size: IconSize,
) -> impl IntoView {
    render_icon(name.outlined(), label, size)
}

pub(crate) fn render_icon(name: IconName, label: Option<String>, size: IconSize) -> impl IntoView {
    let class = match size {
        IconSize::Small => "vk-ui-icon vk-ui-icon--sm",
        IconSize::Medium => "vk-ui-icon",
    };
    let decorative = label.is_none();
    view! {
        <svg
            class=class
            viewBox=VIEW_BOX
            data-icon=name.id()
            aria-hidden=decorative.then_some("true")
            role=(!decorative).then_some("img")
            aria-label=label
            focusable="false"
        >
            <path d=name.path() fill="currentColor"></path>
        </svg>
    }
}

/// An image the adapter has resolved. Only `Ready` with an accepted `src` shows an image.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum ImageState {
    #[default]
    Absent,
    Loading,
    Ready {
        src: String,
    },
    Failed,
}

impl ImageState {
    pub fn ready(src: impl Into<String>) -> Self {
        Self::Ready { src: src.into() }
    }
}

/// What a frame or avatar shows for a state, given the `src` that already failed to load.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    Image(String),
    Fallback(&'static str),
}

pub fn shown(state: &ImageState, failed: Option<&str>) -> Shown {
    match state {
        ImageState::Ready { src } => match safe_image_src(src) {
            Some(src) if failed != Some(src) => Shown::Image(src.to_string()),
            _ => Shown::Fallback("failed"),
        },
        ImageState::Absent => Shown::Fallback("absent"),
        ImageState::Loading => Shown::Fallback("loading"),
        ImageState::Failed => Shown::Fallback("failed"),
    }
}

/// An `<img>` that reports a load/decode failure, also when
/// the failure happened before hydration attached the handler.
fn image(
    src: String,
    alt: String,
    class: &'static str,
    failed: RwSignal<Option<String>>,
) -> impl IntoView {
    let node = NodeRef::<leptos::html::Img>::new();
    let failed_src = src.clone();
    Effect::new(move |_| {
        if let Some(img) = node.get()
            && img.complete()
            && img.natural_width() == 0
        {
            failed.set(Some(img.get_attribute("src").unwrap_or_default()));
        }
    });
    view! {
        <img
            node_ref=node
            class=class
            src=src
            alt=alt
            decoding="async"
            on:error=move |_| failed.set(Some(failed_src.clone()))
        />
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AvatarSize {
    /// `size.avatar-sm` (32): groups and dense lists.
    Small,
    /// `size.avatar-md` (40): rail/account and the collection page header.
    #[default]
    Medium,
    /// `size.avatar-list` (36): collection mark in list rows.
    List,
    /// Discovery author: 32px at every viewport (TAG-PR-06 R1.2).
    Feed,
    /// Spotlight author: 40 / 38.
    Spotlight,
    /// Reader header author: 44px at every viewport (TAG-PR-06 R1.2).
    Reader,
}

impl AvatarSize {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Small => "sm",
            Self::Medium => "md",
            Self::List => "list",
            Self::Feed => "feed",
            Self::Spotlight => "spotlight",
            Self::Reader => "reader",
        }
    }
}

/// Author and account avatars are different identities; one never stands in for the other.
/// A collection is not a person: its mark is a rounded square (about 28% of the side) whose
/// fallback is a bookmark, never a person glyph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AvatarKind {
    #[default]
    Author,
    Account,
    Collection,
}

impl AvatarKind {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Author => "author",
            Self::Account => "account",
            Self::Collection => "collection",
        }
    }

    const fn fallback_icon(self) -> IconName {
        match self {
            Self::Author | Self::Account => IconName::Person,
            Self::Collection => IconName::Bookmark,
        }
    }

    const fn unnamed(self) -> &'static str {
        match self {
            Self::Author | Self::Account => "Chưa có tên hiển thị",
            Self::Collection => "Tuyển tập chưa có tên",
        }
    }
}

/// A circular avatar (a rounded square for [`AvatarKind::Collection`]): an allowed, loaded image
/// over the initials, the initials over a person or bookmark mark. Its tone comes from
/// `identity_key` only (a collection passes its collection ID, so a rename keeps the colour). `decorative` hides it when a visible name
/// sits next to it (byline), so the name is not read twice.
#[component]
pub fn Avatar(
    #[prop(optional, into)] name: Option<String>,
    #[prop(optional, into)] identity_key: Option<String>,
    #[prop(optional, into)] image: Signal<ImageState>,
    #[prop(optional)] size: AvatarSize,
    #[prop(optional)] kind: AvatarKind,
    #[prop(optional)] decorative: bool,
    #[prop(optional, into)] fallback_text: Option<String>,
) -> impl IntoView {
    let letters = initials(name.as_deref());
    let tone = tone(identity_key.as_deref());
    // `vink-ui.css` maps `data-tone` to the palette; no inline style (Admin CSP drops it).
    let palette = tone.map_or("neutral".to_string(), |t| t.to_string());
    let label = (!decorative).then(|| {
        name.clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| kind.unnamed().into())
    });
    let failed = RwSignal::new(None::<String>);
    let data_initials = letters.clone().unwrap_or_default();
    view! {
        <span
            class=format!("vk-ui-avatar vk-ui-avatar--{}", size.id())
            data-tone=palette
            data-kind=kind.id()
            data-initials=data_initials
            role=label.is_some().then_some("img")
            aria-label=label
            aria-hidden=decorative.then_some("true")
        >
            <span data-nosnippet="" class="vk-ui-avatar__initials" aria-hidden="true">
                {match letters.or(fallback_text) {
                    Some(letters) => letters.into_any(),
                    None => view! { <Icon name=kind.fallback_icon() /> }.into_any(),
                }}
            </span>
            {move || match shown(&image.get(), failed.get().as_deref()) {
                Shown::Image(src) => Some(image_view(src, failed)),
                Shown::Fallback(_) => None,
            }}
        </span>
    }
}

fn image_view(src: String, failed: RwSignal<Option<String>>) -> AnyView {
    image(src, String::new(), "vk-ui-avatar__image", failed).into_any()
}

/// A person in a group: shown in the caller's order, coloured by `key`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Person {
    pub key: Option<String>,
    pub name: Option<String>,
    pub image: ImageState,
}

/// "+N" only when the total is known and larger than what is shown. An unknown total (`None`)
/// or a total smaller than the list (caller error) shows no count — never "+0" or a guess.
pub fn overflow(shown: usize, total: Option<usize>) -> Option<usize> {
    total.filter(|t| *t > shown).map(|t| t - shown)
}

/// The one accessible name of a group.
pub fn group_summary(
    label: &str,
    people: &[Person],
    max_visible: usize,
    total: Option<usize>,
) -> String {
    let names: Vec<String> = people
        .iter()
        .take(max_visible)
        .map(|p| {
            p.name
                .clone()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| "một người chưa có tên".into())
        })
        .collect();
    let shown = names.len();
    match (names.is_empty(), overflow(shown, total)) {
        (true, None) if total == Some(0) => format!("{label}: chưa có ai"),
        (true, None) => format!("{label}: chưa rõ"),
        (_, Some(more)) => format!("{label}: {} và {more} người khác", names.join(", ")),
        (false, None) => format!("{label}: {}", names.join(", ")),
    }
}

/// Up to `max_visible` decorative avatars and a group name; no focus stops inside.
#[component]
pub fn AvatarGroup(
    people: Vec<Person>,
    #[prop(into)] label: String,
    #[prop(default = 3)] max_visible: usize,
    #[prop(optional)] total: Option<usize>,
    #[prop(default = AvatarSize::Small)] size: AvatarSize,
) -> impl IntoView {
    let summary = group_summary(&label, &people, max_visible, total);
    let visible: Vec<Person> = people.into_iter().take(max_visible).collect();
    let more = overflow(visible.len(), total);
    view! {
        <div class="vk-ui-avatar-group" role="img" aria-label=summary>
            {visible
                .into_iter()
                .map(|p| view! {
                    <Avatar
                        name=p.name.unwrap_or_default()
                        identity_key=p.key.unwrap_or_default()
                        image=Signal::stored(p.image)
                        size=size
                        decorative=true
                    />
                })
                .collect_view()}
            {more.map(|n| view! {
                <span class=format!("vk-ui-avatar-group__more vk-ui-avatar--{}", size.id()) aria-hidden="true">
                    {format!("+{n}")}
                </span>
            })}
        </div>
    }
}

/// The visible handle of a verified profile, `@` prefixed once; blank means none.
pub fn handle_text(handle: &str) -> Option<String> {
    let handle = handle.trim().trim_start_matches('@');
    (!handle.is_empty()).then(|| format!("@{handle}"))
}

/// Account kind, not a role. The icon is decorative and the text occurs once, outside any link.
#[component]
pub fn BotBadge(#[prop(optional)] profile: bool) -> impl IntoView {
    view! {
        <span data-nosnippet="" class="vk-ui-bot-badge" data-profile=profile.then_some("true")>
            <Icon name=IconName::SmartToy />
            <span>"Bot"</span>
        </span>
    }
}

/// The public author's current role, from a verified public read.
#[component]
pub fn ModeratorBadge(#[prop(optional)] profile: bool) -> impl IntoView {
    view! {
        <span data-nosnippet="" class="vk-ui-moderator-badge" data-profile=profile.then_some("true")>
            <Icon name=IconName::VerifiedUserOutline />
            <span>"Moderator"</span>
        </span>
    }
}

/// Avatar → name → `@handle` (#352). With a verified `href` the three form one link target and
/// the decorative avatar keeps the name read once; metadata such as time stays outside the link.
/// A neutral byline shows the server label as plain text beside a generic avatar.
#[component]
pub fn AuthorByline(
    #[prop(into)] name: String,
    #[prop(optional, into)] identity_key: Option<String>,
    #[prop(optional, into)] image: Signal<ImageState>,
    /// A profile URL the caller has verified; absent means plain text, never an invented route.
    #[prop(optional, into)]
    href: Option<String>,
    /// The verified handle shown under the name; rendered only together with a safe `href`.
    #[prop(optional_no_strip)]
    handle: Option<String>,
    #[prop(optional_no_strip)] link_id: Option<String>,
    #[prop(optional_no_strip)] link_label: Option<String>,
    /// The name is a placeholder/terminal label: neutral avatar mark and muted text.
    #[prop(optional)]
    neutral: bool,
    #[prop(optional)] is_moderator: bool,
    #[prop(optional)] is_bot: bool,
    #[prop(optional)] meta: Vec<String>,
    #[prop(default = AvatarSize::Feed)] size: AvatarSize,
    /// Optional rendering of `name` (e.g. a search highlight); its text must equal `name`.
    #[prop(optional_no_strip)]
    name_view: Option<AnyView>,
    /// Marks a verified exact Handle match while keeping the canonical Handle text.
    #[prop(optional)]
    highlight_handle: bool,
) -> impl IntoView {
    let blank = name.trim().is_empty();
    let shown_name = if blank {
        "Chưa có tên tác giả".to_string()
    } else {
        name.clone()
    };
    let href = href
        .filter(|_| !neutral)
        .and_then(|h| safe_href(&h).map(str::to_string));
    let handle = href.as_ref().and(handle).and_then(|h| handle_text(&h));
    let meta = meta
        .into_iter()
        .filter(|m| !m.trim().is_empty())
        .collect::<Vec<_>>();
    let name_view = match name_view {
        Some(view) if !blank && !neutral => view,
        _ => shown_name.into_any(),
    };
    let identity = view! {
        <Avatar
            name=if blank || neutral { String::new() } else { name }
            identity_key=if neutral { String::new() } else { identity_key.unwrap_or_default() }
            image=if neutral { Signal::default() } else { image }
            size=size
            decorative=true
        />
        <span class="vk-ui-byline__text">
            <span class="vk-ui-byline__name vk-ui-identity-name" data-blank=blank.then_some("true")
                data-neutral=neutral.then_some("true") data-nosnippet=(blank || neutral).then_some("")>{name_view}</span>
            {handle.map(|handle| view! {
                <span data-nosnippet="" class="vk-ui-byline__handle vk-ui-identity-handle">
                    {if highlight_handle {
                        view! { <mark class="vk-search-mark">{handle}</mark> }.into_any()
                    } else {
                        handle.into_any()
                    }}
                </span>
            })}
        </span>
    };
    let identity = match href {
        Some(href) => view! { <a class="vk-ui-byline__identity" id=link_id aria-label=link_label
        data-profile-return="true" href=href>{identity}</a> }
        .into_any(),
        None => view! { <span class="vk-ui-byline__identity">{identity}</span> }.into_any(),
    };
    let bot = is_bot && !neutral && !blank;
    let moderator = is_moderator && !neutral && !blank && !bot;
    if bot && is_moderator {
        leptos::logging::warn!("Conflicting author projection: bot with Moderator role");
    }
    view! {
        <div class=format!("vk-ui-byline vk-ui-byline--{}", size.id())
            data-moderator=moderator.then_some("true") data-bot=bot.then_some("true")>
            {if bot || moderator {
                let badge = if bot { view! { <BotBadge /> }.into_any() } else { view! { <ModeratorBadge /> }.into_any() };
                view! { <span class="vk-ui-byline__person">{identity}{badge}</span> }.into_any()
            } else {
                identity
            }}
            {(!meta.is_empty()).then(|| view! { <span data-nosnippet="" class="vk-ui-byline__meta">{meta.join(" · ")}</span> })}
        </div>
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AspectRatio {
    Square,
    #[default]
    Landscape,
    Wide,
}

impl AspectRatio {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Square => "square",
            Self::Landscape => "landscape",
            Self::Wide => "wide",
        }
    }
}

/// A fixed-ratio image. Absent, loading and failed images show a quiet neutral fallback with
/// text (no spinner; UIS-03 owns loading indicators). An empty `alt` marks the image decorative.
#[component]
pub fn ImageFrame(
    #[prop(into)] image: Signal<ImageState>,
    #[prop(into)] alt: String,
    #[prop(optional)] ratio: AspectRatio,
) -> impl IntoView {
    let failed = RwSignal::new(None::<String>);
    let decorative = alt.trim().is_empty();
    view! {
        <div class=format!("vk-ui-frame vk-ui-frame--{}", ratio.id())>
            {move || {
                let alt = alt.clone();
                match shown(&image.get(), failed.get().as_deref()) {
                    Shown::Image(src) => image_frame_img(src, alt, failed),
                    Shown::Fallback(state) => {
                        let text = match state {
                            "failed" => "Không tải được ảnh",
                            "loading" => "Đang tải ảnh",
                            _ => "Chưa có ảnh",
                        };
                        let label = (!decorative).then(|| format!("{alt} — {text}"));
                        view! {
                            <div
                                class="vk-ui-frame__fallback"
                                data-state=state
                                role=label.is_some().then_some("img")
                                aria-label=label
                                aria-hidden=decorative.then_some("true")
                            >
                                <Icon name=IconName::Image />
                                <span aria-hidden="true">{text}</span>
                            </div>
                        }
                        .into_any()
                    }
                }
            }}
        </div>
    }
}

fn image_frame_img(src: String, alt: String, failed: RwSignal<Option<String>>) -> AnyView {
    image(src, alt, "vk-ui-frame__image", failed).into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::render;

    #[test]
    fn actions_use_the_outline_even_when_given_a_filled_name() {
        for (input, expected) in [
            (IconName::Edit, IconName::EditOutline),
            (IconName::Bookmark, IconName::BookmarkBorder),
            (IconName::Person, IconName::PersonOutline),
            (IconName::PenFlightFilled, IconName::PenFlight),
            (IconName::Heart, IconName::HeartOutline),
        ] {
            let html = render(move || view! { <Icon name=input /> }.into_any());
            assert!(
                html.contains(&format!("data-icon=\"{}\"", expected.id())),
                "{html}"
            );
            assert!(
                html.contains(&format!("d=\"{}\"", expected.path())),
                "{html}"
            );
        }
        for icon in [IconName::Mail, IconName::PersonAdd, IconName::PersonRemove] {
            assert!(icon.upstream().ends_with("/materialiconsoutlined/24px.svg"));
        }
    }

    #[test]
    fn bot_kind_is_announced_once_and_wins_over_a_conflicting_role() {
        let html = render(|| {
            view! {
            <AuthorByline name="Gợi Chuyện" href="/@goi-chuyen" is_bot=true is_moderator=true meta=vec!["Hôm qua".into()] />
        }.into_any()
        });
        let badge = html.find("vk-ui-bot-badge").unwrap();
        assert!(html.find("</a>").unwrap() < badge && badge < html.find("Hôm qua").unwrap());
        assert_eq!(html.matches(">Bot<").count(), 1);
        assert!(
            html.contains("data-icon=\"smart-toy\"")
                && html[badge..].contains("aria-hidden=\"true\"")
        );
        for denied in [
            "title=",
            "tabindex=",
            "aria-label=",
            "data-moderator",
            "Moderator",
        ] {
            assert!(!html[badge..].contains(denied));
        }
        let hidden = render(|| {
            view! {
                <AuthorByline name="Tài khoản đã xóa" neutral=true is_bot=true />
                <AuthorByline name=" " is_bot=true />
                <AuthorByline name="Bot" />
            }
            .into_any()
        });
        assert!(!hidden.contains("vk-ui-bot-badge"));
    }

    #[test]
    fn moderator_label_is_text_outside_the_profile_link() {
        let html = render(|| {
            view! {
            <AuthorByline name="Nguyễn Thị Phương Thảo" href="/@phuong-thao" is_moderator=true />
        }.into_any()
        });
        let end_of_link = html.find("</a>").expect("linked author");
        let badge = &html[html.find("vk-ui-moderator-badge").expect("moderator badge")..];
        assert!(end_of_link < html.len() - badge.len());
        assert!(badge.contains("Moderator") && badge.contains("aria-hidden=\"true\""));
        assert!(!badge.contains("title=") && !badge.contains("tabindex="));

        let neutral = render(|| {
            view! {
                <AuthorByline name="Tài khoản đã xóa" neutral=true is_moderator=true />
            }
            .into_any()
        });
        assert!(!neutral.contains("vk-ui-moderator-badge"));
    }

    #[test]
    fn only_an_accepted_source_that_has_not_failed_is_shown() {
        let ready = ImageState::ready("/a.webp");
        assert_eq!(shown(&ready, None), Shown::Image("/a.webp".into()));
        assert_eq!(shown(&ready, Some("/a.webp")), Shown::Fallback("failed"));
        assert_eq!(
            shown(&ImageState::ready("javascript:x"), None),
            Shown::Fallback("failed")
        );
    }

    #[test]
    fn avatars_show_initials_tone_and_role() {
        let html = render(|| {
            view! { <Avatar name="An Nhiên" identity_key="author:an-nhien" size=AvatarSize::Feed /> }
                .into_any()
        });
        for needle in [
            ">AN<",
            "data-tone=\"1\"",
            "role=\"img\"",
            "aria-label=\"An Nhiên\"",
            "vk-ui-avatar--feed",
        ] {
            assert!(html.contains(needle), "{needle} in {html}");
        }
        assert!(
            !html.contains("style="),
            "CSP-safe, no inline style: {html}"
        );
        let html = render(|| view! { <Avatar decorative=true /> }.into_any());
        assert!(html.contains("data-tone=\"neutral\""), "{html}");
        assert!(html.contains("data-icon=\"person-outline\""), "{html}");
        assert!(!html.contains("role=\"img\""), "{html}");
    }

    #[test]
    fn collection_marks_are_squares_coloured_by_id_with_a_bookmark_fallback() {
        let mark = |name: &'static str, key: Option<&'static str>| {
            render(move || {
                match key {
                Some(key) => view! {
                    <Avatar name=name identity_key=key
                        size=AvatarSize::List kind=AvatarKind::Collection decorative=true />
                }
                .into_any(),
                None => view! {
                    <Avatar name=name size=AvatarSize::List kind=AvatarKind::Collection decorative=true />
                }
                .into_any(),
            }
            })
        };
        let tone = |html: &str| {
            html.split("data-tone=\"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .map(str::to_string)
        };
        let named = mark("Những ngã rẽ có mưa", Some("col-001"));
        for needle in [
            ">NM<",
            "data-kind=\"collection\"",
            "vk-ui-avatar--list",
            "aria-hidden=\"true\"",
        ] {
            assert!(named.contains(needle), "{needle} in {named}");
        }
        assert!(!named.contains("role=\"img\""), "decorative: {named}");
        assert!(!named.contains("style="), "CSP-safe: {named}");
        // A rename keeps the colour: the tone follows the collection ID only.
        let renamed = mark("Mưa tháng Chạp", Some("col-001"));
        assert_eq!(tone(&named), tone(&renamed));
        assert!(renamed.contains(">MC<"), "{renamed}");
        // No letters: a bookmark, never a person; no ID: the neutral tone.
        let symbol = mark("🌧️", Some("col-002"));
        assert!(symbol.contains("data-icon=\"bookmark-border\""), "{symbol}");
        assert!(!symbol.contains("data-icon=\"person-outline\""), "{symbol}");
        let orphan = mark("Tháng Chạp", None);
        assert_eq!(tone(&orphan).as_deref(), Some("neutral"));
        // Named but not decorative: the collection fallback name, not a person's.
        let html = render(|| view! { <Avatar kind=AvatarKind::Collection /> }.into_any());
        assert!(
            html.contains("aria-label=\"Tuyển tập chưa có tên\""),
            "{html}"
        );
    }

    #[test]
    fn every_avatar_tone_has_a_stylesheet_rule() {
        let css = include_str!("../style/vink-ui.css");
        let tones = std::iter::once("neutral".to_string())
            .chain((1..=crate::identity::TONES).map(|t| t.to_string()));
        for tone in tones {
            let rule = format!(
                ".vk-ui-avatar[data-tone=\"{tone}\"] {{ --vk-ui-avatar-bg: var(--vk-avatar-{tone}); \
                 --vk-ui-avatar-fg: var(--vk-on-avatar-{tone}); }}"
            );
            assert!(css.contains(&rule), "missing {rule}");
        }
    }

    #[test]
    fn groups_never_invent_counts() {
        let people: Vec<Person> = ["An Nhiên", "Trần Linh", "Đỗ Ưng", "Nguyễn"]
            .into_iter()
            .map(|n| Person {
                key: Some(n.into()),
                name: Some(n.into()),
                image: ImageState::Absent,
            })
            .collect();
        assert_eq!(overflow(3, Some(7)), Some(4));
        assert_eq!(overflow(3, None), None);
        assert_eq!(overflow(3, Some(2)), None);
        assert_eq!(overflow(3, Some(3)), None);
        assert_eq!(
            group_summary("Người nhận xét", &people, 3, Some(7)),
            "Người nhận xét: An Nhiên, Trần Linh, Đỗ Ưng và 4 người khác"
        );
        assert_eq!(
            group_summary("Người nhận xét", &people, 3, None),
            "Người nhận xét: An Nhiên, Trần Linh, Đỗ Ưng"
        );
        assert_eq!(
            group_summary("Người nhận xét", &[], 3, None),
            "Người nhận xét: chưa rõ"
        );
        let html = render(move || {
            view! { <AvatarGroup people=people.clone() label="Người nhận xét" /> }.into_any()
        });
        assert!(!html.contains('+'), "unknown total shows no count: {html}");
        assert_eq!(html.matches("aria-label").count(), 1, "{html}");
    }

    #[test]
    fn bylines_read_the_name_once_and_link_only_verified_profiles() {
        let html = render(|| {
            view! {
                <AuthorByline
                    name="Trần Linh"
                    identity_key="author:tran-linh"
                    meta=vec!["02/11/2026".to_string(), "Thơ".to_string()]
                />
            }
            .into_any()
        });
        assert_eq!(html.matches("Trần Linh").count(), 1, "{html}");
        assert!(!html.contains("href"), "{html}");
        assert!(html.contains("02/11/2026 · Thơ"), "{html}");
        let html = render(|| {
            view! { <AuthorByline name="Trần Linh" href="javascript:x" handle=Some("tran-linh".into()) /> }.into_any()
        });
        assert!(!html.contains("href"), "{html}");
        assert!(
            !html.contains("@tran-linh"),
            "an unsafe link shows no handle: {html}"
        );
    }

    #[test]
    fn linked_bylines_wrap_avatar_name_and_handle_in_one_target() {
        let html = render(|| {
            view! {
                <AuthorByline
                    name="Trần Linh"
                    href="/@tran-linh"
                    handle=Some("tran-linh".into())
                    link_id=Some("reader-author".into())
                    link_label=Some("Mở hồ sơ Trần Linh (@tran-linh)".into())
                    image=ImageState::ready("/avatar.webp")
                    name_view=Some(view! { <mark>"Trần Linh"</mark> }.into_any())
                    meta=vec!["02/11/2026".to_string()]
                />
            }
            .into_any()
        });
        let link = html.find("<a").expect("one link");
        let close = html.find("</a>").expect("closed link");
        assert_eq!(html.matches("<a").count(), 1, "{html}");
        let inside = &html[link..close];
        assert!(
            inside.contains("vk-ui-avatar")
                && inside.contains("<mark>Trần Linh</mark>")
                && inside.contains(r#"src="/avatar.webp""#)
                && inside.contains(r#"aria-label="Mở hồ sơ Trần Linh (@tran-linh)""#)
                && inside.contains(r#"href="/@tran-linh""#)
                && inside.contains(
                    r#"class="vk-ui-byline__handle vk-ui-identity-handle">@tran-linh</span>"#
                ),
            "{html}"
        );
        assert!(
            html[close..].contains("02/11/2026"),
            "metadata stays outside the link: {html}"
        );
        assert!(
            inside.contains(r#"id="reader-author""#) && inside.contains("data-profile-return"),
            "{html}"
        );
    }

    #[test]
    fn neutral_labels_ignore_stale_identity_props() {
        let label = "Tài khoản đã xóa";
        let plain = render(move || view! { <AuthorByline name=label neutral=true /> }.into_any());
        let html = render(move || {
            view! {
                <AuthorByline name=label neutral=true identity_key="acct-001"
                    href="/@tac-gia-cu" handle=Some("tac-gia-cu".into())
                    link_id=Some("reader-author".into()) link_label=Some("Mở hồ sơ cũ".into())
                    image=ImageState::ready("/avatar-cu.webp")
                    name_view=Some(view! { <mark>{label}</mark> }.into_any()) />
            }
            .into_any()
        });
        assert!(html.contains(r#"data-initials="""#), "{html}");
        assert!(html.contains(r#"data-tone="neutral""#), "{html}");
        assert!(!html.contains("<a ") && !html.contains("<img "), "{html}");
        assert!(
            html.contains(r#"data-neutral="true""#) && html.contains(label),
            "{html}"
        );
        assert_eq!(
            html, plain,
            "stale identity props must not change the neutral HTML"
        );
        assert_eq!(handle_text("@an"), Some("@an".into()));
        assert_eq!(handle_text("  "), None);
    }
}
