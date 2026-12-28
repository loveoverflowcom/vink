//! `/privacy` và `/terms` (#1238, design R3.3 part C), và hai khối “Về Vink” dẫn tới chúng.
//!
//! Public drafts carry their status in the page itself. Showing them does not collect consent.
//! The deployment switch controls both direct visits and all three entry points.

use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use vink_ui::{ButtonVariant, Icon, IconName, IconSize, Link, LinkButton, LinkVariant};

use crate::api::legal_pages_open;
use crate::routes::{HOME_PATH, PRIVACY_PATH, TERMS_PATH};

const PRIVACY_TITLE: &str = "Chính sách quyền riêng tư";
const TERMS_TITLE: &str = "Điều khoản sử dụng";

enum Block {
    Paragraph(&'static str),
    /// A fact still awaiting confirmation from the operator.
    Pending(&'static str),
    Facts(&'static [(&'static str, &'static str)]),
}

struct Section {
    /// Address of the section, when another page or a consent screen links to it.
    id: Option<&'static str>,
    /// `None` shows the Vink mark.
    icon: Option<IconName>,
    title: &'static str,
    blocks: &'static [Block],
}

struct Document {
    path: &'static str,
    title: &'static str,
    description: &'static str,
    summary: [(IconName, &'static str); 4],
    sections: &'static [Section],
    next: (IconName, &'static str, &'static str),
}

use Block::{Facts, Paragraph, Pending};

const DRAFT_STATUS: &str = "Bản nháp · Chưa có hiệu lực";
const CONTACT: Block = Pending("Tên đơn vị vận hành và email hỗ trợ đang chờ xác nhận.");

static PRIVACY: Document = Document {
    path: PRIVACY_PATH,
    title: PRIVACY_TITLE,
    description: "Vink lưu dữ liệu nào, dùng để làm gì, chia sẻ với ai và xóa ra sao.",
    summary: [
        (
            IconName::Mail,
            "Email chỉ dùng cho tài khoản, không hiện công khai.",
        ),
        (
            IconName::Key,
            "Vink dùng mã tài khoản Google để nhận ra bạn khi đăng nhập.",
        ),
        (
            IconName::EditOutline,
            "Chỉ bạn thấy bản nháp. Bản gửi duyệt được lưu riêng.",
        ),
        (
            IconName::DeleteOutline,
            "Bạn có thể xóa tài khoản trong Cài đặt.",
        ),
    ],
    sections: &[
        Section {
            id: None,
            icon: None,
            title: "Ai vận hành Vink",
            blocks: &[
                Paragraph(
                    "Chính sách này mô tả cách Vink xử lý dữ liệu khi bạn đọc, viết và góp ý tại vink.forum.",
                ),
                CONTACT,
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::DescriptionOutline),
            title: "Dữ liệu Vink lưu",
            blocks: &[Facts(&[
                (
                    "Tài khoản",
                    "Email, trạng thái xác minh và tên đăng nhập nếu có. Nếu bạn đặt mật khẩu, Vink lưu bản băm của mật khẩu để kiểm tra khi đăng nhập.",
                ),
                (
                    "Hồ sơ",
                    "Bút danh, địa chỉ trang tác giả, ảnh đại diện và lời giới thiệu bạn chọn. Bạn có thể chỉnh quyền hiển thị trong Cài đặt.",
                ),
                (
                    "Bài viết",
                    "Bản nháp, các bản đã gửi duyệt và nhận xét. Khi bạn sửa bản nháp, bản đang công khai vẫn giữ nguyên.",
                ),
                (
                    "Hoạt động",
                    "Bài đọc gần đây, bài đã lưu và người bạn theo dõi. Danh sách đọc gần đây và bài đã lưu chỉ hiển thị cho bạn.",
                ),
                (
                    "Lượt xem",
                    "Để tránh đếm trùng, Vink dùng mã tài khoản nếu bạn đã đăng nhập. Với khách, Vink lưu một mã ngẫu nhiên trong cookie của trình duyệt trong 24 giờ.",
                ),
            ])],
        },
        Section {
            id: Some("google"),
            icon: Some(IconName::Key),
            title: "Khi bạn đăng nhập bằng Google",
            blocks: &[
                Paragraph("Mục này chỉ áp dụng nếu bạn chọn Tiếp tục với Google."),
                Facts(&[
                    (
                        "Vink nhận",
                        "Địa chỉ email, trạng thái xác minh email, mã định danh tài khoản Google (sub) và tên miền tổ chức nếu có. Vink không xin tên, ảnh, danh bạ hay thư của bạn.",
                    ),
                    (
                        "Dùng để",
                        "Vink dùng mã định danh để nhận ra tài khoản đã liên kết. Khi bạn dùng Google lần đầu với email đã có trên Vink, bạn phải nhập mã gửi đến email đó để liên kết hai tài khoản.",
                    ),
                    (
                        "Lưu bao lâu",
                        "Vink giữ liên kết với Google cho đến khi bạn xóa tài khoản Vink. Đổi email trên Vink không làm mất liên kết.",
                    ),
                    (
                        "Chia sẻ",
                        "Khi cần gửi mã xác nhận, Vink chuyển địa chỉ email người nhận, tiêu đề và nội dung thư chứa mã cho Resend.",
                    ),
                    (
                        "Bỏ liên kết",
                        "Vink chưa có nút tự bỏ liên kết. Thu hồi quyền trong tài khoản Google không xóa dữ liệu đã lưu ở Vink. Bạn có thể xóa tài khoản Vink trong Cài đặt.",
                    ),
                ]),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::Devices),
            title: "Bên xử lý dữ liệu cùng Vink",
            blocks: &[
                Paragraph(
                    "Resend chuyển thư xác nhận đến email của bạn. Cloudflare chuyển tiếp và bảo vệ kết nối tới vink.forum.",
                ),
                Pending(
                    "Vink đang xác nhận phạm vi xử lý của Cloudflare, nhà cung cấp và vị trí máy chủ, cùng các dịch vụ kiểm duyệt bên ngoài nếu có.",
                ),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::History),
            title: "Lưu trong bao lâu",
            blocks: &[
                Facts(&[
                    (
                        "Mã xác nhận",
                        "Vink xóa mã trong thư sau khi xử lý xong và giữ bản ghi yêu cầu thêm 7 ngày kể từ lúc mã hết hạn.",
                    ),
                    ("Phiên đăng nhập", "30 ngày sau khi phiên kết thúc."),
                    (
                        "Chống lạm dụng",
                        "Vink xóa bộ đếm theo mạng sau 1 ngày. Bộ đếm không lưu địa chỉ mạng gốc.",
                    ),
                ]),
                Pending("Thời gian lưu bản sao dự phòng đang chờ xác nhận."),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::DeleteOutline),
            title: "Khi bạn xóa tài khoản",
            blocks: &[
                Paragraph(
                    "Trong Cài đặt, mở Quản lý tài khoản rồi chọn Xóa tài khoản. Vink xóa email, mật khẩu và liên kết Google, đăng xuất mọi thiết bị, gỡ tác phẩm và dọn dữ liệu thuộc diện xóa trong 30 ngày.",
                ),
                Paragraph(
                    "Để chặn các lượt đăng nhập đã bắt đầu trước khi gỡ liên kết, Vink giữ bản băm của mã định danh Google. Với tài khoản đã xóa, Vink xóa bản băm trong đợt dọn định kỳ sau khi đã gỡ liên kết ít nhất một ngày. Với tài khoản còn hoạt động, Vink giữ bản băm để đối soát.",
                ),
                Paragraph(
                    "Nhận xét công khai còn hợp lệ vẫn hiển thị nhưng không gắn tên bạn. Địa chỉ trang tác giả cũ không được cấp lại. Vink giữ một số mã và lịch sử thao tác không chứa nội dung bài viết.",
                ),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::Schedule),
            title: "Khi chính sách thay đổi",
            blocks: &[
                Paragraph("Khi chính sách được duyệt, ngày có hiệu lực sẽ xuất hiện ở đầu trang."),
                Pending("Cách thông báo cho bạn khi có thay đổi lớn đang chờ xác nhận."),
            ],
        },
    ],
    next: (IconName::DescriptionOutline, TERMS_TITLE, TERMS_PATH),
};

static TERMS: Document = Document {
    path: TERMS_PATH,
    title: TERMS_TITLE,
    description: "Quyền và trách nhiệm khi bạn viết, đọc và góp ý trên Vink.",
    summary: [
        (IconName::EditOutline, "Tác phẩm bạn viết vẫn là của bạn."),
        (
            IconName::PersonOutline,
            "Bạn cần đủ 16 tuổi để tạo tài khoản thành viên.",
        ),
        (
            IconName::VerifiedUserOutline,
            "Bài và nhận xét có thể được kiểm duyệt.",
        ),
        (
            IconName::DeleteOutline,
            "Bạn có thể ngừng dùng và xóa tài khoản.",
        ),
    ],
    sections: &[
        Section {
            id: None,
            icon: None,
            title: "Về Vink",
            blocks: &[
                Paragraph(
                    "Vink là nơi viết, đọc và góp ý cho thơ, tản văn và truyện ngắn. Bạn có thể đọc bài công khai mà không cần tài khoản hoặc khai tuổi.",
                ),
                CONTACT,
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::PersonOutline),
            title: "Tài khoản",
            blocks: &[
                Paragraph(
                    "Để tạo tài khoản thành viên, bạn phải tự xác nhận mình đã đủ 16 tuổi, kể cả khi đăng ký bằng Google. Bạn không cần cung cấp ngày sinh.",
                ),
                Paragraph(
                    "Nếu biết người dùng chưa đủ 16 tuổi, Vink sẽ khóa tài khoản và xử lý dữ liệu theo quy trình xóa tài khoản.",
                ),
                Paragraph(
                    "Hãy giữ kín mật khẩu và mã xác nhận. Báo cho Vink nếu bạn nghĩ có người khác vào tài khoản của mình.",
                ),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::EditOutline),
            title: "Tác phẩm của bạn",
            blocks: &[
                Paragraph(
                    "Bạn giữ quyền tác giả với những gì mình viết. Khi bạn đăng công khai, Vink hiển thị tác phẩm đó cho người đọc trên Vink.",
                ),
                Paragraph(
                    "Bạn chịu trách nhiệm về nội dung mình đăng. Chỉ đăng tác phẩm của bạn hoặc tác phẩm bạn được phép đăng.",
                ),
                Pending(
                    "Phạm vi sử dụng tác phẩm ngoài việc hiển thị trên Vink đang chờ xác nhận.",
                ),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::VerifiedUserOutline),
            title: "Nội dung và kiểm duyệt",
            blocks: &[
                Paragraph(
                    "Bài viết được duyệt trước khi hiện công khai. Vink có thể từ chối, ẩn hoặc gỡ nội dung vi phạm. Bạn có thể xem kết quả duyệt trong Bàn viết.",
                ),
                Pending("Quy tắc cộng đồng đang chờ duyệt."),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::ChatBubbleOutline),
            title: "Góp ý và nhận xét",
            blocks: &[Paragraph(
                "Hãy góp ý về tác phẩm, không công kích người viết. Tác giả có thể tắt nhận xét ở bài của mình nhưng không sửa hay xóa nhận xét của người khác.",
            )],
        },
        Section {
            id: None,
            icon: Some(IconName::Logout),
            title: "Ngừng sử dụng",
            blocks: &[Paragraph(
                "Để xóa tài khoản, mở Cài đặt, chọn Quản lý tài khoản rồi chọn Xóa tài khoản. Nhận xét công khai còn hợp lệ có thể vẫn hiển thị mà không gắn tên bạn. Vink có thể tạm khóa tài khoản vi phạm điều khoản.",
            )],
        },
        Section {
            id: None,
            icon: Some(IconName::Schedule),
            title: "Hiệu lực và thay đổi",
            blocks: &[
                Paragraph("Khi điều khoản được duyệt, ngày có hiệu lực sẽ xuất hiện ở đầu trang."),
                Pending("Thông tin về luật áp dụng đang chờ xác nhận."),
            ],
        },
    ],
    next: (IconName::VerifiedUserOutline, PRIVACY_TITLE, PRIVACY_PATH),
};

fn block(value: &'static Block) -> AnyView {
    match value {
        Paragraph(text) => view! { <p class="vk-legal__text">{*text}</p> }.into_any(),
        Pending(text) => view! {
            <p class="vk-legal__text"><mark class="vk-legal__pending">{*text}</mark></p>
        }
        .into_any(),
        Facts(rows) => view! {
            <dl class="vk-legal__facts">
                {rows.iter().map(|(term, detail)| view! {
                    <div><dt>{*term}</dt><dd>{*detail}</dd></div>
                }).collect_view()}
            </dl>
        }
        .into_any(),
    }
}

fn mark() -> impl IntoView {
    view! { <span class="vk-brand__lockup" aria-hidden="true"></span> }
}

fn document_view(document: &'static Document) -> AnyView {
    if !legal_pages_open() {
        return view! { <super::NotFound /> }.into_any();
    }
    let (next_icon, next_label, next_href) = document.next;
    view! {
        <Title text=format!("{} — Vink", document.title) />
        // The draft is for review; indexing starts with the approved text.
        <Meta name="robots" content="noindex" />
        <super::PublicHead title=document.title.to_owned() description=document.description.to_owned()
            canonical=crate::canonical_url(document.path) />
        <article id="legal" class="vk-legal">
            <div class="vk-legal__top">
                <a class="vk-legal__home" href=HOME_PATH aria-label="Vink, trang chủ">{mark()}<span>"Vink"</span></a>
                <header class="vk-legal__header">
                    <h1 id="legal-title" tabindex="-1">{document.title}</h1>
                    <p><Icon name=IconName::Schedule size=IconSize::Small />
                        <strong>{DRAFT_STATUS}</strong></p>
                </header>
            </div>
            <section id="summary" class="vk-legal__section" aria-labelledby="summary-title">
                <h2 id="summary-title"><Icon name=IconName::ShortText /><span>"Tóm tắt"</span></h2>
                <ul class="vk-legal__summary" role="list">
                    {document.summary.iter().map(|(icon, text)| view! {
                        <li><Icon name=*icon /><span>{*text}</span></li>
                    }).collect_view()}
                </ul>
            </section>
            {document.sections.iter().map(|section| view! {
                <section id=section.id class="vk-legal__section">
                    <h2>
                        {match section.icon {
                            Some(name) => view! { <Icon name /> }.into_any(),
                            None => mark().into_any(),
                        }}
                        <span>{section.title}</span>
                    </h2>
                    {section.blocks.iter().map(block).collect_view()}
                </section>
            }).collect_view()}
            <nav class="vk-legal__next" aria-label="Đi tiếp">
                <LinkButton variant=ButtonVariant::Tonal leading=next_icon trailing=IconName::ArrowForward href=next_href>
                    {next_label}
                </LinkButton>
                <LinkButton variant=ButtonVariant::Tonal leading=IconName::ExploreOutline href=HOME_PATH>
                    "Khám phá"
                </LinkButton>
            </nav>
        </article>
    }
    .into_any()
}

#[component]
pub(crate) fn PrivacyPolicy() -> impl IntoView {
    document_view(&PRIVACY)
}

#[component]
pub(crate) fn Terms() -> impl IntoView {
    document_view(&TERMS)
}

const LINKS: [(IconName, &str, &str); 2] = [
    (IconName::DescriptionOutline, TERMS_TITLE, TERMS_PATH),
    (IconName::VerifiedUserOutline, PRIVACY_TITLE, PRIVACY_PATH),
];

/// The end of Khám phá. Server-rendered for every viewer and list state, so a crawler or a
/// reader without JavaScript can tell what Vink is. `/` and every tag page end with the same block,
/// so it stays out of search snippets, which belong to each page's own content (#1210).
#[component]
pub(crate) fn AboutVink() -> impl IntoView {
    view! {
        <section id="about-vink" data-nosnippet="" class="vk-about" aria-labelledby="about-vink-title">
            <h2 id="about-vink-title" class="vk-ui-visually-hidden">"Về Vink"</h2>
            <div class="vk-about__intro">
                {mark()}
                <p>"Nơi người Việt viết, đọc và góp ý cho thơ, tản văn và truyện ngắn."</p>
            </div>
            {legal_pages_open().then(|| view! {
                <div class="vk-about__links">
                    {LINKS.map(|(_, label, href)| view! {
                        <a href=href>{label}</a>
                    }).collect_view()}
                </div>
            })}
        </section>
    }
}

/// Under the sign-in and sign-up forms of `/me`.
#[component]
pub(crate) fn AuthLegal() -> impl IntoView {
    legal_pages_open().then(|| {
        view! {
            <nav id="auth-legal" class="vk-auth-legal" aria-label="Thông tin pháp lý">
                <p>"Đọc trước bản nháp"</p>
                <a href=TERMS_PATH>"Điều khoản"</a>
                <span aria-hidden="true">"·"</span>
                <a href=PRIVACY_PATH>"Quyền riêng tư"</a>
            </nav>
        }
    })
}

/// The same two links as a group of Cài đặt. The opt-out also removes the heading.
#[component]
pub(crate) fn AboutSettings() -> impl IntoView {
    legal_pages_open().then(|| view! {
        <section id="settings-about" class="mt-vk-4 grid min-w-0 gap-vk-3" aria-labelledby="settings-about-title">
            <vink_ui::Heading id="settings-about-title" level=vink_ui::HeadingLevel::H2
                role=vink_ui::TypeRole::Title class:vk-account-setting-row=true class:vk-settings-about__title=true>
                {mark()}<span>"Về Vink"</span>
            </vink_ui::Heading>
            <div class="vk-account-settings__list">
                {LINKS.map(|(icon, label, href)| view! {
                    <Link attr:class="vk-account-setting-row vk-account-setting-link"
                        variant=LinkVariant::Standalone leading=icon href=href>
                        <span class="vk-account-setting-label">{label}</span>
                        <span class="vk-account-setting-chevron"><Icon name=IconName::ExpandMore /></span>
                    </Link>
                }).collect_view()}
            </div>
        </section>
    })
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn render(open: bool, page: impl FnOnce() -> AnyView) -> String {
        Owner::new().with(|| {
            leptos_meta::provide_meta_context();
            provide_context(crate::server::LegalDraft(open));
            page().to_html()
        })
    }

    #[test]
    fn about_introduces_vink_and_links_the_drafts_only_when_they_are_shown() {
        for open in [false, true] {
            let html = render(open, || view! { <AboutVink /> }.into_any());
            assert!(html.contains("Nơi người Việt viết, đọc và góp ý"));
            // Google honours the attribute on div, span and section only.
            assert!(html.starts_with(r#"<section id="about-vink" data-nosnippet="""#));
            assert!(html.contains(
                r#"<h2 id="about-vink-title" class="vk-ui-visually-hidden">Về Vink</h2>"#
            ));
            assert_eq!(html.contains("vk-about__links"), open);
            for (_, _, href) in LINKS {
                assert_eq!(html.contains(&format!("href=\"{href}\"")), open, "{href}");
            }
        }
    }

    #[test]
    fn public_drafts_identify_their_status_and_unconfirmed_details() {
        for document in [&PRIVACY, &TERMS] {
            let html = render(true, || document_view(document));
            assert_eq!(
                html.matches("vk-legal__pending").count(),
                4,
                "{}",
                document.path
            );
            assert_eq!(html.matches("<h1").count(), 1);
            assert!(html.contains("Bản nháp · Chưa có hiệu lực"));
            assert!(!html.contains("Có hiệu lực từ"));
            assert!(!html.contains("Bạn có thể tự bỏ liên kết"));
        }
    }

    #[test]
    fn age_applies_to_member_registration_including_google_but_not_public_reading() {
        let terms = render(true, || document_view(&TERMS));
        assert!(terms.contains("tự xác nhận mình đã đủ 16 tuổi, kể cả khi đăng ký bằng Google"));
        assert!(terms.contains("đọc bài công khai mà không cần tài khoản hoặc khai tuổi"));
        let policy = render(true, || document_view(&PRIVACY));
        assert!(!policy.contains("ngày sinh"));
        assert!(policy.contains("mã định danh tài khoản Google (sub)"));
    }
}
