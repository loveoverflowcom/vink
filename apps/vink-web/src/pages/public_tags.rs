//! Public tag footer list shared by Reader and Submitted Revision views (#711, #738).
use crate::contract::PublicTagDto;
use leptos::prelude::*;

/// At most this many child themes follow the author's tags in the Reader footer (#738).
const READER_CHILD_TAGS: usize = 3;

/// The author's tags, then up to three child themes in the server's order: each identity once,
/// no inferred root and no source badge (Q24).
fn reader_tags(tags: Vec<PublicTagDto>, child_tags: Vec<PublicTagDto>) -> Vec<PublicTagDto> {
    let mut shown = tags;
    let mut children = 0;
    for tag in child_tags {
        if children == READER_CHILD_TAGS {
            break;
        }
        if shown.iter().all(|seen| seen.tag_id != tag.tag_id) {
            shown.push(tag);
            children += 1;
        }
    }
    shown
}

#[component]
pub(super) fn PublicTags(
    tags: Vec<PublicTagDto>,
    #[prop(optional)] child_tags: Vec<PublicTagDto>,
) -> impl IntoView {
    let tags = reader_tags(tags, child_tags);
    // A work without tags renders nothing, so the footer keeps no empty gap (#711).
    (!tags.is_empty()).then(|| {
        view! {
            <ul class="vk-reader-tags flex flex-wrap [list-style:none] m-0 p-0 gap-vk-2" aria-label="Thẻ tác phẩm">
                {tags.into_iter().map(|tag| view! {
                    <li class="flex min-w-0">
                        <a class="vk-reader-tag" href=crate::routes::Page::Tag.href(&tag.tag_id, Some(&tag.label))>
                            <span data-nosnippet="">{tag.label.clone()}</span>
                        </a>
                    </li>
                }).collect_view()}
            </ul>
        }
    })
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    #[test]
    fn reader_footer_adds_at_most_three_distinct_children_after_the_author_tags() {
        let tag = |id: &str| PublicTagDto {
            tag_id: id.into(),
            facet: "theme".into(),
            label: id.into(),
            slug: id.into(),
        };
        let ids = |tags: Vec<PublicTagDto>| tags.into_iter().map(|t| t.tag_id).collect::<Vec<_>>();
        assert_eq!(
            ids(reader_tags(vec![tag("tho"), tag("ky-uc")], vec![])),
            ["tho", "ky-uc"]
        );
        assert_eq!(
            ids(reader_tags(
                vec![tag("tho")],
                vec![tag("a"), tag("b"), tag("c"), tag("d"), tag("e")]
            )),
            ["tho", "a", "b", "c"]
        );
        // A label merged into an author's own tag, or sent twice, appears once.
        assert_eq!(
            ids(reader_tags(
                vec![tag("tho"), tag("a")],
                vec![tag("a"), tag("b"), tag("b")]
            )),
            ["tho", "a", "b"]
        );
        assert!(reader_tags(vec![], vec![]).is_empty());
        let html = Owner::new().with(|| {
            view! { <PublicTags tags=vec![tag("tho")] child_tags=vec![tag("a"), tag("b"), tag("c"), tag("d")] /> }.to_html()
        });
        assert_eq!(html.matches("<li").count(), 4, "{html}");
        assert!(
            html.contains(r#"href="/tags/a/a""#) && !html.contains(r#"href="/tags/d/d""#),
            "{html}"
        );
    }
}
