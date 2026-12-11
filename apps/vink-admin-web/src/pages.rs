//! The four groups of Vink Admin (#747 Q13): Thành viên · Kiểm duyệt & AI · Phản hồi · Hệ thống
//! (gồm Nhật ký), the overview and the not-found page. Each group owns its module.

use leptos::prelude::*;
use vink_ui::{Heading, HeadingLevel, IconName, Link, Text, TextTone, TypeRole};

use crate::session::{AdminSession, Gate};

/// One administrative group: route, name, icon and what it is for.
pub struct Group {
    pub key: &'static str,
    pub href: &'static str,
    pub label: &'static str,
    pub icon: IconName,
    pub summary: &'static str,
}

pub const GROUPS: [Group; 4] = [
    Group {
        key: "members",
        href: "/thanh-vien",
        label: "Thành viên",
        icon: IconName::Person,
        summary: "Ghế Admin, quyền Moderator và nhóm kiểm duyệt.",
    },
    Group {
        key: "moderation",
        href: "/kiem-duyet",
        label: "Kiểm duyệt & AI",
        icon: IconName::VerifiedUser,
        summary: "Tự động duyệt, hàng chờ, phản đối và lịch sử quyết định.",
    },
    Group {
        key: "feedback",
        href: "/phan-hoi",
        label: "Phản hồi",
        icon: IconName::ChatBubbleOutline,
        summary: "Báo cáo nội dung và phản hồi về tài khoản, quyền riêng tư.",
    },
    Group {
        key: "system",
        href: "/he-thong",
        label: "Hệ thống",
        icon: IconName::Devices,
        summary: "Phiên quản trị, trạng thái vận hành, thống kê và nhật ký.",
    },
];

#[component]
pub(crate) fn PageHeader(
    #[prop(into)] title: String,
    #[prop(into)] summary: String,
) -> impl IntoView {
    view! {
        <header class="vk-admin-page__header">
            <Heading level=HeadingLevel::H1 id="admin-page-title">{title}</Heading>
            <Text role=TypeRole::Body tone=TextTone::Muted>{summary}</Text>
        </header>
    }
}

#[component]
pub fn Overview() -> impl IntoView {
    let session = AdminSession::get();
    let name = move || match session.gate.get() {
        Gate::Active { staff, .. } => staff.display_name,
        _ => String::new(),
    };
    view! {
        <section class="vk-admin-page" aria-labelledby="admin-page-title">
            <PageHeader title="Tổng quan" summary="Chọn một nhóm để bắt đầu." />
            <Text role=TypeRole::Body>{move || format!("Xin chào, {}.", name())}</Text>
            <ul class="vk-admin-groups" role="list">
                {GROUPS.iter().map(|group| view! {
                    <li>
                        <a class="vk-admin-group-card" href=group.href data-group=group.key>
                            <span class="vk-admin-group-card__icon" aria-hidden="true">
                                <vink_ui::Icon name=group.icon />
                            </span>
                            <span class="vk-admin-group-card__label">{group.label}</span>
                            <span class="vk-admin-group-card__summary">{group.summary}</span>
                        </a>
                    </li>
                }).collect_view()}
            </ul>
        </section>
    }
}

#[component]
pub fn NotFound() -> impl IntoView {
    view! {
        <section class="vk-admin-page" aria-labelledby="admin-page-title">
            <PageHeader title="Không tìm thấy trang" summary="Đường dẫn này không có trong Vink Admin." />
            <p><Link href="/">"Về Tổng quan"</Link></p>
        </section>
    }
}
