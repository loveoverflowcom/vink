//! The four groups of Vink Admin (#747 Q13): Kiểm duyệt & AI · Thành viên · Phản hồi · Hệ thống
//! (gồm Nhật ký), the overview and the not-found page. Each group owns its module.

use leptos::prelude::*;
use vink_ui::{ButtonVariant, Heading, HeadingLevel, IconName};

use crate::api;
use crate::session::AdminSession;
use crate::system::{AutomationDesk, AutomationDialog, AutomationNotice, PausedBanner};

/// One administrative group: route, name and icon.
pub struct Group {
    pub key: &'static str,
    pub href: &'static str,
    pub label: &'static str,
    pub icon: IconName,
}

pub const GROUPS: [Group; 4] = [
    Group {
        key: "moderation",
        href: "/moderation",
        label: "Kiểm duyệt & AI",
        icon: IconName::VerifiedUser,
    },
    Group {
        key: "members",
        href: "/members",
        label: "Thành viên",
        icon: IconName::Person,
    },
    Group {
        key: "feedback",
        href: "/feedback",
        label: "Phản hồi",
        icon: IconName::ChatBubbleOutline,
    },
    Group {
        key: "system",
        href: "/system",
        label: "Hệ thống",
        icon: IconName::Devices,
    },
];

/// How many comments wait, as far as the App said. Works and appeals have no total in the API,
/// so nothing stands in for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Waiting {
    Reading,
    Known(u64),
    Unread,
}

impl Waiting {
    fn line(self) -> Option<String> {
        match self {
            Self::Reading | Self::Known(0) => None,
            Self::Known(count) => Some(format!("{count} nhận xét đang chờ")),
            Self::Unread => Some("Chưa tải được số đang chờ".into()),
        }
    }
}

#[component]
pub fn Overview() -> impl IntoView {
    let session = AdminSession::get();
    let desk = AutomationDesk::open();
    let waiting = RwSignal::new(Waiting::Reading);
    if let Some(scope) = session.scope() {
        leptos::task::spawn_local(async move {
            let reply = api::list_comment_queue(None, Some(1)).await;
            if waiting.is_disposed() || session.scope().as_ref() != Some(&scope) {
                return;
            }
            waiting.set(match reply {
                Ok(page) => {
                    u64::try_from(page.pending_total).map_or(Waiting::Unread, Waiting::Known)
                }
                Err(failure) if failure.ends_session() => {
                    session.refused(&failure);
                    return;
                }
                Err(_) => Waiting::Unread,
            });
        });
    }
    view! {
        <section id="overview-page" class="vk-admin-page" aria-labelledby="admin-page-title">
            <Heading level=HeadingLevel::H1 id="admin-page-title">"Tổng quan"</Heading>
            <PausedBanner desk />
            <AutomationNotice desk />
            <ul class="vk-admin-groups" role="list">
                {GROUPS.iter().map(|group| view! {
                    <li>
                        <a class="vk-admin-group-card" href=group.href data-group=group.key>
                            <span class="vk-admin-group-card__icon" aria-hidden="true">
                                <vink_ui::Icon name=group.icon />
                            </span>
                            <span class="vk-admin-group-card__label">{group.label}</span>
                            {(group.key == "moderation").then(|| view! {
                                <span class="vk-admin-group-card__fact" id="overview-comments-waiting">
                                    {move || waiting.get().line()}
                                </span>
                            })}
                            <span class="vk-admin-group-card__chevron" aria-hidden="true">
                                <vink_ui::Icon name=IconName::ExpandMore />
                            </span>
                        </a>
                    </li>
                }).collect_view()}
            </ul>
        </section>
        <AutomationDialog desk />
    }
}

/// A state that takes the whole page, or a whole list with `level` H2: what happened, at most one sentence, the way out.
#[component]
pub fn PageState(
    icon: IconName,
    title: &'static str,
    title_id: &'static str,
    #[prop(default = HeadingLevel::H1)] level: HeadingLevel,
    /// Something failed, as opposed to something being gone.
    #[prop(optional)]
    failed: bool,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="vk-admin-page-state">
            <span class="vk-admin-page-state__icon" data-failed=failed.then_some("true") aria-hidden="true">
                <vink_ui::Icon name=icon />
            </span>
            <Heading level id=title_id>{title}</Heading>
            {children()}
        </div>
    }
}

#[component]
pub fn NotFound() -> impl IntoView {
    view! {
        <section id="not-found-page" class="vk-admin-page" aria-labelledby="admin-page-title">
            <PageState icon=IconName::ExploreOutline title="Không tìm thấy trang này" title_id="admin-page-title">
                <a id="not-found-home" class=ButtonVariant::Filled.classes() href="/">
                    <span class="vk-ui-button__label">"Về Tổng quan"</span>
                </a>
            </PageState>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_is_shown_only_when_the_app_gave_one_above_zero() {
        assert_eq!(
            Waiting::Known(12).line().as_deref(),
            Some("12 nhận xét đang chờ")
        );
        assert_eq!(Waiting::Known(0).line(), None);
        assert_eq!(Waiting::Reading.line(), None);
        assert_eq!(
            Waiting::Unread.line().as_deref(),
            Some("Chưa tải được số đang chờ")
        );
    }
}
