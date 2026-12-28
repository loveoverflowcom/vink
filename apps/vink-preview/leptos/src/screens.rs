//! Deterministic sample adapter. Only this consumer imports fixture data.
use leptos::prelude::*;
use vink_patterns::*;
use vink_ui::catalog::fixture;
use vink_ui::*;

const LITERARY_VERSE: &str = "Ngọn đèn chờ nước ròng
Gió đẩy bèo qua ngõ
Có tiếng ai trên sông

Tôi khép hờ cánh cửa
Để một vệt đèn thôi
Cho người về thấy ngõ.";

fn author(long: bool) -> Author {
    Author {
        image: Default::default(),
        name: if long {
            fixture::COMBINING
        } else {
            "[Mẫu] Nguyễn Thị Ánh Tuyết"
        }
        .into(),
        key: Some("screen-author".into()),
        profile: None,
        published_at: "2026-11-02T02:00:00Z".into(),
        neutral: false,
        is_moderator: long,
    }
}

fn discussion_sample(anchor: bool) -> DiscussionThreadFacts {
    let author = Author {
        image: Default::default(),
        name: "[Mẫu] Nguyễn Thị Ánh Tuyết".into(),
        key: None,
        profile: None,
        published_at: "2026-11-03T08:00:00Z".into(),
        neutral: false,
        is_moderator: true,
    };
    let comment = |id: &str, context| DiscussionComment {
        markdown: false,
        id: id.into(),
        author: author.clone(),
        body: fixture::READING.into(),
        status: None,
        context,
        can_reply: true,
        can_remove: false,
    };
    DiscussionThreadFacts {
        root_id: "sample-root".into(),
        root: (!anchor).then(|| comment("sample-root", None)),
        replies: vec![
            comment("sample-reply", Some(DiscussionContext::Root)),
            comment(
                "sample-context",
                Some(DiscussionContext::Reply {
                    name: "[Mẫu] Nguyễn Thị Ánh Tuyết".into(),
                    href: Some("#comment-sample-reply".into()),
                    profile: None,
                }),
            ),
            comment("sample-unavailable", Some(DiscussionContext::Unavailable)),
        ],
    }
}

pub fn specimen(id: &str, scenario: &str) -> Option<AnyView> {
    if !id.starts_with("screen.") && id != "composition.feedback" {
        return None;
    }
    let (id, scenario) = (id.to_string(), scenario.to_string());
    Some(view! { <ScreenRecipe id scenario /> }.into_any())
}

