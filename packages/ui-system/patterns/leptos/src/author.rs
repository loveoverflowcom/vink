//! Who wrote it: author facts and the one identity cluster every surface shares.

use leptos::prelude::*;
use vink_ui::{AuthorByline, AvatarSize, ImageState, Link};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Author {
    pub image: ImageState,
    pub name: String,
    pub key: Option<String>,
    pub published_at: String,
    pub profile: Option<ProfileLink>,
    /// `name` is a terminal or placeholder label from the adapter ("Tài khoản đã xóa", a cache
    /// not yet verified), not a pen name: it gets the neutral mark, never initials or a handle.
    pub neutral: bool,
    pub is_moderator: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileLink {
    pub href: String,
    pub handle: String,
}

/// The accessible name of a profile link: two people may share a pen name, the handle may not.
fn profile_label(name: &str, handle: &str) -> String {
    format!("Mở hồ sơ {name} (@{handle})")
}

/// Inline reference (reply context): natural reading, handle in the accessible name only.
#[component]
pub(crate) fn ProfileName(
    name: String,
    #[prop(optional_no_strip)] profile: Option<ProfileLink>,
    id: String,
) -> impl IntoView {
    match profile {
        Some(profile) => {
            let label = profile_label(&name, &profile.handle);
            view! {
                <Link href=profile.href attr:id=id attr:data-profile-return="true" attr:aria-label=label>
                    <span class="vk-discussion-context__name">{name}</span>
                </Link>
            }.into_any()
        }
        None => view! { <span class="vk-discussion-context__name">{name}</span> }.into_any(),
    }
}

/// One author cluster for card, ReaderHeader, root and reply (#352): avatar → pen name →
/// @handle, one link only for a verified profile. `name_view` may render the name (highlight).
#[component]
pub fn AuthorIdentity(
    author: Author,
    #[prop(optional_no_strip)] id: Option<String>,
    #[prop(default = AvatarSize::Feed)] size: AvatarSize,
    #[prop(optional_no_strip)] name_view: Option<AnyView>,
    #[prop(optional)] highlight_handle: bool,
    #[prop(optional)] is_bot: bool,
) -> impl IntoView {
    let profile = author.profile.filter(|_| !author.neutral);
    let label = profile
        .as_ref()
        .map(|p| profile_label(&author.name, &p.handle));
    let (href, handle) = match profile {
        Some(p) => (p.href, Some(p.handle)),
        None => (String::new(), None),
    };
    view! {
        <AuthorByline name=author.name identity_key=author.key.unwrap_or_default() size
            neutral=author.neutral is_moderator=author.is_moderator is_bot image=Signal::stored(author.image) href handle link_id=id link_label=label name_view highlight_handle />
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(name: &str, handle: Option<&str>, neutral: bool) -> Author {
        Author {
            image: Default::default(),
            name: name.into(),
            key: None,
            published_at: "2026-11-20T02:00:00Z".into(),
            profile: handle.map(|h| ProfileLink {
                href: format!("/@{h}"),
                handle: h.into(),
            }),
            neutral,
            is_moderator: false,
        }
    }

    #[test]
    fn author_identity_distinguishes_shared_pen_names_and_never_rebuilds_a_deleted_person() {
        let render = |author: Author| {
            Owner::new()
                .with(|| view! { <AuthorIdentity author id=Some("who".into()) /> }.to_html())
        };
        let a = render(person("Hải Đường Nhỏ", Some("hai-duong-nho"), false));
        let b = render(person("Hải Đường Nhỏ", Some("hai-duong-pho"), false));
        for (html, handle) in [(&a, "hai-duong-nho"), (&b, "hai-duong-pho")] {
            assert_eq!(html.matches("<a").count(), 1, "{html}");
            assert!(html.contains(&format!(r#"href="/@{handle}""#)), "{html}");
            assert!(
                html.contains(&format!(">@{handle}<")),
                "visible handle: {html}"
            );
            assert!(
                html.contains(&format!("Mở hồ sơ Hải Đường Nhỏ (@{handle})")),
                "{html}"
            );
        }
        // A deleted label is never a link, a handle or initials, even if a stale ref leaked in.
        let deleted = render(person("Tài khoản đã xóa", Some("old-person"), true));
        assert!(
            !deleted.contains("href") && !deleted.contains("old-person"),
            "{deleted}"
        );
        assert!(deleted.contains(r#"data-initials="""#), "{deleted}");
        // Unavailable/legacy text keeps its name (initials) without a link or handle.
        let unavailable = render(person("Mộc Miên", None, false));
        assert!(
            !unavailable.contains("href") && unavailable.contains(r#"data-initials="MM""#),
            "{unavailable}"
        );
    }
}
