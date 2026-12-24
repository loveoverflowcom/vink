//! `/privacy` và `/terms` (#1238, design R3.3 part C), và hai khối “Về Vink” dẫn tới chúng.
//!
//! The text is a draft: a [`Span::Pending`] stands for a fact only the operator can supply.
//! Until the wording is approved, `api::legal_pages_open` keeps the pages at 404 and removes
//! every link to them, so no deployment presents the draft as terms in force.

use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use vink_ui::{Icon, IconName, IconSize, Link, LinkVariant};

use crate::api::legal_pages_open;
use crate::routes::{HOME_PATH, PRIVACY_PATH, TERMS_PATH};

const PRIVACY_TITLE: &str = "Chính sách quyền riêng tư";
const TERMS_TITLE: &str = "Điều khoản sử dụng";

enum Span {
    Text(&'static str),
    /// A blank for the content owner, shown marked and in capitals.
    Pending(&'static str),
}

enum Block {
    Paragraph(&'static [Span]),
    Facts(&'static [(&'static str, &'static [Span])]),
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

use Block::{Facts, Paragraph};
use Span::{Pending, Text};

const OPERATOR: Span = Pending("TÊN ĐƠN VỊ VẬN HÀNH");
const SUPPORT_EMAIL: Span = Pending("EMAIL HỖ TRỢ");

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
            "Google chỉ gửi cho Vink email và mã tài khoản.",
        ),
        (
            IconName::EditOutline,
            "Bản nháp không công khai cho đến khi bạn đăng.",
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
            blocks: &[Paragraph(&[
                Text("Vink tại vink.forum do "),
                OPERATOR,
                Text(" vận hành. Câu hỏi về dữ liệu của bạn, gửi tới "),
                SUPPORT_EMAIL,
                Text("."),
            ])],
        },
        Section {
            id: None,
            icon: Some(IconName::DescriptionOutline),
            title: "Dữ liệu Vink lưu",
            blocks: &[Facts(&[
                (
                    "Tài khoản",
                    &[Text(
                        "Tên đăng nhập, email đã xác minh và mật khẩu đã mã hóa một chiều. Vink không đọc được mật khẩu của bạn.",
                    )],
                ),
                (
                    "Hồ sơ",
                    &[Text(
                        "Bút danh, địa chỉ tác giả và những gì bạn tự thêm, như lời giới thiệu hay ngày sinh.",
                    )],
                ),
                (
                    "Bài viết",
                    &[Text("Bản nháp, các bản đã gửi và nhận xét của bạn.")],
                ),
                (
                    "Hoạt động",
                    &[Text(
                        "Bài đọc gần đây, bài đã lưu và người bạn theo dõi. Để không đếm trùng lượt xem, Vink đặt một mã ngẫu nhiên trong trình duyệt, hết hạn sau 24 giờ.",
                    )],
                ),
            ])],
        },
        Section {
            id: Some("google"),
            icon: Some(IconName::Key),
            title: "Khi bạn đăng nhập bằng Google",
            blocks: &[
                Paragraph(&[Text(
                    "Mục này chỉ áp dụng nếu bạn chọn Tiếp tục với Google.",
                )]),
                Facts(&[
                    (
                        "Vink nhận",
                        &[Text(
                            "Địa chỉ email, tình trạng xác minh email và mã định danh tài khoản Google (sub). Vink dùng mã này để nhận ra tài khoản đã liên kết. Vink không xin tên, ảnh, danh bạ hay thư của bạn.",
                        )],
                    ),
                    (
                        "Dùng để",
                        &[Text(
                            "Đăng nhập, xác minh email và nhận ra đúng tài khoản Vink của bạn.",
                        )],
                    ),
                    (
                        "Lưu bao lâu",
                        &[Text(
                            "Email và liên kết với Google được giữ cho đến khi bạn xóa tài khoản Vink.",
                        )],
                    ),
                    (
                        "Chia sẻ",
                        &[Text(
                            "Khi cần gửi mã xác nhận, Vink chuyển địa chỉ email người nhận, tiêu đề và nội dung thư chứa mã cho Resend.",
                        )],
                    ),
                    (
                        "Bỏ liên kết",
                        &[
                            Text(
                                "Vink chưa có nút tự bỏ liên kết. Thu hồi quyền trong tài khoản Google không xóa dữ liệu đã lưu ở Vink. Để xóa dữ liệu đó, hãy xóa tài khoản Vink hoặc viết tới ",
                            ),
                            SUPPORT_EMAIL,
                            Text("."),
                        ],
                    ),
                ]),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::Devices),
            title: "Bên xử lý dữ liệu cùng Vink",
            blocks: &[Facts(&[
                ("Resend", &[Text("Nhận địa chỉ email để gửi mã xác nhận.")]),
                (
                    "Cloudflare",
                    &[
                        Text("Chuyển tiếp và bảo vệ kết nối tới vink.forum. "),
                        Pending("XÁC NHẬN PHẠM VI"),
                    ],
                ),
                ("Máy chủ", &[Pending("NHÀ CUNG CẤP, NƠI ĐẶT")]),
                (
                    "Kiểm duyệt",
                    &[Pending("NÊU TÊN NẾU ĐANG BẬT DỊCH VỤ NGOÀI")],
                ),
            ])],
        },
        Section {
            id: None,
            icon: Some(IconName::History),
            title: "Lưu trong bao lâu",
            blocks: &[Facts(&[
                (
                    "Mã xác nhận",
                    &[Text(
                        "Mã bị xóa sau khi thư được xử lý xong. Bản ghi yêu cầu giữ thêm 7 ngày kể từ lúc mã hết hạn.",
                    )],
                ),
                (
                    "Phiên đăng nhập",
                    &[Text("30 ngày sau khi phiên kết thúc.")],
                ),
                (
                    "Chống lạm dụng",
                    &[Text(
                        "Bộ đếm theo mạng, không lưu địa chỉ gốc, xóa sau 1 ngày.",
                    )],
                ),
                ("Bản sao lưu", &[Pending("SỐ NGÀY")]),
            ])],
        },
        Section {
            id: None,
            icon: Some(IconName::DeleteOutline),
            title: "Khi bạn xóa tài khoản",
            blocks: &[
                Paragraph(&[Text(
                    "Mở Cài đặt, Quản lý tài khoản, rồi chọn xóa tài khoản. Vink xóa email, mật khẩu và liên kết Google, đăng xuất mọi thiết bị, gỡ tác phẩm và dọn dữ liệu còn lại trong 30 ngày.",
                )]),
                Paragraph(&[Text(
                    "Vink giữ dấu gỡ liên kết dưới dạng băm của mã định danh Google để chặn các lượt đăng nhập đã bắt đầu trước đó. Với tài khoản đã xóa, Vink dọn dấu này trong đợt dọn định kỳ sau mốc một ngày kể từ khi gỡ liên kết. Với tài khoản chưa xóa, Vink giữ dấu để đối soát.",
                )]),
                Paragraph(&[Text(
                    "Nhận xét công khai của bạn vẫn còn nội dung nhưng không gắn tên bạn nữa. Vink giữ một số mã và lịch sử thao tác không chứa nội dung bài viết.",
                )]),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::Schedule),
            title: "Khi chính sách thay đổi",
            blocks: &[Paragraph(&[
                Text("Vink cập nhật ngày hiệu lực ở đầu trang. "),
                Pending("CÁCH BÁO KHI THAY ĐỔI LỚN"),
            ])],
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
            "Bạn chịu trách nhiệm về nội dung mình đăng.",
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
            blocks: &[Paragraph(&[
                Text("Vink là nơi viết, đọc và góp ý cho thơ, tản văn và truyện ngắn, do "),
                OPERATOR,
                Text(" vận hành."),
            ])],
        },
        Section {
            id: None,
            icon: Some(IconName::PersonOutline),
            title: "Tài khoản",
            blocks: &[Paragraph(&[
                Text("Bạn cần từ "),
                Pending("ĐỘ TUỔI"),
                Text(
                    " trở lên để tạo tài khoản. Hãy giữ kín mật khẩu và mã xác nhận, và báo cho Vink nếu bạn nghĩ có người khác vào tài khoản của mình.",
                ),
            ])],
        },
        Section {
            id: None,
            icon: Some(IconName::EditOutline),
            title: "Tác phẩm của bạn",
            blocks: &[
                Paragraph(&[Text(
                    "Bạn giữ quyền tác giả với những gì mình viết. Khi bạn đăng công khai, Vink được hiển thị tác phẩm đó cho người đọc trên Vink.",
                )]),
                Paragraph(&[Pending("PHẠM VI CHO PHÉP, CẦN NGƯỜI DUYỆT XÁC NHẬN")]),
                Paragraph(&[Text(
                    "Chỉ đăng tác phẩm của bạn hoặc tác phẩm bạn được phép đăng.",
                )]),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::VerifiedUserOutline),
            title: "Nội dung và kiểm duyệt",
            blocks: &[Paragraph(&[
                Text(
                    "Bài viết được duyệt trước khi hiện công khai. Vink có thể từ chối, ẩn hoặc gỡ nội dung vi phạm ",
                ),
                Pending("QUY TẮC CỘNG ĐỒNG"),
                Text(" hoặc pháp luật."),
            ])],
        },
        Section {
            id: None,
            icon: Some(IconName::ChatBubbleOutline),
            title: "Góp ý và nhận xét",
            blocks: &[Paragraph(&[Text(
                "Hãy góp ý về tác phẩm, không công kích người viết. Tác giả có thể tắt nhận xét ở bài của mình nhưng không sửa hay xóa nhận xét của người khác.",
            )])],
        },
        Section {
            id: None,
            icon: Some(IconName::Logout),
            title: "Ngừng sử dụng",
            blocks: &[Paragraph(&[Text(
                "Bạn có thể xóa tài khoản trong Cài đặt. Vink có thể tạm khóa tài khoản vi phạm điều khoản này.",
            )])],
        },
        Section {
            id: None,
            icon: Some(IconName::Mail),
            title: "Thay đổi và liên hệ",
            blocks: &[Paragraph(&[
                Text("Vink cập nhật ngày hiệu lực ở đầu trang khi điều khoản thay đổi. Liên hệ: "),
                SUPPORT_EMAIL,
                Text(". Luật áp dụng: "),
                Pending("CẦN NGƯỜI DUYỆT XÁC NHẬN"),
                Text("."),
            ])],
        },
    ],
    next: (IconName::VerifiedUserOutline, PRIVACY_TITLE, PRIVACY_PATH),
};

fn span(value: &'static Span) -> AnyView {
    match value {
        Text(text) => view! { {*text} }.into_any(),
        Pending(blank) => {
            view! { <mark class="vk-legal__pending">{format!("[{blank}]")}</mark> }.into_any()
        }
    }
}

fn spans(values: &'static [Span]) -> impl IntoView {
    values.iter().map(span).collect_view()
}

fn block(value: &'static Block) -> AnyView {
    match value {
        Paragraph(text) => view! { <p class="vk-legal__text">{spans(text)}</p> }.into_any(),
        Facts(rows) => view! {
            <dl class="vk-legal__facts">
                {rows.iter().map(|(term, detail)| view! {
                    <div><dt>{*term}</dt><dd>{spans(detail)}</dd></div>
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
                        <span>"Có hiệu lực từ "{span(&Pending("NGÀY HIỆU LỰC"))}</span></p>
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
                <a class=vink_ui::ButtonVariant::Tonal.classes() href=next_href>
                    <Icon name=next_icon size=IconSize::Small /><span>{next_label}</span>
                    <Icon name=IconName::ArrowForward size=IconSize::Small />
                </a>
                <a class=vink_ui::ButtonVariant::Tonal.classes() href=HOME_PATH>
                    <Icon name=IconName::ExploreOutline size=IconSize::Small /><span>"Khám phá"</span>
                </a>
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
            <div class="vk-about__intro">
                <h2 id="about-vink-title">{mark()}<span>"Về Vink"</span></h2>
                <p>"Nơi người Việt viết, đọc và góp ý cho thơ, tản văn và truyện ngắn."</p>
            </div>
            {legal_pages_open().then(|| view! {
                <div class="vk-about__links">
                    {LINKS.map(|(icon, label, href)| view! {
                        <a href=href>
                            <Icon name=icon />
                            <span>{label}</span>
                            <span class="vk-about__chevron"><Icon name=IconName::ExpandMore /></span>
                        </a>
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
                <a href=TERMS_PATH>"Điều khoản"</a>
                <span aria-hidden="true">"·"</span>
                <a href=PRIVACY_PATH>"Quyền riêng tư"</a>
            </nav>
        }
    })
}

/// The same two links as a group of Cài đặt. Without approved pages the group has nothing to open.
#[component]
pub(crate) fn AboutSettings() -> impl IntoView {
    legal_pages_open().then(|| view! {
        <section id="settings-about" class="mt-vk-4 grid min-w-0 gap-vk-3" aria-labelledby="settings-about-title">
            <h2 id="settings-about-title" class="vk-settings-about__title">{mark()}<span>"Về Vink"</span></h2>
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
            for (_, _, href) in LINKS {
                assert_eq!(html.contains(&format!("href=\"{href}\"")), open, "{href}");
            }
        }
    }

    #[test]
    fn a_shown_draft_marks_every_blank_and_keeps_out_of_search_engines() {
        for (document, blanks) in [(&PRIVACY, 9), (&TERMS, 7)] {
            let html = render(true, || document_view(document));
            assert_eq!(
                html.matches("vk-legal__pending").count(),
                blanks,
                "{}",
                document.path
            );
            assert_eq!(html.matches("<h1").count(), 1);
            assert!(!html.contains("Bạn có thể tự bỏ liên kết"));
        }
    }
}
