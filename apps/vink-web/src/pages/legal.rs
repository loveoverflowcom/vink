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

use Block::{Facts, Paragraph};

const DRAFT_STATUS: &str = "Bản nháp · Chưa có hiệu lực";

static PRIVACY: Document = Document {
    path: PRIVACY_PATH,
    title: PRIVACY_TITLE,
    description: "Vink lưu dữ liệu nào, dùng để làm gì, chia sẻ với ai và xóa ra sao.",
    summary: [
        (IconName::Mail, "Email của bạn không hiện công khai."),
        (IconName::Key, "Đăng nhập bằng Google là lựa chọn của bạn."),
        (
            IconName::EditOutline,
            "Bản nháp chỉ hiển thị cho bạn. Bản gửi duyệt được lưu riêng.",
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
            title: "Phạm vi và liên hệ",
            blocks: &[
                Paragraph(
                    "Chính sách này giải thích cách Vink xử lý dữ liệu khi bạn đọc, viết và góp ý tại vink.forum. Bạn có thể đọc tác phẩm công khai mà không cần đăng nhập.",
                ),
                Paragraph(
                    "Để hỏi về dữ liệu cá nhân hoặc gửi yêu cầu, hãy liên hệ vink.forum@gmail.com. Đừng gửi mật khẩu hoặc mã xác nhận qua email.",
                ),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::DescriptionOutline),
            title: "Vink dùng dữ liệu nào và để làm gì",
            blocks: &[Facts(&[
                (
                    "Tài khoản",
                    "Vink dùng email và trạng thái xác minh để tạo và bảo vệ tài khoản, gửi mã xác nhận và thông báo thay đổi quan trọng. Nếu bạn đặt mật khẩu, Vink lưu bản băm để kiểm tra khi đăng nhập.",
                ),
                (
                    "Hồ sơ",
                    "Bút danh, địa chỉ trang tác giả, ảnh đại diện và lời giới thiệu giúp người đọc nhận ra bạn. Bạn có thể sửa hồ sơ và xem các lựa chọn hiển thị trong Cài đặt.",
                ),
                (
                    "Tác phẩm",
                    "Vink lưu bản nháp để bạn viết tiếp. Khi bạn xin đăng, Vink lưu riêng bản đã gửi để xét duyệt. Sửa bản nháp không thay đổi bản đang công khai. Người có quyền duyệt được xem bản gửi và thông tin cần thiết để xử lý.",
                ),
                (
                    "Cộng đồng",
                    "Vink lưu nhận xét, phản hồi, lượt tương tác và quan hệ theo dõi để hiển thị thảo luận, cập nhật danh sách bài và gửi thông báo. Khi bạn báo cáo nội dung, người có quyền xử lý được xem thông tin liên quan.",
                ),
                (
                    "Tủ sách",
                    "Vink lưu các bài bạn đã lưu và đọc gần đây để bạn có thể tìm lại. Chỉ bạn xem được hai danh sách này.",
                ),
                (
                    "Hỗ trợ",
                    "Khi bạn liên hệ, Vink dùng địa chỉ email và nội dung bạn gửi để xác minh, trả lời và xử lý yêu cầu.",
                ),
            ])],
        },
        Section {
            id: None,
            icon: Some(IconName::Devices),
            title: "Cookie và thông báo",
            blocks: &[
                Paragraph(
                    "Vink dùng cookie để duy trì phiên đăng nhập và bảo vệ quá trình xác thực. Bạn có thể chặn hoặc xóa cookie trong trình duyệt. Khi đó, bạn có thể cần đăng nhập lại hoặc không hoàn tất được bước xác thực.",
                ),
                Paragraph(
                    "Để tránh đếm trùng lượt xem, Vink dùng mã tài khoản khi bạn đăng nhập. Với khách, Vink dùng một mã ngẫu nhiên trong cookie trên trình duyệt. Mã này hết hạn sau 24 giờ.",
                ),
                Paragraph(
                    "Nếu bạn bật thông báo trên trình duyệt, Vink dùng thông tin đăng ký của trình duyệt để chuyển thông báo qua dịch vụ của trình duyệt đó. Bạn có thể tắt quyền này trong trình duyệt.",
                ),
            ],
        },
        Section {
            id: Some("google"),
            icon: Some(IconName::Key),
            title: "Khi bạn đăng nhập bằng Google",
            blocks: &[
                Paragraph(
                    "Phần này chỉ áp dụng khi bạn chọn “Tiếp tục với Google”. Bạn vẫn có thể đăng nhập bằng email và mã xác nhận.",
                ),
                Facts(&[
                    (
                        "Dữ liệu nhận được",
                        "Vink nhận địa chỉ email, trạng thái xác minh email, mã định danh tài khoản Google (sub) và tên miền tổ chức nếu có. Vink không yêu cầu quyền đọc thư, danh bạ, tên hay ảnh đại diện trên Google.",
                    ),
                    (
                        "Xác minh",
                        "Vink dùng email, trạng thái xác minh và tên miền để quyết định khi nào cần gửi thêm mã. Nếu email đã có tài khoản Vink, bạn phải nhập đúng mã gửi đến hộp thư đó trước khi liên kết lần đầu.",
                    ),
                    (
                        "Liên kết",
                        "Vink lưu mã định danh Google để nhận ra bạn ở lần đăng nhập sau. Đổi email trên Vink không làm mất liên kết. Vink không dùng dữ liệu Google để quảng cáo.",
                    ),
                    (
                        "Chia sẻ",
                        "Khi cần gửi mã, Vink chuyển email người nhận, tiêu đề và nội dung thư chứa mã cho Resend. Mã định danh Google không hiển thị trên hồ sơ công khai.",
                    ),
                    (
                        "Bỏ liên kết",
                        "Vink giữ liên kết cho đến khi bạn xóa tài khoản Vink hoặc liên kết được gỡ. Hiện chưa có nút tự gỡ trên Vink. Thu hồi quyền trong tài khoản Google không xóa dữ liệu đã lưu tại Vink. Bạn có thể liên hệ Vink để được hỗ trợ.",
                    ),
                ]),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::Devices),
            title: "Nơi lưu trữ và các dịch vụ hỗ trợ",
            blocks: &[
                Paragraph(
                    "Máy chủ chính và bản sao lưu trên cùng máy chủ được đặt tại Việt Nam. Vink không gửi nội dung của bạn cho bên ngoài để kiểm duyệt.",
                ),
                Facts(&[
                    (
                        "Cloudflare",
                        "Cloudflare chuyển tiếp và bảo vệ kết nối tới vink.forum. Dữ liệu đi qua dịch vụ này có thể gồm địa chỉ IP, thông tin trình duyệt, đường dẫn và nội dung yêu cầu.",
                    ),
                    (
                        "Resend",
                        "Resend xử lý địa chỉ người nhận và nội dung thư để chuyển email của Vink đến bạn.",
                    ),
                    (
                        "Google",
                        "Khi bạn chọn đăng nhập bằng Google, Google xử lý yêu cầu xác thực và trả kết quả cho Vink như mô tả ở trên.",
                    ),
                ]),
                Paragraph(
                    "Các dịch vụ hỗ trợ có thể xử lý dữ liệu bên ngoài Việt Nam. Nếu bạn gửi thư tới địa chỉ hỗ trợ của Vink, thư đi qua dịch vụ Gmail của Google.",
                ),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::History),
            title: "Vink lưu dữ liệu trong bao lâu",
            blocks: &[
                Paragraph(
                    "Vink lưu dữ liệu tài khoản và nội dung để bạn sử dụng dịch vụ cho đến khi bạn xóa chúng hoặc chúng được gỡ theo quy định của Vink. Một số dữ liệu có thời hạn riêng.",
                ),
                Facts(&[
                    (
                        "Mã xác nhận",
                        "Vink xóa mã trong thư sau khi xử lý xong và giữ bản ghi yêu cầu thêm 7 ngày kể từ lúc mã hết hạn.",
                    ),
                    (
                        "Phiên đăng nhập",
                        "Vink giữ bản ghi phiên trong 30 ngày sau khi phiên kết thúc. Bản ghi này không cho phép đăng nhập lại.",
                    ),
                    (
                        "Chống lạm dụng",
                        "Vink xóa bộ đếm theo mạng sau 1 ngày. Bộ đếm không lưu địa chỉ mạng gốc.",
                    ),
                    (
                        "Bản sao dự phòng",
                        "Mỗi bản sao được giữ tối đa 30 ngày kể từ khi tạo để khôi phục dịch vụ khi có sự cố. Dữ liệu đã xóa khỏi hệ thống chính có thể còn trong bản sao cho đến khi bản sao hết hạn.",
                    ),
                ]),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::PersonOutline),
            title: "Quyền và lựa chọn của bạn",
            blocks: &[
                Paragraph(
                    "Bạn có thể xem và sửa thông tin tài khoản, điều chỉnh quyền hiển thị hoặc chuyển tác phẩm về chế độ “Chỉ mình tôi”. Những gì bạn công khai có thể được người khác đọc, chia sẻ đường dẫn hoặc tìm thấy qua công cụ tìm kiếm.",
                ),
                Paragraph(
                    "Bạn có thể gửi yêu cầu xem, nhận bản sao, sửa hoặc xóa dữ liệu, rút lại sự đồng ý, hạn chế hoặc phản đối việc xử lý và khiếu nại qua vink.forum@gmail.com. Hãy nêu rõ yêu cầu và tài khoản liên quan. Vink có thể cần xác minh bạn là chủ tài khoản trước khi xử lý.",
                ),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::DeleteOutline),
            title: "Khi bạn xóa tài khoản",
            blocks: &[
                Paragraph(
                    "Trong Cài đặt, mở Quản lý tài khoản rồi chọn Xóa tài khoản. Khi chấp nhận yêu cầu, Vink kết thúc các phiên đăng nhập và xóa email, mật khẩu cùng liên kết Google. Vink gỡ tác phẩm và dọn dữ liệu thuộc diện xóa trên hệ thống chính trong 30 ngày kể từ khi chấp nhận yêu cầu.",
                ),
                Paragraph(
                    "Nhận xét công khai còn hợp lệ có thể tiếp tục hiển thị mà không gắn tên bạn. Địa chỉ trang tác giả cũ không được cấp lại. Vink giữ một số mã, lịch sử thao tác và bằng chứng kiểm duyệt có giới hạn để đối soát và tránh khôi phục nhầm dữ liệu đã xóa.",
                ),
                Paragraph(
                    "Khi gỡ liên kết Google, Vink giữ bản băm của mã định danh để chặn lượt đăng nhập bắt đầu trước khi gỡ. Nếu tài khoản Vink đã xóa, bản băm được dọn trong đợt định kỳ sau khi gỡ liên kết ít nhất một ngày. Nếu tài khoản còn hoạt động, Vink giữ bản băm để đối soát.",
                ),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::Schedule),
            title: "Hiệu lực và thay đổi",
            blocks: &[
                Paragraph(
                    "Chính sách này có hiệu lực từ ngày Vink công bố bản chính thức. Ngày đó được ghi ở đầu trang.",
                ),
                Paragraph(
                    "Khi có thay đổi lớn, Vink sẽ thông báo trên Vink hoặc qua email ít nhất 7 ngày trước khi thay đổi có hiệu lực. Thông báo sẽ nêu nội dung thay đổi và ngày áp dụng.",
                ),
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
        (
            IconName::EditOutline,
            "Bạn giữ quyền tác giả đối với tác phẩm của mình.",
        ),
        (
            IconName::PersonOutline,
            "Bạn cần đủ 16 tuổi để tạo tài khoản thành viên.",
        ),
        (
            IconName::VerifiedUserOutline,
            "Bài của tài khoản Bot luôn có người duyệt trước khi đăng.",
        ),
        (
            IconName::Logout,
            "Bạn có thể ngừng dùng Vink và xóa tài khoản.",
        ),
    ],
    sections: &[
        Section {
            id: None,
            icon: None,
            title: "Về Vink",
            blocks: &[
                Paragraph(
                    "Vink là nơi viết, đọc và góp ý cho thơ, tản văn và truyện ngắn tại vink.forum. Bạn có thể đọc bài công khai mà không cần tài khoản hoặc khai tuổi.",
                ),
                Paragraph(
                    "Nếu cần hỗ trợ hoặc muốn báo vấn đề về tài khoản, nội dung hay quyền tác giả, hãy liên hệ vink.forum@gmail.com. Cách Vink xử lý dữ liệu cá nhân được trình bày trong Chính sách quyền riêng tư.",
                ),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::PersonOutline),
            title: "Tài khoản của bạn",
            blocks: &[
                Paragraph(
                    "Để tạo tài khoản thành viên, bạn phải tự xác nhận mình đã đủ 16 tuổi, kể cả khi đăng ký bằng Google. Bạn không cần cung cấp ngày sinh. Nếu biết người dùng chưa đủ 16 tuổi, Vink sẽ khóa tài khoản và xử lý dữ liệu theo quy trình xóa tài khoản.",
                ),
                Paragraph(
                    "Hãy bảo vệ hộp thư, mật khẩu và mã xác nhận của bạn. Nếu nghi ngờ người khác truy cập tài khoản, hãy báo ngay cho Vink.",
                ),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::EditOutline),
            title: "Quyền đối với tác phẩm",
            blocks: &[
                Paragraph(
                    "Bạn giữ quyền tác giả đối với tác phẩm mình viết. Bạn chịu trách nhiệm về nội dung mình đăng và chỉ được đăng nội dung do mình tạo ra hoặc có quyền sử dụng.",
                ),
                Paragraph(
                    "Bạn cho phép Vink lưu trữ, định dạng, hiển thị và phân phối tác phẩm trong phạm vi cần thiết để vận hành Vink, theo lựa chọn hiển thị của bạn. Ví dụ, Vink lưu bản nháp để bạn viết tiếp, chuyển bản bạn gửi đến người duyệt và hiển thị bài được duyệt cho độc giả khi bạn chọn công khai.",
                ),
                Paragraph(
                    "Vink phải được bạn đồng ý riêng trước khi chuyển thể tác phẩm thành âm thanh, xuất bản thương mại, dùng tác phẩm để huấn luyện AI hoặc cấp phép sử dụng tác phẩm cho bên khác. Việc đăng bài công khai không cấp các quyền này.",
                ),
                Paragraph(
                    "Khi bạn chuyển bài về “Chỉ mình tôi”, Vink ngừng hiển thị nội dung bài cho công chúng. Việc này không thể thu hồi các bản sao mà người khác đã lưu trước đó.",
                ),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::ChatBubbleOutline),
            title: "Quy tắc cộng đồng",
            blocks: &[
                Paragraph(
                    "Vink tôn trọng tự do sáng tác và những ý kiến khác nhau. Hãy góp ý thiện chí về tác phẩm, kể cả khi bạn không đồng tình với tác giả. Không công kích người viết.",
                ),
                Paragraph(
                    "Không đạo văn, xâm phạm quyền riêng tư, quấy rối, kích động thù hận, lừa đảo, gửi nội dung rác hoặc đăng nội dung vi phạm pháp luật. Các quy tắc này áp dụng cho cả bài viết, hồ sơ, nhận xét và phản hồi.",
                ),
                Paragraph(
                    "Tác giả là thành viên có thể tắt nhận xét dưới bài của mình. Quyền tác giả không cho phép sửa hay xóa nhận xét của người khác.",
                ),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::VerifiedUserOutline),
            title: "Kiểm duyệt và báo cáo",
            blocks: &[
                Paragraph(
                    "Khi bạn xin đăng công khai, Vink xét duyệt bản bạn gửi. Bạn có thể xem kết quả trong Bàn viết. Nếu không đồng ý, bạn có thể gửi phản đối khi lựa chọn này có sẵn trong kết quả duyệt.",
                ),
                Paragraph(
                    "Bạn có thể báo cáo nội dung ngay trên Vink hoặc gửi đường dẫn và lý do đến email hỗ trợ. Nếu báo vi phạm quyền tác giả, hãy nêu tác phẩm gốc và căn cứ cho thấy bạn có quyền yêu cầu xử lý.",
                ),
                Paragraph(
                    "Vink có thể từ chối đăng, ẩn hoặc gỡ nội dung vi phạm, hoặc tạm khóa tài khoản vi phạm tùy trường hợp.",
                ),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::PersonOutline),
            title: "Tài khoản tự động",
            blocks: &[Paragraph(
                "Vink có thể sử dụng tài khoản tự động để đăng tải nội dung. Các tài khoản này được gắn nhãn Bot và mọi tác phẩm đều được con người duyệt trước khi công khai.",
            )],
        },
        Section {
            id: None,
            icon: Some(IconName::Logout),
            title: "Ngừng sử dụng",
            blocks: &[
                Paragraph(
                    "Bạn có thể ngừng sử dụng Vink bất cứ lúc nào. Để xóa tài khoản, mở Cài đặt, chọn Quản lý tài khoản rồi chọn Xóa tài khoản.",
                ),
                Paragraph(
                    "Vink gỡ tác phẩm của bạn khi xử lý yêu cầu xóa tài khoản. Nhận xét công khai còn hợp lệ có thể vẫn hiển thị mà không gắn tên bạn. Chính sách quyền riêng tư giải thích thời hạn lưu và những dữ liệu còn được giữ.",
                ),
            ],
        },
        Section {
            id: None,
            icon: Some(IconName::DescriptionOutline),
            title: "Luật áp dụng và giải quyết tranh chấp",
            blocks: &[Paragraph(
                "Điều khoản này được điều chỉnh bởi pháp luật Việt Nam. Nếu có tranh chấp, Vink và bạn ưu tiên giải quyết bằng thương lượng. Nếu không giải quyết được, mỗi bên có thể yêu cầu cơ quan có thẩm quyền giải quyết theo quy định pháp luật.",
            )],
        },
        Section {
            id: None,
            icon: Some(IconName::Schedule),
            title: "Hiệu lực và thay đổi",
            blocks: &[
                Paragraph(
                    "Điều khoản này có hiệu lực từ ngày Vink công bố bản chính thức. Ngày đó được ghi ở đầu trang.",
                ),
                Paragraph(
                    "Khi có thay đổi lớn, Vink sẽ thông báo trên Vink hoặc qua email ít nhất 7 ngày trước khi thay đổi có hiệu lực. Thông báo sẽ nêu nội dung thay đổi và ngày áp dụng.",
                ),
            ],
        },
    ],
    next: (IconName::VerifiedUserOutline, PRIVACY_TITLE, PRIVACY_PATH),
};

fn block(value: &'static Block) -> AnyView {
    match value {
        Paragraph(text) => view! { <p class="vk-legal__text">{*text}</p> }.into_any(),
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

const LINKS: [(&str, &str); 2] = [(TERMS_TITLE, TERMS_PATH), (PRIVACY_TITLE, PRIVACY_PATH)];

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
                    {LINKS.map(|(label, href)| view! {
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
                {LINKS.map(|(label, href)| view! { <a href=href>{label}</a> }).collect_view()}
            </nav>
        }
    })
}

/// The same two links as a group of Cài đặt. The opt-out also removes the heading.
#[component]
pub(crate) fn AboutSettings() -> impl IntoView {
    legal_pages_open().then(|| view! {
        <section id="settings-about" class="min-w-0" aria-labelledby="settings-about-title">
            <h2 id="settings-about-title" class="vk-ui-visually-hidden">"Về Vink"</h2>
            <div class="vk-account-settings__list">
                {LINKS.map(|(label, href)| view! {
                    <Link attr:class="vk-account-setting-row vk-account-setting-link"
                        variant=LinkVariant::Standalone leading=IconName::DescriptionOutline href=href>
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
            for (_, href) in LINKS {
                assert_eq!(html.contains(&format!("href=\"{href}\"")), open, "{href}");
            }
        }
    }

    #[test]
    fn public_drafts_identify_their_status_and_support_address() {
        for document in [&PRIVACY, &TERMS] {
            let html = render(true, || document_view(document));
            assert_eq!(html.matches("<h1").count(), 1);
            assert!(html.contains("Bản nháp · Chưa có hiệu lực"));
            assert!(html.contains("vink.forum@gmail.com"));
            assert!(html.contains("ít nhất 7 ngày"));
            assert!(!html.contains("đang chờ xác nhận"));
            assert!(!html.contains("Có hiệu lực từ"));
            assert!(!html.contains("Bạn có thể tự bỏ liên kết"));
        }
    }

    // Keep the complete public copy in sync with the exact text submitted for signoff.
    #[test]
    fn public_copy_matches_the_decision_texts() {
        use std::fmt::Write;
        for (document, proposal) in [
            (
                &PRIVACY,
                include_str!(
                    "../../../../docs/decisions/proposals/account/VDR-PRIVACY-POLICY.r1.toml"
                ),
            ),
            (
                &TERMS,
                include_str!(
                    "../../../../docs/decisions/proposals/account/VDR-TERMS-OF-USE.r1.toml"
                ),
            ),
        ] {
            let mut text = format!("# {}\n\n## Tóm tắt\n\n", document.title);
            for (_, item) in document.summary {
                writeln!(text, "- {item}").unwrap();
            }
            for section in document.sections {
                writeln!(text, "\n## {}", section.title).unwrap();
                for block in section.blocks {
                    text.push('\n');
                    match block {
                        Paragraph(body) => writeln!(text, "{body}").unwrap(),
                        Facts(rows) => {
                            for (term, detail) in *rows {
                                writeln!(text, "- **{term}** — {detail}").unwrap();
                            }
                        }
                    }
                }
            }
            let expected = proposal
                .split_once("resolution = \"\"\"\n")
                .unwrap()
                .1
                .split_once("\"\"\"")
                .unwrap()
                .0;
            assert_eq!(text, expected, "{}", document.path);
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