#[component]
fn ScreenRecipe(id: String, scenario: String) -> impl IntoView {
    let sample_body = match (id.as_str(), scenario.as_str()) {
        ("screen.editor", "long") => LITERARY_VERSE,
        _ => fixture::READING,
    };
    let input = RwSignal::new(sample_body.to_string());
    let search = RwSignal::new(String::new());
    let theme = RwSignal::new("system".to_string());
    let title = RwSignal::new(
        if scenario == "long" {
            fixture::LONG_TITLE
        } else {
            fixture::TITLE
        }
        .to_string(),
    );
    let message = RwSignal::new(String::new());
    let log = use_context::<super::EventLog>();
    let record = move |text: &str| {
        if let Some(log) = log {
            log.0.run(text.to_string());
        }
    };
    let retry = move |_| {
        message.set("Mẫu · Đã yêu cầu tải lại; không gọi dịch vụ.".into());
        record("screen → retry (sample)");
    };
    let submit = move |_| {
        message.set("Mẫu · Intent gửi nhận xét, chưa gửi hoặc lưu.".into());
        record("feedback → submit intent (sample)");
    };
    let blocked = match scenario.as_str() {
        "pending" => ActionState::pending("Mẫu · Đang chờ phản hồi"),
        "auth-required" => ActionState::disabled("Cần đăng nhập; mẫu không có dịch vụ xác thực."),
        "uncertain" => ActionState::disabled("Chưa rõ kết quả; cần đối chiếu trước khi gửi thêm."),
        _ => ActionState::Enabled,
    };
    let long = scenario == "long";
    let body = if scenario == "loading" {
        view! { <p role="status">"Đang tải…"</p><Skeleton shape=SkeletonShape::Card /> }.into_any()
    } else if matches!(
        scenario.as_str(),
        "empty" | "no-results" | "not-found" | "auth-required" | "forbidden"
    ) && id != "composition.feedback"
        && id != "screen.me"
    {
        let kind = match scenario.as_str() {
            "empty" => PanelKind::Empty(EmptyKind::FirstUse),
            "no-results" => PanelKind::Empty(EmptyKind::NoResults),
            "auth-required" => PanelKind::Error(ProblemKind::AuthRequired),
            "forbidden" => PanelKind::Error(ProblemKind::Forbidden),
            _ => PanelKind::Error(ProblemKind::NotFound),
        };
        view! { <StatePanel content=PanelContent { kind, title: format!("Mẫu · {scenario}"), message: "Không suy ra quyền, tài khoản hay dữ liệu từ trạng thái mẫu.".into(), actions: vec![], code: None } /> }.into_any()
    } else {
        let notice = match scenario.as_str() {
            "error" => Some((
                Tone::Error,
                "Chưa tải/lưu được. Chữ đang viết được giữ nguyên; hãy thử lại.",
            )),
            "conflict" => Some((
                Tone::Warning,
                "Phiên bản đã đổi. Giữ chữ trên trang để đối chiếu, chưa xác nhận lưu.",
            )),
            "uncertain" => Some((
                Tone::Warning,
                "Chưa rõ kết quả. Đối chiếu trước khi gửi thêm; không tự gửi lại.",
            )),
            "refresh" => Some((
                Tone::Info,
                "Đang tải lại. Nội dung đã tải vẫn còn trên trang.",
            )),
            _ => None,
        };
        let content = match id.as_str() {
            "screen.explore" => view! {
                <Heading level=HeadingLevel::H1>"Khám phá"</Heading>
                <Text>"Đọc một câu chuyện, góp một ý hay, rồi viết tiếp."</Text>
                <SearchField id="sample-public-search" label="Tìm trong danh sách mẫu" value=search on_input=move |e: TextInput| search.set(e.value) />
                <Text role=TypeRole::Caption tone=TextTone::Muted>"Mẫu · Chỉ tìm title/tác giả trong danh sách đã tải, tối đa 12 ở app."</Text>
                <div class="vkp-screen-grid flex flex-wrap gap-vk-6">
                    <div class="vk-public-row"><WorkCard title=title.get_untracked() author=author(long) href="#screen.reader/default" /></div>
                    <Surface tone=SurfaceTone::Primary padding=Space::S6 radius=Radius::Lg>
                        <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Một nơi bạn nhớ"</Heading>
                        <Link href="#screen.editor/dirty" variant=LinkVariant::Standalone>"Bắt đầu viết"</Link>
                    </Surface>
                </div>
                <ListEnd />
            }.into_any(),
            "screen.reader" => view! {
                <Link href="#screen.explore/default">"← Khám phá"</Link>
                <ReaderHeader title=title.get_untracked() author=Signal::stored(author(long)) />
                <Text role=TypeRole::Reading>{fixture::READING}</Text>
                {(scenario == "feedback").then(|| view! {
                    <FeedbackComposer id="reader-feedback" intent=FeedbackIntent::Impressions
                        value=input on_input=move |e: TextInput| input.set(e.value)
                        state=blocked.clone() on_submit=submit />
                })}
            }.into_any(),
            "screen.desk" => view! {
                <Heading level=HeadingLevel::H1>"Bàn viết"</Heading>
                <SearchField id="sample-draft-search" label="Tìm tác phẩm — mẫu" value=search on_input=move |e: TextInput| search.set(e.value) />
                <Text role=TypeRole::Caption>"Mẫu hàng tác phẩm · Không nối tìm kiếm/phân trang. Trên Web, chỉ tab Đã đăng có ô tìm theo tên."</Text>
                <ul class="vk-author-work-list grid gap-0 p-0 m-0 [list-style:none]">
                    <li class="vk-draft-row [min-inline-size:0]">
                        <AuthorWorkRow work=AuthorWorkSummary {
                            title: "[Dữ liệu mẫu] Bản đã đăng có bản sửa".into(),
                            untitled: false,
                            dates: AuthorWorkDates {
                                first_published_at: Some("2026-11-02T12:00:00Z".into()),
                                created_at: Some("2026-11-01T12:00:00Z".into()),
                                draft_saved_at: Some("2026-11-15T12:00:00Z".into()),
                            },
                            view_href: Some("#sample-reader".into()),
                            editor_href: Some("#sample-editor".into()),
                            status: vec![
                                AuthorWorkLabel::new("Đã đăng", "Đã đăng", IconName::Check, AuthorWorkLabelTone::Ok),
                            ],
                            public: Some(AuthorWorkPublic {
                                title: Some("[Dữ liệu mẫu] Bản đang công khai".into()),
                                tham: Some(0),
                                comments: Some(12),
                            }),
                            views: AuthorWorkViews::Counted {
                                count: 1234,
                                counted_since: Some("01/12/2026".into()),
                            },
                            excerpt: Some("[Dữ liệu mẫu] Sân ga cũ còn chiếc ghế đá\ntàu đi rồi gió vẫn chưa đi…".into()),
                            note: Some(AuthorWorkNote {
                                tone: AuthorWorkNoteTone::Waiting,
                                text: "Bản sửa đang chờ duyệt · đang đăng “[Dữ liệu mẫu] Bản đang công khai”".into(),
                                detail: Some("Người đọc vẫn thấy bản đang đăng"),
                                link: Some(AuthorWorkNoteLink {
                                    id: "sample-review-note-1".into(),
                                    href: "#sample-review".into(),
                                    label: "Xem kiểm duyệt",
                                }),
                            }),
                            review: AuthorWorkReview::Waiting,
                        } />
                    </li>
                    <li class="vk-draft-row [min-inline-size:0]">
                        <AuthorWorkRow
                            work=AuthorWorkSummary {
                                title: "[Dữ liệu mẫu] Chưa bắt đầu thống kê".into(),
                                untitled: false,
                                dates: AuthorWorkDates {
                                    first_published_at: Some("2026-11-14T12:00:00Z".into()),
                                    created_at: Some("2026-11-10T12:00:00Z".into()),
                                    draft_saved_at: Some("2026-11-14T12:00:00Z".into()),
                                },
                                view_href: Some("#sample-reader".into()),
                                editor_href: Some("#sample-editor".into()),
                                status: vec![
                                    AuthorWorkLabel::new("Đã đăng", "Đã đăng", IconName::Check, AuthorWorkLabelTone::Ok),
                                ],
                                public: Some(AuthorWorkPublic {
                                    title: None,
                                    tham: Some(0),
                                    comments: Some(0),
                                }),
                                views: AuthorWorkViews::NotStarted,
                                excerpt: Some("[Dữ liệu mẫu] Hàng có khiên kiểm duyệt khi không có dải báo.".into()),
                                note: None,
                                review: AuthorWorkReview::Quiet,
                            }
                            review_action=Box::new(|| view! {
                                <IconButton icon=IconName::VerifiedUserOutline label="Xem kiểm duyệt" on_press=move |_| {} />
                            }.into_any())
                        />
                    </li>
                    <li class="vk-draft-row [min-inline-size:0]">
                        <AuthorWorkRow work=AuthorWorkSummary {
                            title: "[Dữ liệu mẫu] Chưa đọc được lượt xem".into(),
                            untitled: false,
                            dates: AuthorWorkDates {
                                first_published_at: Some("2026-11-05T18:00:00Z".into()),
                                created_at: Some("2026-11-04T18:00:00Z".into()),
                                draft_saved_at: Some("2026-11-13T18:00:00Z".into()),
                            },
                            view_href: Some("#sample-reader".into()),
                            editor_href: Some("#sample-editor".into()),
                            status: vec![
                                AuthorWorkLabel::new("Đã đăng", "Đã đăng", IconName::Check, AuthorWorkLabelTone::Ok),
                            ],
                            public: Some(AuthorWorkPublic {
                                title: None,
                                tham: Some(12),
                                comments: Some(3),
                            }),
                            views: AuthorWorkViews::Unavailable,
                            excerpt: Some("[Dữ liệu mẫu] Số lượt xem tạm không khả dụng.".into()),
                            note: None,
                            review: AuthorWorkReview::Quiet,
                        } />
                    </li>
                    <li class="vk-draft-row [min-inline-size:0]">
                        <AuthorWorkRow draft=true work=AuthorWorkSummary {
                            title: "[Dữ liệu mẫu] Bản nháp đang viết".into(),
                            untitled: false,
                            dates: AuthorWorkDates {
                                first_published_at: None,
                                created_at: Some("2026-11-10T12:00:00Z".into()),
                                draft_saved_at: Some("2026-11-13T12:00:00Z".into()),
                            },
                            view_href: Some("#sample-reader".into()),
                            editor_href: Some("#sample-editor".into()),
                            status: vec![
                                AuthorWorkLabel::new("Chỉ mình tôi", "Chỉ mình tôi", IconName::Lock, AuthorWorkLabelTone::Quiet).private(),
                            ],
                            public: None,
                            views: AuthorWorkViews::NeverPublic,
                            excerpt: Some("[Dữ liệu mẫu] Bản nháp chỉ hiện thời gian, giữ Sửa ở mép trái.".into()),
                            note: None,
                            review: AuthorWorkReview::Quiet,
                        } />
                    </li>
                </ul>
            }.into_any(),
            "screen.editor" if scenario == "default" => view! { <super::writing_history::HistorySample /> }.into_any(),
            "screen.editor" => {
                let sample_state = match scenario.as_str() {
                    "dirty" => SaveSlotState::Unsaved,
                    "pending" => SaveSlotState::Saving,
                    "error" => SaveSlotState::Failed(SaveSlotProblem::Rejected),
                    "uncertain" => SaveSlotState::Failed(SaveSlotProblem::Uncertain),
                    "conflict" => SaveSlotState::Conflict,
                    _ => SaveSlotState::Saved,
                };
                let sample_label = match scenario.as_str() {
                    "dirty" => "Mẫu · Chưa lưu (chưa nối máy chủ)".to_string(),
                    "pending" => "Mẫu · Đang lưu… (chưa nối máy chủ)".to_string(),
                    "uncertain" => "Mẫu · Chưa xác nhận lưu.".to_string(),
                    "error" => "Mẫu · Chưa lưu được.".to_string(),
                    "conflict" => "Mẫu · Có bản mới hơn trên máy chủ.".to_string(),
                    _ => format!("Mẫu · {scenario} · Không kết nối lưu"),
                };
                let action_label = match scenario.as_str() {
                    "dirty" => Some("Lưu nháp"),
                    "pending" => Some("Đang lưu…"),
                    "error" | "uncertain" => Some("Thử lưu lại"),
                    "conflict" => Some("Xử lý xung đột"),
                    _ => None,
                };
                let action_variant = if matches!(scenario.as_str(), "error" | "uncertain" | "conflict") {
                    ButtonVariant::Tonal
                } else {
                    ButtonVariant::Filled
                };
                let save_action = action_label.map(|label| view! {
                    <Button variant=action_variant state=blocked.clone() on_press=move |_| {
                        record("editor → save intent (sample)");
                        message.set("Mẫu · Chỉ ghi intent, chưa lưu lên máy chủ.".into());
                    }>{label}</Button>
                });
                view! {
                    <Heading level=HeadingLevel::H1 role=TypeRole::Title>"Chỉnh sửa tác phẩm — mẫu chrome"</Heading>
                    <div class="flex flex-wrap items-center gap-y-vk-2 gap-x-vk-4 min-w-0">
                        <SaveSlot state=sample_state status=sample_label />
                        <div class="vk-save-slot__action">{save_action}</div>
                    </div>
                    <TextField id="sample-title" label="Tiêu đề" value=title max_length=200 on_input=move |e: TextInput| title.set(e.value) />
                    <TextArea id="sample-body" label="Nội dung — controlled specimen" value=input on_input=move |e: TextInput| input.set(e.value) />
                    <Text role=TypeRole::Caption>"Mẫu không có CodeMirror, backend hay native editor parity. Editor app được kiểm riêng."</Text>
                }
                .into_any()
            },
            "screen.me" => view! {
                <Heading level=HeadingLevel::H1>"Tôi"</Heading>
                <Avatar kind=AvatarKind::Account />
                <Text>"Chưa có thông tin tài khoản"</Text>
                <Text tone=TextTone::Muted>"Vink chưa mở đăng nhập."</Text>
                <RadioGroup id="sample-theme" legend="Giao diện" options=vec![ChoiceOption::new("light", "Sáng"), ChoiceOption::new("dark", "Tối"), ChoiceOption::new("system", "Hệ thống")]
                    value=Signal::derive(move || Some(theme.get())) on_change=move |v: String| theme.set(v) />
            }.into_any(),
            _ => view! {
                {scenario.starts_with("discussion-").then(|| view! {
                    <DiscussionThread facts=discussion_sample(scenario == "discussion-anchor")
                        on_reply=move |_: String| record("feedback → reply intent (sample)")
                        on_remove=move |_: String| record("feedback → remove intent (sample)") />
                })}
                <FeedbackComposer id="sample-feedback" intent=if scenario.starts_with("sharing") { FeedbackIntent::Sharing } else if scenario == "technique" { FeedbackIntent::Technique } else { FeedbackIntent::Impressions }
                    value=input on_input=move |e: TextInput| input.set(e.value) state=blocked
                    tonal=scenario.starts_with("discussion-")
                    comments_closed=scenario == "sharing-closed"
                    on_submit=submit />
            }.into_any(),
        };
        view! {
            {notice.map(|(tone, text)| view! { <InlineNotice tone message=text announce=Announce::Polite /> })}
            {content}
            {(scenario == "error").then(|| view! { <Button on_press=retry>"Thử lại"</Button> })}
        }.into_any()
    };
    let sample_note = if id == "screen.editor" && scenario == "default" {
        "Mẫu · Không lưu lên máy chủ"
    } else {
        "Mẫu · Dữ liệu cố định · Không kết nối dịch vụ"
    };
    view! {
        <section class="vkp-screen grid gap-vk-4 [min-inline-size:0] wrap-anywhere" data-screen=id data-scenario=scenario>
            <Text role=TypeRole::Caption tone=TextTone::Muted>{sample_note}</Text>
            {body}
            <p role="status" data-testid="sample-result">{move || message.get()}</p>
        </section>
    }
}
