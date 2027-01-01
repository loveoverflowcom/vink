//! UIS-02 specimens: every component through the public `vink_ui` API, with real states and
//! events written to the preview's event log. Names, works and local images are [Mẫu].

use leptos::prelude::*;
use vink_ui::catalog::fixture;
use vink_ui::identity_vectors::{BROKEN_WEBP_BASE64, PEOPLE, SAMPLE_WEBP_BASE64};
use vink_ui::{
    ActionState, ActionSurface, Align, AspectRatio, AuthorByline, Avatar, AvatarGroup, AvatarKind,
    AvatarSize, Button, ButtonKind, ButtonVariant, Checkbox, ChoiceOption, CompactStepper,
    Container, Direction, Divider, FieldMode, FieldVariant, FilterChip, FormSummary, Grid, GridMin,
    Heading, HeadingLevel, HiddenField, Icon, IconButton, IconName, IconSize, ImageFrame,
    ImageState, Link, LinkButton, LinkTarget, LinkVariant, Measure, Menu, MenuItem, OtpField,
    Person, RadioGroup, RadioVariant, Radius, SearchBar, SearchField, SearchVariant, Select,
    SelectVariant, Space, Stack, Surface, SurfaceTone, Switch, TabItem, Tabs, Text, TextArea,
    TextField, TextInput, TextKind, TextTag, TextTone, ThemePreference, ThemeScope, TypeRole,
};

/// The preview's event log; absent when a specimen is rendered in a unit test.
#[derive(Clone, Copy)]
pub struct EventLog(pub Callback<String>);

pub(crate) fn log(message: impl Into<String>) {
    if let Some(EventLog(record)) = use_context::<EventLog>() {
        record.run(message.into());
    }
}

fn sample_webp() -> String {
    format!("data:image/webp;base64,{SAMPLE_WEBP_BASE64}")
}

fn broken_webp() -> String {
    format!("data:image/webp;base64,{BROKEN_WEBP_BASE64}")
}

fn person(index: usize) -> (Option<&'static str>, Option<&'static str>) {
    PEOPLE[index]
}

fn note(text: &'static str) -> impl IntoView {
    view! { <p class="vkp-note">{text}</p> }
}

/// The specimen body for a UIS-02 catalog entry, or `None` for an unknown ID.
pub fn specimen(id: &str, scenario: &str) -> Option<AnyView> {
    Some(match id {
        "text.text" => text_text(scenario == "long-label"),
        "text.heading" => text_heading(),
        "layout.surface" => layout_surface(scenario == "nested-theme"),
        "layout.container" => layout_container(),
        "layout.stack" => layout_stack(scenario == "long-label"),
        "layout.grid" => layout_grid(),
        "layout.divider" => layout_divider(),
        "action.button" => action_button(scenario),
        "action.icon-button" => action_icon_button(scenario),
        "action.link" => action_link(scenario == "long-label"),
        "action.link-button" => action_link_button(scenario),
        "action.menu" if scenario == "filter" => action_menu_filter(),
        "action.menu" => action_menu(scenario == "options"),
        "action.tabs" => action_tabs(scenario == "counts"),
        "action.filter-chip" => action_filter_chip(scenario),
        "field.text-field" => field_text(scenario),
        "field.verification-code" => verification_code(scenario),
        "field.text-area" => field_area(scenario),
        "field.search-field" => field_search(scenario),
        "field.checkbox" => field_checkbox(scenario),
        "field.radio" => field_radio(scenario),
        "field.switch" => field_switch(scenario == "disabled"),
        "field.select" => field_select(scenario),
        "field.form" => field_form(scenario == "invalid"),
        "identity.icon" => identity_icon(),
        "identity.avatar" => identity_avatar(scenario),
        "identity.avatar-group" => identity_group(scenario == "absent-identity"),
        "identity.bot-badge" => {
            let name = if scenario == "long-label" {
                "Người Kể Chuyện Đêm Khuya Ở Những Thị Trấn Miền Thượng"
            } else {
                "Gợi Chuyện"
            };
            view! {
                <Stack gap=Space::S6>
                    <AuthorByline name is_bot=true href="#screen.reader/default"
                        handle=Some("goi-chuyen-7k2m".into()) meta=vec![fixture::CAPTION.into()] />
                    <div class="flex flex-wrap items-center gap-vk-2 wrap-anywhere">
                        <strong>{name}</strong><vink_ui::BotBadge profile=true />
                    </div>
                </Stack>
            }
            .into_any()
        }
        "identity.author-byline" => identity_byline(scenario == "long-label"),
        "identity.image-frame" => identity_frame(scenario == "image-error"),
        "composition.nested" => composition(scenario == "narrow"),
        other => {
            return crate::states::specimen(other, scenario)
                .or_else(|| crate::navigation::specimen(other, scenario));
        }
    })
}

fn text_text(long: bool) -> AnyView {
    if long {
        return view! {
            <Stack gap=Space::S4>
                <Text role=TypeRole::Title>{fixture::LONG_TITLE}</Text>
                <Text role=TypeRole::Body>{fixture::COMBINING}</Text>
                <Text role=TypeRole::Reading>{fixture::READING}</Text>
            </Stack>
        }
        .into_any();
    }
    view! {
        <Stack gap=Space::S3>
            {TypeRole::ALL
                .into_iter()
                .map(|role| view! {
                    <div class="vkp-row" data-role=role.id()>
                        <code>{role.text_role().token}</code>
                        <Text role=role>{match role {
                            TypeRole::Reading => fixture::READING,
                            TypeRole::Code => fixture::CODE,
                            TypeRole::Display => fixture::DISPLAY,
                            TypeRole::Title => fixture::TITLE,
                            TypeRole::Label => fixture::LABEL,
                            TypeRole::Caption => fixture::CAPTION,
                            _ => fixture::BODY,
                        }}</Text>
                    </div>
                })
                .collect_view()}
            <Divider decorative=true />
            <Stack direction=Direction::Row gap=Space::S4 wrap=true>
                {[TextTone::Default, TextTone::Muted, TextTone::Primary, TextTone::Error, TextTone::Warning]
                    .into_iter()
                    .map(|tone| view! { <Text tone=tone tag=TextTag::Span>{format!("Tông {}", tone.id())}</Text> })
                    .collect_view()}
            </Stack>
        </Stack>
    }
    .into_any()
}

fn text_heading() -> AnyView {
    view! {
        {note("Cấp tiêu đề (h1–h4) quyết định dàn ý; vai trò chữ chỉ đổi hình thức.")}
        <Stack gap=Space::S3>
            <Heading level=HeadingLevel::H2 role=TypeRole::Headline>"h2 · headline — Những trang viết đầu tiên"</Heading>
            <Heading level=HeadingLevel::H3>"h3 · title (mặc định) — Ghi chép từ phố Hàng Đường"</Heading>
            <Heading level=HeadingLevel::H4>"h4 · label (mặc định) — Khổ thơ chưa có tên"</Heading>
            <Heading level=HeadingLevel::H5 role=TypeRole::Caption tone=TextTone::Muted>"h5 · caption — Cập nhật 09:00"</Heading>
        </Stack>
    }
    .into_any()
}

fn tones() -> impl IntoView {
    view! {
        <Grid min=GridMin::Small gap=Space::S3>
            {[SurfaceTone::Base, SurfaceTone::Low, SurfaceTone::Container, SurfaceTone::High, SurfaceTone::Highest, SurfaceTone::Primary]
                .into_iter()
                .map(|tone| view! {
                    <Surface tone=tone radius=Radius::Lg padding=Space::S4>
                        <Text role=TypeRole::Label>{format!("Surface {}", tone.id())}</Text>
                        <Text role=TypeRole::Caption>"Chữ trên nền"</Text>
                    </Surface>
                })
                .collect_view()}
        </Grid>
    }
}

fn layout_surface(nested: bool) -> AnyView {
    if !nested {
        return tones().into_any();
    }
    view! {
        <ThemeScope theme=Some(ThemePreference::Dark) label="Scope Tối">
            <div class="vkp-nested__pane" data-nested="dark">
                <Text role=TypeRole::Label>"Tối (tường minh)"</Text>
                {tones()}
                <ThemeScope theme=Some(ThemePreference::Light) label="Scope Sáng">
                    <div class="vkp-nested__pane" data-nested="light">
                        <Text role=TypeRole::Label>"Sáng bên trong Tối"</Text>
                        {tones()}
                    </div>
                </ThemeScope>
            </div>
        </ThemeScope>
    }
    .into_any()
}

fn layout_container() -> AnyView {
    view! {
        <Stack gap=Space::S4>
            {[Measure::Reading, Measure::Wide, Measure::Full]
                .into_iter()
                .map(|measure| view! {
                    <div class="vkp-outline" data-measure=measure.id()>
                        <Container measure=measure>
                            <Surface tone=SurfaceTone::Container padding=Space::S3>
                                <Text role=TypeRole::Caption>{format!("Container {}", measure.id())}</Text>
                                <Text>{fixture::BODY}</Text>
                            </Surface>
                        </Container>
                    </div>
                })
                .collect_view()}
        </Stack>
    }
    .into_any()
}

fn layout_stack(long: bool) -> AnyView {
    let labels: &[&str] = if long {
        &[
            "Truyện ngắn về mùa thu Hà Nội",
            "Tùy bút",
            "Thơ lục bát có dấu tổ hợp",
            "Phê bình văn học đương đại",
            "Ký",
        ]
    } else {
        &["Thơ", "Văn xuôi", "Tùy bút"]
    };
    view! {
        <Stack gap=Space::Density>
            <Text role=TypeRole::Label>"Stack dọc · khoảng density.stack-gap"</Text>
            <Stack direction=Direction::Row gap=Space::S2 align=Align::Center wrap=true>
                {labels
                    .iter()
                    .map(|label| view! { <Surface tone=SurfaceTone::High radius=Radius::Sm padding=Space::S2><Text tag=TextTag::Span>{*label}</Text></Surface> })
                    .collect_view()}
            </Stack>
            <Stack direction=Direction::Row gap=Space::S3 wrap=true>
                <Button variant=ButtonVariant::Tonal on_press=|_| log("action.button → Hủy")>"Hủy"</Button>
                <Button on_press=|_| log("action.button → Lưu bản nháp")>{fixture::LABEL}</Button>
            </Stack>
        </Stack>
    }
    .into_any()
}

fn layout_grid() -> AnyView {
    view! {
        <Stack gap=Space::S6>
            <Text role=TypeRole::Label>"GridMin::Small (10rem)"</Text>
            <Grid min=GridMin::Small gap=Space::S3>
                {(1..=6).map(|n| view! { <Surface tone=SurfaceTone::Container radius=Radius::Md padding=Space::S3><Text>{format!("Ô {n}")}</Text></Surface> }).collect_view()}
            </Grid>
            <Text role=TypeRole::Label>"GridMin::Medium (15rem)"</Text>
            <Grid gap=Space::S4>
                {[fixture::TITLE, fixture::HEADLINE, fixture::LONG_TITLE]
                    .into_iter()
                    .map(|title| view! { <Surface tone=SurfaceTone::Low radius=Radius::Lg padding=Space::S4><Text role=TypeRole::Title>{title}</Text></Surface> })
                    .collect_view()}
            </Grid>
        </Stack>
    }
    .into_any()
}

fn layout_divider() -> AnyView {
    view! {
        <Stack gap=Space::S3>
            <Text>"Phần một: bản nháp."</Text>
            <Divider />
            <Text>"Phần hai: bản đã gửi. Divider có nghĩa là <hr>."</Text>
            <Divider decorative=true />
            <Text tone=TextTone::Muted>"Divider trang trí bị ẩn khỏi công nghệ hỗ trợ."</Text>
        </Stack>
    }
    .into_any()
}

fn action_button(scenario: &str) -> AnyView {
    let presses = RwSignal::new(0u32);
    let press = move |what: &'static str| {
        move |_| {
            presses.update(|n| *n += 1);
            log(format!(
                "action.button → {what} (lần {})",
                presses.get_untracked()
            ));
        }
    };
    let counter = move || {
        view! { <p class="vkp-note" data-testid="press-count">{move || format!("Đã nhận {} lần kích hoạt", presses.get())}</p> }
    };
    match scenario {
        "disabled" => view! {
            {counter()}
            <Stack direction=Direction::Row gap=Space::S4 wrap=true align=Align::Start>
                {ButtonVariant::ALL
                    .into_iter()
                    .map(|variant| {
                        let id = format!("disabled-{}", variant.id());
                        view! {
                            <Button
                                id=id
                                variant=variant
                                state=ActionState::disabled("Chưa có thay đổi để lưu")
                                on_press=press("disabled")
                            >
                                {format!("Lưu ({})", variant.id())}
                            </Button>
                        }
                    })
                    .collect_view()}
            </Stack>
        }
        .into_any(),
        "pending" => {
            let state = RwSignal::new(ActionState::Enabled);
            view! {
                {counter()}
                <Stack direction=Direction::Row gap=Space::S4 wrap=true align=Align::Start>
                    <Button
                        id="pending-save"
                        state=state
                        on_press=move |_| {
                            presses.update(|n| *n += 1);
                            state.set(ActionState::pending("Đang lưu… (chờ xác nhận)"));
                            log(format!("action.button → Lưu (lần {}) → pending", presses.get_untracked()));
                        }
                    >
                        "Lưu bản nháp"
                    </Button>
                    <Button
                        variant=ButtonVariant::Text
                        on_press=move |_| {
                            state.set(ActionState::Enabled);
                            log("action.button → hoàn tất (caller trả Enabled)");
                        }
                    >
                        "Mô phỏng hoàn tất"
                    </Button>
                </Stack>
            }
            .into_any()
        }
        "long-label" => view! {
            {counter()}
            <Stack gap=Space::S3 align=Align::Start>
                <Button leading=IconName::Add on_press=press("long")>
                    "Tạo bản nháp mới cho tập truyện ngắn về những con phố cũ của Hà Nội"
                </Button>
                <Button variant=ButtonVariant::Outlined on_press=press("long")>"Xem trước bài viết"</Button>
            </Stack>
        }
        .into_any(),
        _ => view! {
            {counter()}
            <Stack direction=Direction::Row gap=Space::S3 wrap=true align=Align::Center>
                <span data-testid="press-once">
                    <Button on_press=press("Filled")>"Lưu bản nháp"</Button>
                </span>
                <Button variant=ButtonVariant::Tonal leading=IconName::Visibility on_press=press("Tonal")>"Xem trước"</Button>
                <Button variant=ButtonVariant::Outlined on_press=press("Outlined")>"Tải .txt"</Button>
                <Button variant=ButtonVariant::Text on_press=press("Text")>"Hủy"</Button>
                <Button variant=ButtonVariant::DangerText on_press=press("DangerText")>"Rời mà không lưu…"</Button>
                <Button variant=ButtonVariant::Danger on_press=press("Danger")>"Xóa bản nháp"</Button>
            </Stack>
            <form
                class="vkp-form-probe"
                data-testid="form-probe"
                on:submit=move |ev| {
                    ev.prevent_default();
                    log("form → submit");
                }
            >
                <Text role=TypeRole::Caption tone=TextTone::Muted>
                    "Trong form: Button mặc định không gửi form; chỉ ButtonKind::Submit gửi."
                </Text>
                <Stack direction=Direction::Row gap=Space::S3 wrap=true>
                    <span data-testid="in-form-button">
                        <Button variant=ButtonVariant::Tonal on_press=press("trong form")>"Không gửi"</Button>
                    </span>
                    <Button kind=ButtonKind::Submit>"Gửi (Submit)"</Button>
                </Stack>
            </form>
        }
        .into_any(),
    }
}

fn action_icon_button(scenario: &str) -> AnyView {
    match scenario {
        "surfaces" => {
            let state = RwSignal::new(ActionState::Enabled);
            let presses = RwSignal::new(0_u32);
            view! {
                <Stack gap=Space::S3>
                    <Text role=TypeRole::Caption>"Mẫu · Standard / Tonal / Off / On / Disabled / Pending"</Text>
                    <Stack direction=Direction::Row gap=Space::S3 wrap=true align=Align::Start>
                        <IconButton id="surface-standard" icon=IconName::Edit label="Sửa tiêu đề (Standard)" />
                        <vink_ui::TooltipIconButton id="surface-tonal" icon=IconName::Edit label="Sửa tiêu đề (Tonal)" surface=ActionSurface::Tonal state=state
                            on_press=move |_| { presses.update(|n| *n += 1); state.set(ActionState::pending("Đang xử lý…")); } />
                        <IconButton id="surface-off" icon=IconName::Visibility label="Xem trước (tắt)" surface=ActionSurface::Tonal pressed=false />
                        <IconButton id="surface-on" icon=IconName::Visibility label="Xem trước (bật)" surface=ActionSurface::Tonal pressed=true />
                        <IconButton id="surface-disabled" icon=IconName::Edit label="Sửa tiêu đề (không khả dụng)" surface=ActionSurface::Tonal state=ActionState::disabled("Mẫu · Chưa có quyền sửa.") on_press=move |_| presses.update(|n| *n += 1) />
                        <IconButton id="surface-pending" icon=IconName::Refresh label="Tải lại" surface=ActionSurface::Tonal state=ActionState::pending("Đang tải…") on_press=move |_| presses.update(|n| *n += 1) />
                    </Stack>
                    <Text tag=TextTag::Span>{move || format!("Mẫu · Số lệnh: {}", presses.get())}</Text>
                </Stack>
            }.into_any()
        }

        "disabled" => view! {
            <Stack direction=Direction::Row gap=Space::S4 wrap=true align=Align::Start>
                <IconButton id="icon-disabled" icon=IconName::Edit label="Sửa tiêu đề" state=ActionState::disabled("Bản đã gửi không sửa được") on_press=|_| log("icon-button → Sửa (không được gọi)") />
            </Stack>
        }
        .into_any(),
        "selected" => {
            let on = RwSignal::new(true);
            view! {
                <Stack direction=Direction::Row gap=Space::S3 align=Align::Center>
                    <IconButton
                        icon=IconName::Visibility
                        label="Xem trước"
                        pressed=on
                        on_press=move |_| {
                            on.update(|v| *v = !*v);
                            log(format!("icon-button → Xem trước = {}", on.get_untracked()));
                        }
                    />
                    <Text tag=TextTag::Span>{move || if on.get() { "Xem trước: bật" } else { "Xem trước: tắt" }}</Text>
                </Stack>
            }
            .into_any()
        }
        _ => view! {
            <Stack direction=Direction::Row gap=Space::S2 align=Align::Center>
                <vink_ui::TooltipIconButton id="tooltip-back" icon=IconName::ArrowBack label="Quay lại" on_press=|_| log("icon-button → Quay lại") />
                <IconButton icon=IconName::Edit label="Sửa tiêu đề" on_press=|_| log("icon-button → Sửa tiêu đề") />
                <IconButton icon=IconName::Add label="Tạo bản nháp" on_press=|_| log("icon-button → Tạo bản nháp") />
                <IconButton icon=IconName::Close label="Đóng" on_press=|_| log("icon-button → Đóng") />
                <vink_ui::SupportingDetails id="support-details" summary="Thông tin thêm">
                    <p>"Mẫu · Chi tiết tùy chọn, mở được bằng bàn phím hoặc chạm."</p>
                </vink_ui::SupportingDetails>
            </Stack>
        }
        .into_any(),
    }
}

fn action_link(long: bool) -> AnyView {
    if long {
        return view! {
            <Container measure=Measure::Reading>
                <p class="vk-ui-text vk-ui-type-body">
                    "Đọc tiếp "
                    <Link href="/tac-pham/mau-1">"Một tiêu đề rất dài để kiểm tra việc xuống dòng của đường link tiếng Việt có dấu ở màn hình hẹp"</Link>
                    " rồi quay lại."
                </p>
            </Container>
        }
        .into_any();
    }
    view! {
        <Stack gap=Space::S3>
            <p class="vk-ui-text vk-ui-type-body">
                "Link trong đoạn: đọc "
                <Link href="/tac-pham/mau-1">"Ghi chép từ phố Hàng Đường"</Link>
                " trên Khám phá."
            </p>
            <vink_ui::BackLink href="/" label="Danh mục" />
            <Link href="/ban-viet" variant=LinkVariant::Standalone>"Về Bàn viết"</Link>
            <Link href="https://github.com/google/material-design-icons" target=LinkTarget::NewTab variant=LinkVariant::Standalone>
                "Nguồn icon (Apache-2.0)"
            </Link>
            <span data-testid="refused-link">
                <Link href="javascript:alert(1)">"URL bị từ chối hiển thị như chữ"</Link>
            </span>
        </Stack>
    }
    .into_any()
}

fn action_link_button(scenario: &str) -> AnyView {
    match scenario {
        "icons" => view! {
            <Stack direction=Direction::Row gap=Space::S3 wrap=true>
                <LinkButton href="/tac-gia" variant=ButtonVariant::Tonal leading=IconName::Search>"Tìm tác giả"</LinkButton>
                <LinkButton href="/" variant=ButtonVariant::Tonal leading=IconName::Explore leading_size=IconSize::Medium>"Về Khám phá"</LinkButton>
                <LinkButton href="/privacy" variant=ButtonVariant::Text trailing=IconName::ArrowForward>"Quyền riêng tư"</LinkButton>
                <LinkButton href="https://github.com/google/material-design-icons" target=LinkTarget::NewTab
                    variant=ButtonVariant::Outlined>"Nguồn icon"</LinkButton>
            </Stack>
        }
        .into_any(),
        "long-label" => view! {
            <Container measure=Measure::Reading>
                <LinkButton href="/tac-pham/mau-1" variant=ButtonVariant::Tonal leading=IconName::LibraryBooks>
                    "Một nhãn rất dài để kiểm tra việc xuống dòng của link dáng nút tiếng Việt có dấu ở màn hình hẹp và chữ lớn"
                </LinkButton>
            </Container>
        }
        .into_any(),
        _ => view! {
            <Stack direction=Direction::Row gap=Space::S3 wrap=true>
                {ButtonVariant::ALL
                    .into_iter()
                    .map(|variant| view! { <LinkButton href="/ban-viet" variant>{variant.id()}</LinkButton> })
                    .collect_view()}
                <span data-testid="refused-link-button">
                    <LinkButton href="javascript:alert(1)">"URL bị từ chối"</LinkButton>
                </span>
            </Stack>
        }
        .into_any(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SampleTab {
    Works,
    Comments,
    Appeals,
}

impl SampleTab {
    const ALL: [Self; 3] = [Self::Works, Self::Comments, Self::Appeals];

    const fn parts(self) -> (&'static str, &'static str) {
        match self {
            Self::Works => ("works", "Tác phẩm"),
            Self::Comments => ("comments", "Nhận xét"),
            Self::Appeals => ("appeals", "Phản đối"),
        }
    }
}

fn action_tabs(counts: bool) -> AnyView {
    let selected = RwSignal::new(SampleTab::Works);
    let comments = RwSignal::new(12_u32);
    let choose = move |tab: SampleTab| {
        selected.set(tab);
        log(format!("action.tabs → {}", tab.parts().1));
    };
    let tab_id = |tab: SampleTab| format!("sample-tab-{}", tab.parts().0);
    let items = SampleTab::ALL
        .map(|tab| {
            let (key, label) = tab.parts();
            if !counts {
                return TabItem::new(tab, tab_id(tab), format!("sample-panel-{key}"), label);
            }
            let count = Signal::derive(move || match tab {
                SampleTab::Works => Some("4".to_owned()),
                SampleTab::Comments => Some(comments.get().to_string()),
                // Unknown is not zero: the tab shows no number.
                SampleTab::Appeals => None,
            });
            TabItem::new(tab, tab_id(tab), "sample-panel", label).count(count)
        })
        .to_vec();
    let tabs = view! { <Tabs id="sample-tabs" class="vkp-tabs" label="Nguồn [Mẫu]" items selected on_select=choose /> };
    if counts {
        return view! {
            <Stack gap=Space::S3>
                {tabs}
                <div id="sample-panel" role="tabpanel" aria-labelledby=move || tab_id(selected.get())>
                    <Text>{move || format!("Đang xem {}", selected.get().parts().1)}</Text>
                </div>
                <Button id="sample-count" variant=ButtonVariant::Outlined on_press=move |()| comments.update(|n| *n += 1)>
                    "Thêm một nhận xét"
                </Button>
            </Stack>
        }
        .into_any();
    }
    view! {
        <Stack gap=Space::S3>
            {tabs}
            {SampleTab::ALL.map(|tab| {
                let (key, label) = tab.parts();
                view! {
                    <div id=format!("sample-panel-{key}") role="tabpanel" aria-labelledby=tab_id(tab)
                        hidden=move || selected.get() != tab>
                        <Text>{format!("Panel {label}")}</Text>
                    </div>
                }
            }).into_iter().collect_view()}
        </Stack>
    }
    .into_any()
}

fn action_filter_chip(scenario: &str) -> AnyView {
    let genres = [
        ("tho", "Thơ"),
        ("van-xuoi", "Văn xuôi"),
        ("tuy-but", "Tùy bút"),
        ("ky", "Ký"),
    ];
    let disabled = scenario == "disabled";
    let initially = scenario == "selected";
    view! {
        <Stack direction=Direction::Row gap=Space::S2 wrap=true attr:data-testid="chips">
            {genres
                .into_iter()
                .enumerate()
                .map(|(i, (id, label))| {
                    let selected = RwSignal::new(initially && i % 2 == 0);
                    // One visible reason for the row; the other chips are disabled without repeating it.
                    let state = match (disabled, i) {
                        (true, 0) => ActionState::disabled("Bộ lọc chưa dùng được"),
                        (true, _) => ActionState::Disabled { reason: None },
                        _ => ActionState::Enabled,
                    };
                    view! {
                        <FilterChip
                            id=format!("chip-{id}")
                            label=label
                            selected=selected
                            state=state
                            on_toggle=move |next: bool| {
                                selected.set(next);
                                log(format!("filter-chip → {id} = {next}"));
                            }
                        />
                    }
                })
                .collect_view()}
        </Stack>
    }
    .into_any()
}

fn text_logger(
    field: &'static str,
    value: RwSignal<String>,
) -> impl Fn(TextInput) + Copy + Send + Sync + 'static {
    move |input: TextInput| {
        value.set(input.value.clone());
        log(format!(
            "{field} → {:?}{}",
            input.value,
            if input.composing {
                " (đang soạn IME)"
            } else {
                ""
            }
        ));
    }
}

fn action_menu_filter() -> AnyView {
    let kind = RwSignal::new(String::new());
    let names = [
        ("", "Mọi thể loại"),
        ("tho", "Thơ"),
        ("van-xuoi", "Văn xuôi"),
        ("ky", "Ký"),
    ];
    let items = names
        .map(|(key, label)| MenuItem::new(key, label, key))
        .to_vec();
    let text = Signal::derive(move || {
        kind.with(|kind| names.iter().find(|(key, _)| key == kind))
            .map_or_else(String::new, |(_, label)| (*label).to_owned())
    });
    let open = RwSignal::new(false);
    view! {
        <Stack direction=Direction::Row gap=Space::S2 wrap=true>
            <Menu id="filter-kind" label="Thể loại" icon=IconName::FilterList chip=true items text
                selected=kind on_select=move |key: &'static str| {
                    kind.set(key.into());
                    log(format!("action.menu → {key:?}"));
                } />
            <vink_ui::DropdownChip id="filter-days" label="Ngày" icon=IconName::Schedule
                controls="filter-days-panel" expanded=open value=Signal::stored(Some("7 ngày qua".to_owned()))
                on_press=move |()| open.update(|open| *open = !*open) />
        </Stack>
        <div id="filter-days-panel" hidden=move || !open.get()>
            <Text>"Khung do trang dựng [Mẫu]"</Text>
        </div>
    }
    .into_any()
}

fn action_menu(options: bool) -> AnyView {
    let select = |intent: &'static str| log(format!("action.menu → {intent}"));
    let row = move |key: &'static str, title: &'static str, first: bool| {
        let items = vec![
            MenuItem::new("up", "Lên", "Lên")
                .icon(IconName::ArrowUpward)
                .disabled(first),
            MenuItem::new("down", "Xuống", "Xuống").icon(IconName::ArrowDownward),
            MenuItem::new("remove", "Bỏ khỏi bộ", "Bỏ khỏi bộ")
                .icon(IconName::Close)
                .danger()
                .separated(),
        ];
        view! {
            <Stack direction=Direction::Row gap=Space::S3 align=Align::Center>
                <Text>{title}</Text>
                <Menu id=format!("menu-{key}") label=format!("Thao tác · {title}") items on_select=select />
            </Stack>
        }
    };
    if options {
        let managing = RwSignal::new(false);
        let items = vec![
            MenuItem::new("request", "Gửi duyệt để công khai", "Gửi duyệt").disabled(true),
            MenuItem::new(
                "private",
                "Chuyển về Chỉ mình tôi",
                "Chuyển về Chỉ mình tôi",
            ),
            MenuItem::new("reload", "Tải lại trạng thái", "Tải lại trạng thái"),
            MenuItem::new("manage", "Sắp xếp tác phẩm…", "Sắp xếp tác phẩm"),
            MenuItem::new("delete", "Xóa tuyển tập…", "Xóa tuyển tập")
                .danger()
                .separated(),
        ];
        return view! {
            <Stack direction=Direction::Row gap=Space::S3 align=Align::Center>
                <Text>"Những ngã rẽ có mưa"</Text>
                <Menu id="menu-options" label="Tùy chọn tuyển tập" items on_select=move |intent| {
                    select(intent);
                    if intent == "Sắp xếp tác phẩm" {
                        managing.set(true);
                    }
                } />
            </Stack>
            <vink_ui::Dialog id="arrange-dialog" open=managing title="Sắp xếp tác phẩm [Mẫu]"
                on_dismiss=move |_| managing.set(false)
                actions=move || view! { <Button on_press=move |_| managing.set(false)>"Đóng"</Button> }>
                {row("dialog", "Tháng Chạp", false)}
            </vink_ui::Dialog>
        }
        .into_any();
    }
    view! {
        <Stack gap=Space::S2>
            {row("first", "Ngã tư Kim Mã lúc sáu giờ chiều", true)}
            {row("second", "Tháng Chạp", false)}
            <Button id="menu-after" variant=ButtonVariant::Text>"Sau menu"</Button>
            // A transformed ancestor shifts fixed layers, and an inner scroller never reaches a
            // bubbling window listener: both layers must stay on their control here (#1368).
            <div id="nested-region" class="vkp-nested-scroll" tabindex="0" role="region" aria-label="Vùng cuộn lồng nhau [Mẫu]">
                <div class="vkp-nested-scroll__body">
                    {row("nested", "Trong vùng cuộn lồng nhau", false)}
                    <vink_ui::TooltipIconButton id="nested-tip" icon=IconName::InfoOutline label="Thông tin"
                        tooltip="Tooltip bám nút khi mở bằng bàn phím" />
                </div>
            </div>
        </Stack>
    }
    .into_any()
}

fn verification_code(scenario: &str) -> AnyView {
    let on_second = scenario != "password";
    let error = (scenario == "invalid").then(|| "Mã không đúng.".to_string());
    view! {
        <Container>
            <Stack gap=Space::S4>
                <CompactStepper label="Tiến trình xác thực" first="Mật khẩu"
                    second="Mã email" on_second=Signal::stored(on_second) />
                {on_second.then(|| view! {
                    <OtpField id="preview-verification-code" label="Mã email"
                        input_ref=NodeRef::new() error=Signal::stored(error)
                        on_input=|_: TextInput| log("field.verification-code → Nhập mã mẫu") />
                })}
            </Stack>
        </Container>
    }
    .into_any()
}

fn field_text(scenario: &str) -> AnyView {
    if scenario == "underline" {
        let reason = RwSignal::new(String::new());
        let filled = RwSignal::new("Tạm khóa 30 ngày do vi phạm lặp lại".to_string());
        let invalid = RwSignal::new(String::new());
        let secret = RwSignal::new(String::new());
        return view! {
            <Stack gap=Space::S6>
                <TextField
                    id="underline-idle"
                    variant=FieldVariant::Underline
                    label="Lý do xử lý"
                    value=reason
                    placeholder="Nhập lý do ngắn gọn…"
                    help="Hiển thị trong nhật ký quản trị."
                    on_input=text_logger("underline-idle", reason)
                    required=true
                />
                <TextField
                    id="underline-filled"
                    variant=FieldVariant::Underline
                    label="Ghi chú đã nhập"
                    value=filled
                    on_input=text_logger("underline-filled", filled)
                />
                <TextField
                    id="underline-invalid"
                    variant=FieldVariant::Underline
                    label="Tên miền hoặc nhãn rất dài bằng tiếng Việt để kiểm tra xuống dòng khi phóng to"
                    value=invalid
                    required=true
                    error=Signal::stored(Some("Cần nhập ít nhất 3 ký tự hợp lệ.".to_string()))
                    on_input=text_logger("underline-invalid", invalid)
                />
                <TextField
                    id="underline-readonly"
                    variant=FieldVariant::Underline
                    label="Trạng thái hồ sơ (chỉ đọc)"
                    value=Signal::stored(fixture::TITLE.to_string())
                    mode=FieldMode::ReadOnly
                    on_input=|_| {}
                />
                <TextField
                    id="underline-disabled"
                    variant=FieldVariant::Underline
                    label="Trường bị khóa"
                    value=Signal::stored("Không thể chỉnh sửa".to_string())
                    mode=FieldMode::Disabled
                    on_input=|_| {}
                />
                <TextField
                    id="underline-secret"
                    variant=FieldVariant::Underline
                    kind=TextKind::Password
                    reveal_password=true
                    leading=IconName::Key
                    label="Mật khẩu xác thực lại"
                    value=secret
                    autocomplete="current-password"
                    on_input=text_logger("underline-secret", secret)
                />
            </Stack>
        }
        .into_any();
    }
    let (value, mode, error, label) = match scenario {
        "invalid" => (
            "",
            FieldMode::Editable,
            Some("Cần có tiêu đề trước khi gửi."),
            "Tiêu đề",
        ),
        "read-only" => (
            fixture::TITLE,
            FieldMode::ReadOnly,
            None,
            "Tiêu đề (bản đã gửi)",
        ),
        "disabled" => (fixture::TITLE, FieldMode::Disabled, None, "Tiêu đề"),
        "long-label" => (
            "0",
            FieldMode::Editable,
            None,
            "Số chương dự kiến cho tập truyện ngắn đầu tay của bạn (có thể để 0)",
        ),
        _ => ("", FieldMode::Editable, None, "Tiêu đề"),
    };
    let text = RwSignal::new(value.to_string());
    let email = RwSignal::new(String::new());
    let email_error = (scenario == "invalid").then(|| "Cần kiểm tra địa chỉ email.".to_owned());
    let variant = if scenario == "external-label" {
        FieldVariant::ExternalLabel
    } else {
        FieldVariant::FloatingTonal
    };
    view! {
        <Stack gap=Space::S6>
            <TextField
                id="title"
                variant=variant
                label=label
                value=text
                on_input=text_logger("title", text)
                help="Có thể sửa sau; Vink không tự cắt khoảng trắng."
                error=Signal::stored(error.map(str::to_string))
                required=true
                mode=mode
            />
            <TextField
                id="contact"
                label="Email đăng nhập"
                kind=TextKind::Email
                variant=FieldVariant::AuthTonal
                value=email
                on_input=text_logger("contact", email)
                error=Signal::stored(email_error)
                autocomplete="email"
                leading=IconName::Mail
            />
            <p class="vkp-note" data-testid="title-value">{move || format!("Giá trị caller giữ: {:?}", text.get())}</p>
        </Stack>
    }
    .into_any()
}

fn field_area(scenario: &str) -> AnyView {
    if scenario == "underline" {
        let body = RwSignal::new(String::new());
        let invalid = RwSignal::new(String::new());
        return view! {
            <Stack gap=Space::S6>
                <TextArea
                    id="underline-area"
                    label="Lý do chi tiết"
                    variant=FieldVariant::Underline
                    value=body
                    rows=2
                    grow=true
                    placeholder="Một dòng, tối đa 200 ký tự…"
                    help="Dòng trống và khoảng trắng đầu dòng được giữ nguyên."
                    on_input=text_logger("underline-area", body)
                    required=true
                />
                <TextArea
                    id="underline-area-invalid"
                    label="Ghi chú nội bộ"
                    variant=FieldVariant::Underline
                    value=invalid
                    rows=2
                    error=Signal::stored(Some("Cần ghi lý do trước khi xác nhận.".to_string()))
                    on_input=text_logger("underline-area-invalid", invalid)
                />
                <TextArea
                    id="underline-area-readonly"
                    label="Bản ghi trước đó (chỉ đọc)"
                    variant=FieldVariant::Underline
                    value=Signal::stored(fixture::READING.to_string())
                    rows=3
                    mode=FieldMode::ReadOnly
                    on_input=|_| {}
                />
            </Stack>
        }
        .into_any();
    }
    let initial = if scenario == "multiline" {
        fixture::READING
    } else {
        ""
    };
    let body = RwSignal::new(initial.to_string());
    let error =
        (scenario == "invalid").then(|| "Nội dung trống: thêm ít nhất một dòng.".to_string());
    view! {
        <TextArea
            id="body"
            label="Nội dung"
            variant=FieldVariant::FloatingTonal
            value=body
            rows=3
            grow=true
            on_input=text_logger("body", body)
            help="Dòng trống giữa hai khổ được giữ nguyên."
            error=Signal::stored(error)
            required=true
        />
        <p class="vkp-note" data-testid="body-lines">{move || format!("{} dòng", body.get().split('\n').count())}</p>
    }
    .into_any()
}

fn field_search(scenario: &str) -> AnyView {
    if scenario == "underline" {
        let inline_q = RwSignal::new("anh-thu".to_string());
        let bar_q = RwSignal::new(String::new());
        return view! {
            <Stack gap=Space::S6>
                <SearchField
                    id="search-underline"
                    label="Tìm thành viên trong danh sách"
                    variant=SearchVariant::Underline
                    value=inline_q
                    clear_id="search-underline-clear"
                    on_input=text_logger("search-underline", inline_q)
                    on_submit=move |q: String| log(format!("search-underline → gửi {q:?}"))
                    placeholder="Tên hiển thị, @handle hoặc email…"
                    help="Inline search dạng underline; Enter để tìm."
                />
                <SearchBar
                    id="search-bar-keep"
                    label="Tìm toàn trang (SearchBar)"
                    value=bar_q
                    on_input=text_logger("search-bar-keep", bar_q)
                    on_submit=move |q: String| log(format!("search-bar-keep → gửi {q:?}"))
                    placeholder="Tìm tác phẩm hoặc tác giả"
                    help="Search dock giữ surface tonal."
                />
            </Stack>
        }
        .into_any();
    }
    let long = scenario == "long-label";
    let query = RwSignal::new(if long {
        "Hàng Đường".to_string()
    } else {
        String::new()
    });
    let label = if long {
        "Tìm trong các tác phẩm đã tải theo tiêu đề hoặc tên tác giả, có hoặc không dấu"
    } else {
        "Tìm tác phẩm"
    };
    view! {
        <SearchField
            id="search"
            label=label
            value=query
            on_input=text_logger("search", query)
            on_submit=move |q: String| log(format!("search → gửi {q:?}"))
            on_clear=move |()| log("search → xóa")
            placeholder="Ví dụ: mùa thu"
            help="Enter để tìm; không gửi khi đang gõ dấu."
        />
    }
    .into_any()
}

fn field_checkbox(scenario: &str) -> AnyView {
    let agree = RwSignal::new(false);
    let draft = RwSignal::new(true);
    let disabled = scenario == "disabled";
    let error = (scenario == "invalid").then(|| "Cần đồng ý trước khi gửi duyệt.".to_string());
    view! {
        <Stack gap=Space::S2>
            <Checkbox
                id="agree"
                label="Tôi xác nhận đây là tác phẩm của mình"
                checked=agree
                on_change=move |v: bool| {
                    agree.set(v);
                    log(format!("checkbox agree = {v}"));
                }
                help="Không thay cho quy định cộng đồng."
                error=Signal::stored(error)
                disabled=disabled
            />
            <Checkbox
                id="keep-draft"
                label="Giữ bản nháp sau khi gửi"
                checked=draft
                on_change=move |v: bool| {
                    draft.set(v);
                    log(format!("checkbox keep-draft = {v}"));
                }
                disabled=disabled
            />
        </Stack>
    }
    .into_any()
}

fn genres() -> Vec<ChoiceOption> {
    vec![
        ChoiceOption::new("tho", "Thơ"),
        ChoiceOption::new("van-xuoi", "Văn xuôi"),
        ChoiceOption::new("tuy-but", "Tùy bút"),
        ChoiceOption {
            value: "kich".into(),
            label: "Kịch (chưa hỗ trợ)".into(),
            disabled: true,
            icon: None,
            detail: None,
        },
    ]
}

fn field_radio(scenario: &str) -> AnyView {
    let value = RwSignal::new((scenario == "default").then(|| "tho".to_string()));
    let error = (scenario == "invalid").then(|| "Chọn một thể loại.".to_string());
    view! {
        <RadioGroup
            id="genre"
            legend="Thể loại"
            options=genres()
            value=value
            on_change=move |v: String| {
                log(format!("radio genre = {v}"));
                value.set(Some(v));
            }
            help="Giúp người đọc tìm thấy tác phẩm."
            error=Signal::stored(error)
            required=true
            disabled=scenario == "disabled"
        />
        <FieldSegmented scenario=scenario.to_owned() />
        <FieldTiles scenario=scenario.to_owned() />
        <div role="radiogroup" aria-label="Ô chọn có minh họa">
            <vink_ui::RadioTile value="tho" label="Thơ"
                selected=Signal::derive(move || value.with(|choice| choice.as_deref() == Some("tho")))
                focusable=true disabled=scenario == "disabled"
                on_select=move |_| value.set(Some("tho".into()))>
                <Icon name=IconName::EditOutline />
            </vink_ui::RadioTile>
        </div>
    }
    .into_any()
}

/// The segmented variant with the same scenarios: two short options with icons.
#[component]
fn FieldSegmented(scenario: String) -> impl IntoView {
    let value = RwSignal::new((scenario != "invalid").then(|| "everyone".to_string()));
    let error = (scenario == "invalid").then(|| "Chọn ai xem được.".to_string());
    let disabled = scenario == "disabled";
    let options = vec![
        ChoiceOption::new("everyone", "Công khai").with_icon(IconName::Public),
        ChoiceOption::new("self", "Chỉ mình tôi").with_icon(IconName::Lock),
    ];
    view! {
        <RadioGroup
            id="audience"
            legend="Ai xem được giới thiệu"
            options
            value
            on_change=move |v: String| {
                log(format!("segmented audience = {v}"));
                value.set(Some(v));
            }
            help="Mô tả ngắn có thể xuống dòng khi chữ phóng to."
            error=Signal::stored(error)
            disabled
            variant=RadioVariant::Segmented
        />
    }
}

/// The tiles variant with the same scenarios: every option carries a sentence.
#[component]
fn FieldTiles(scenario: String) -> impl IntoView {
    let value = RwSignal::new((scenario != "invalid").then(|| "hybrid".to_string()));
    let error = (scenario == "invalid").then(|| "Chọn một chế độ.".to_string());
    view! {
        <RadioGroup
            id="review-mode"
            legend="Chế độ duyệt"
            options=vec![
                ChoiceOption::new("ai", "AI").with_detail("AI quyết định, trừ bài AI chưa chắc chắn."),
                ChoiceOption::new("hybrid", "Kết hợp")
                    .with_detail("AI xét trước, người duyệt xem bài cần xem thêm."),
                ChoiceOption::new("human", "Thủ công").with_detail("Người duyệt xem mọi bài."),
            ]
            value
            on_change=move |v: String| {
                log(format!("tiles review-mode = {v}"));
                value.set(Some(v));
            }
            error=Signal::stored(error)
            disabled=scenario == "disabled"
            variant=RadioVariant::Tiles
        />
    }
}

fn field_switch(disabled: bool) -> AnyView {
    let on = RwSignal::new(false);
    view! {
        <Switch
            id="notify"
            label="Báo khi có nhận xét mới"
            checked=on
            on_change=move |v: bool| {
                on.set(v);
                log(format!("switch notify = {v}"));
            }
            help="Chỉ là tùy chọn hiển thị trong preview."
            disabled=disabled
        />
    }
    .into_any()
}

fn field_select(scenario: &str) -> AnyView {
    if scenario == "underline" {
        let term = RwSignal::new(Some("30d".to_string()));
        let long_pick = RwSignal::new(Some("long".to_string()));
        let invalid_pick = RwSignal::new(None::<String>);
        return view! {
            <Stack gap=Space::S6>
                <Select
                    id="underline-select-term"
                    label="Thời hạn bổ nhiệm"
                    variant=SelectVariant::Underline
                    options=vec![
                        ChoiceOption::new("30d", "30 ngày"),
                        ChoiceOption::new("90d", "90 ngày"),
                        ChoiceOption::new("indefinite", "Không thời hạn"),
                    ]
                    value=term
                    required=true
                    help="Select dạng underline giữ native dropdown và chevron."
                    on_change={move |v: Option<String>| {
                        log(format!("underline-select-term = {v:?}"));
                        term.set(v);
                    }}
                />
                <Select
                    id="underline-select-long"
                    label="Loại đối tượng áp dụng"
                    variant=SelectVariant::Underline
                    options=vec![
                        ChoiceOption::new("long", "Quyết định rút bản công khai của tác phẩm đã duyệt trước đó theo khiếu nại"),
                        ChoiceOption::new("short", "Nhận xét"),
                    ]
                    value=long_pick
                    on_change={move |v: Option<String>| {
                        log(format!("underline-select-long = {v:?}"));
                        long_pick.set(v);
                    }}
                />
                <Select
                    id="underline-select-invalid"
                    label="Hành động bắt buộc"
                    variant=SelectVariant::Underline
                    options=genres()
                    value=invalid_pick
                    required=true
                    error=Signal::stored(Some("Cần chọn một giá trị.".to_string()))
                    on_change={move |v: Option<String>| invalid_pick.set(v)}
                />
                <Select
                    id="underline-select-disabled"
                    label="Quyền đã khóa"
                    variant=SelectVariant::Underline
                    options=genres()
                    value=Signal::stored(Some("tho".to_string()))
                    disabled=true
                    on_change=|_| {}
                />
            </Stack>
        }
        .into_any();
    }
    let value = RwSignal::new(None::<String>);
    let error = (scenario == "invalid").then(|| "Chọn thể loại trước khi gửi.".to_string());
    let pick = move |v: Option<String>| {
        log(format!("select genre = {v:?}"));
        value.set(v);
    };
    let disabled = scenario == "disabled";
    let order_error = (scenario == "invalid").then(|| "[Mẫu] Không thể sắp xếp.".to_string());
    let order = RwSignal::new(Some("recent".to_string()));
    let audience = RwSignal::new(Some("everyone".to_string()));
    view! {
      <Stack gap=Space::S4>
        <Select
            id="audience-select" label="Ai có thể xem"
            options=vec![
                ChoiceOption::new("everyone", "Công khai").with_icon(IconName::Public),
                ChoiceOption::new("self", "Chỉ mình tôi").with_icon(IconName::Lock),
            ]
            variant=SelectVariant::IconTonal
            value=audience on_change=move |picked| audience.set(picked)
            disabled=disabled inline=true
        />
        <Select
            id="genre-select"
            label="Thể loại"
            options=genres()
            value=value
            on_change=pick
            placeholder="Chọn thể loại…"
            error=Signal::stored(error.clone())
            required=true
            disabled=disabled
        />
        <Select
            id="order-select"
            label="Sắp xếp"
            variant=SelectVariant::Inset16
            options=vec![ChoiceOption::new("recent", "Gần đây"), ChoiceOption::new("title", "Tên bài")]
            value=order
            on_change={move |v: Option<String>| {
                log(format!("[Mẫu] select order = {v:?}"));
                order.set(v);
            }}
            required=true
            disabled=disabled
            error=Signal::stored(order_error.clone())
            help="[Mẫu] Thử sắp xếp danh sách."
        />
      </Stack>
    }
    .into_any()
}

/// Field messages and the summary come from the caller's validation on submit.
fn field_form(start_invalid: bool) -> AnyView {
    let title = RwSignal::new(String::new());
    let genre = RwSignal::new(None::<String>);
    let agree = RwSignal::new(false);
    let submitted = RwSignal::new(start_invalid);
    let errors = Memo::new(move |_| {
        if !submitted.get() {
            return Vec::new();
        }
        let mut items = Vec::new();
        if title.with(|t| t.trim().is_empty()) {
            items.push((
                "form-title".to_string(),
                "Tiêu đề: cần có tiêu đề.".to_string(),
            ));
        }
        if genre.with(Option::is_none) {
            items.push((
                "form-genre".to_string(),
                "Thể loại: chọn một thể loại.".to_string(),
            ));
        }
        if !agree.get() {
            items.push((
                "form-agree".to_string(),
                "Xác nhận: cần đồng ý.".to_string(),
            ));
        }
        items
    });
    let error_for = move |id: &'static str| {
        Signal::derive(move || {
            errors
                .get()
                .into_iter()
                .find(|(field, _)| field == id)
                .map(|(_, message)| {
                    message
                        .split_once(": ")
                        .map_or(message.clone(), |(_, m)| m.to_string())
                })
        })
    };
    let summary = Signal::derive(move || errors.get());
    let pick_genre = move |v: Option<String>| genre.set(v);
    view! {
        <form
            class="vkp-form"
            novalidate=true
            on:submit=move |ev| {
                ev.prevent_default();
                submitted.set(true);
                log(format!("form → submit, {} lỗi", errors.get_untracked().len()));
            }
        >
            <Stack gap=Space::S4>
                <FormSummary title="Cần sửa trước khi gửi" items=summary />
                <HiddenField name="native-context" value=Signal::stored("form-preview".to_string()) />
                <TextField id="form-title" label="Tiêu đề" value=title on_input=text_logger("form-title", title) required=true error=error_for("form-title") />
                <Select
                    id="form-genre"
                    label="Thể loại"
                    options=genres()
                    value=genre
                    on_change=pick_genre
                    required=true
                    error=error_for("form-genre")
                />
                <Checkbox
                    id="form-agree"
                    label="Tôi xác nhận đây là tác phẩm của mình"
                    checked=agree
                    on_change=move |v: bool| agree.set(v)
                    error=error_for("form-agree")
                />
                <Stack direction=Direction::Row gap=Space::S3 wrap=true>
                    <Button kind=ButtonKind::Submit>"Gửi duyệt (mẫu)"</Button>
                    <Button variant=ButtonVariant::Text on_press=move |_| { submitted.set(false); log("form → bỏ kiểm"); }>"Bỏ kiểm"</Button>
                </Stack>
            </Stack>
        </form>
    }
    .into_any()
}

fn identity_icon() -> AnyView {
    view! {
        <p class="vkp-note">{format!("Nguồn: {}", vink_ui::icons::SOURCE)}</p>
        <Grid min=GridMin::Small gap=Space::S2>
            {IconName::ALL
                .into_iter()
                .filter(|name| name.outlined() == *name)
                .map(|name| view! {
                    <div class="vkp-icon-cell" data-icon-cell=name.id()>
                        <Icon name=name label=name.id() />
                        <code>{name.id()}</code>
                    </div>
                })
                .collect_view()}
        </Grid>
    }
    .into_any()
}

fn avatar(index: usize, size: AvatarSize, image: ImageState) -> impl IntoView {
    let (key, name) = person(index);
    view! {
        <Avatar
            name=name.unwrap_or_default()
            identity_key=key.unwrap_or_default()
            image=Signal::stored(image)
            size=size
        />
    }
}

fn identity_avatar(scenario: &str) -> AnyView {
    match scenario {
        "image-error" => view! {
            {note("Ảnh hợp lệ hiện trên initials; WebP giải mã lỗi, URL javascript: và Failed đều quay về initials.")}
            <Stack direction=Direction::Row gap=Space::S6 wrap=true align=Align::Center attr:data-testid="avatar-images">
                <figure class="vkp-figure" data-case="ready">{avatar(0, AvatarSize::Reader, ImageState::ready(sample_webp()))}<figcaption>"Ready WebP"</figcaption></figure>
                <figure class="vkp-figure" data-case="broken">{avatar(1, AvatarSize::Reader, ImageState::ready(broken_webp()))}<figcaption>"WebP lỗi"</figcaption></figure>
                <figure class="vkp-figure" data-case="unsafe">{avatar(4, AvatarSize::Reader, ImageState::ready("javascript:alert(1)"))}<figcaption>"URL bị từ chối"</figcaption></figure>
                <figure class="vkp-figure" data-case="failed">{avatar(5, AvatarSize::Reader, ImageState::Failed)}<figcaption>"Failed"</figcaption></figure>
                <figure class="vkp-figure" data-case="loading">{avatar(0, AvatarSize::Reader, ImageState::Loading)}<figcaption>"Loading"</figcaption></figure>
            </Stack>
        }
        .into_any(),
        "collection" => view! {
            {note("Tuyển tập dùng hình bán vuông, chữ từ tên, tông từ ID. Đổi tên không đổi màu; tên không sinh được chữ thì hiện bookmark; thiếu ID thì tông trung tính.")}
            <Stack direction=Direction::Row gap=Space::S6 wrap=true align=Align::Center attr:data-testid="avatar-collections">
                <figure class="vkp-figure" data-case="list"><Avatar name="Những ngã rẽ có mưa" identity_key="col-001" size=AvatarSize::List kind=AvatarKind::Collection /><figcaption>"Hàng · 36"</figcaption></figure>
                <figure class="vkp-figure" data-case="header"><Avatar name="Những ngã rẽ có mưa" identity_key="col-001" size=AvatarSize::Medium kind=AvatarKind::Collection /><figcaption>"Đầu trang · 40"</figcaption></figure>
                <figure class="vkp-figure" data-case="renamed"><Avatar name="Mưa tháng Chạp" identity_key="col-001" size=AvatarSize::List kind=AvatarKind::Collection /><figcaption>"Đổi tên, cùng ID"</figcaption></figure>
                <figure class="vkp-figure" data-case="no-letters"><Avatar name="🌧️" identity_key="col-002" size=AvatarSize::List kind=AvatarKind::Collection /><figcaption>"Tên không có chữ"</figcaption></figure>
                <figure class="vkp-figure" data-case="no-id"><Avatar name="Tháng Chạp" size=AvatarSize::List kind=AvatarKind::Collection /><figcaption>"Thiếu ID"</figcaption></figure>
            </Stack>
        }
        .into_any(),
        "absent-identity" => view! {
            {note("Thiếu tên → dấu người trung tính; thiếu key → tông trung tính. Không suy ra tài khoản từ tên.")}
            <Stack direction=Direction::Row gap=Space::S6 wrap=true align=Align::Center>
                <figure class="vkp-figure" data-case="none"><Avatar size=AvatarSize::Feed /><figcaption>"Không tên, không key"</figcaption></figure>
                <figure class="vkp-figure" data-case="name-only"><Avatar name="An Nhiên" size=AvatarSize::Feed /><figcaption>"Có tên, thiếu key"</figcaption></figure>
                <figure class="vkp-figure" data-case="key-only"><Avatar identity_key="acct-003" size=AvatarSize::Feed kind=AvatarKind::Account /><figcaption>"Có key, thiếu tên"</figcaption></figure>
                <figure class="vkp-figure" data-case="emoji"><Avatar name="🌸🌸" identity_key="acct-001" size=AvatarSize::Feed /><figcaption>"Tên chỉ có emoji"</figcaption></figure>
            </Stack>
        }
        .into_any(),
        "long-label" => {
            let order = RwSignal::new(vec![2usize, 3, 0, 1]);
            view! {
                {note("Trần Linh và Trần Lâm cùng initials TL nhưng khác key nên khác tông; đảo thứ tự không đổi màu.")}
                <Button variant=ButtonVariant::Tonal on_press=move |_| {
                    order.update(|o| o.reverse());
                    log("avatar → đảo thứ tự");
                }>"Đảo thứ tự"</Button>
                <Stack direction=Direction::Row gap=Space::S6 wrap=true align=Align::Center attr:data-testid="avatar-order">
                    {move || order
                        .get()
                        .into_iter()
                        .map(|i| {
                            let (key, name) = person(i);
                            view! {
                                <figure class="vkp-figure" data-key=key.unwrap_or_default()>
                                    {avatar(i, AvatarSize::Feed, ImageState::Absent)}
                                    <figcaption>{format!("{} · {}", name.unwrap_or_default(), key.unwrap_or_default())}</figcaption>
                                </figure>
                            }
                        })
                        .collect_view()}
                </Stack>
            }
            .into_any()
        }
        _ => view! {
            <Stack gap=Space::S4>
                <Stack direction=Direction::Row gap=Space::S6 wrap=true align=Align::End>
                    {[AvatarSize::Small, AvatarSize::List, AvatarSize::Medium, AvatarSize::Spotlight, AvatarSize::Feed, AvatarSize::Reader]
                        .into_iter()
                        .map(|size| view! {
                            <figure class="vkp-figure" data-size=size.id()>{avatar(0, size, ImageState::Absent)}<figcaption>{size.id()}</figcaption></figure>
                        })
                        .collect_view()}
                </Stack>
                <Stack direction=Direction::Row gap=Space::S4 wrap=true align=Align::Center attr:data-testid="avatar-tones">
                    {(0..6).map(|i| avatar(i, AvatarSize::Feed, ImageState::Absent)).collect_view()}
                </Stack>
            </Stack>
        }
        .into_any(),
    }
}

fn people(count: usize) -> Vec<Person> {
    PEOPLE
        .iter()
        .take(count)
        .map(|(key, name)| Person {
            key: key.map(str::to_string),
            name: name.map(str::to_string),
            image: ImageState::Absent,
        })
        .collect()
}

fn identity_group(unknown: bool) -> AnyView {
    if unknown {
        return view! {
            {note("Chưa biết tổng: không hiện +N, không hiện 0.")}
            <span data-testid="group-unknown"><AvatarGroup people=people(5) label="Người đã nhận xét" /></span>
        }
        .into_any();
    }
    view! {
        {note("Tổng 12 do caller cấp: hiện 3 avatar + 9. Cả nhóm có một nhãn, không có điểm dừng focus.")}
        <span data-testid="group-known"><AvatarGroup people=people(5) label="Người đã nhận xét" total=12 /></span>
        <AvatarGroup people=people(4) label="Người theo dõi" total=4 max_visible=4 size=AvatarSize::Medium />
    }
    .into_any()
}

fn identity_byline(long: bool) -> AnyView {
    if long {
        let (key, name) = person(6);
        return view! {
            <Container measure=Measure::Reading>
                <AuthorByline
                    name=name.unwrap_or_default()
                    identity_key=key.unwrap_or_default()
                    meta=vec!["Cập nhật 09:00 · 02/11/2026".to_string(), "Truyện ngắn".to_string(), "12 phút đọc".to_string()]
                />
            </Container>
        }
        .into_any();
    }
    let rows = [
        (AvatarSize::Feed, "feed", None),
        (AvatarSize::Spotlight, "spotlight", None),
        (AvatarSize::Reader, "reader", Some("/tac-gia/mau-an-nhien")),
    ];
    view! {
        {note("Avatar → tên → @handle là một đích khi có href đã xác minh. Metadata nằm ngoài link. Avatar ẩn với công nghệ hỗ trợ.")}
        <Stack gap=Space::S6>
            {rows
                .into_iter()
                .map(|(size, label, href)| {
                    let (key, name) = person(0);
                    view! {
                        <div data-byline=label>
                            <AuthorByline
                                name=name.unwrap_or_default()
                                identity_key=key.unwrap_or_default()
                                size=size
                                href=href.map(str::to_string).unwrap_or_default()
                                handle=href.map(|_| "mau-an-nhien".to_string())
                                meta=vec![fixture::CAPTION.to_string(), format!("byline {label}")]
                            />
                        </div>
                    }
                })
                .collect_view()}
            <div data-byline="relationship">
                <vink_patterns::AuthorIdentity size=AvatarSize::Medium author=vink_patterns::Author {
                    image: Default::default(),
                    name: "[Mẫu] An Nhiên Bên Hiên Nhà Mùa Mưa".into(),
                    key: None,
                    published_at: String::new(),
                    profile: Some(vink_patterns::ProfileLink {
                        href: "#screen.reader/default".into(),
                        handle: "mau-an-nhien".into(),
                    }),
                    neutral: false,
                    is_moderator: false,
                } />
            </div>
            <div data-byline="blank"><AuthorByline name="  " meta=vec!["Tên trống được nói rõ".to_string()] /></div>
            <div data-byline="neutral"><AuthorByline name="Tài khoản đã xóa" neutral=true meta=vec!["Nhãn trung tính: không chữ cái đầu, handle hay link".to_string()] /></div>
        </Stack>
    }
    .into_any()
}

fn identity_frame(errors: bool) -> AnyView {
    if errors {
        return view! {
            <Grid min=GridMin::Small gap=Space::S4 attr:data-testid="frames">
                <div data-case="broken"><ImageFrame image=ImageState::ready(broken_webp()) alt="[Mẫu] Bìa tập thơ" /></div>
                <div data-case="failed"><ImageFrame image=ImageState::Failed alt="[Mẫu] Bìa tập thơ" /></div>
                <div data-case="absent"><ImageFrame image=ImageState::Absent alt="" ratio=AspectRatio::Square /></div>
                <div data-case="loading"><ImageFrame image=ImageState::Loading alt="[Mẫu] Ảnh minh họa" ratio=AspectRatio::Wide /></div>
            </Grid>
        }
        .into_any();
    }
    view! {
        <Grid gap=Space::S4>
            <ImageFrame image=ImageState::ready(sample_webp()) alt="[Mẫu] Phong cảnh lavender" />
            <ImageFrame image=ImageState::ready("/fixtures/sample.webp") alt="" ratio=AspectRatio::Wide />
        </Grid>
    }
    .into_any()
}

fn composition(narrow: bool) -> AnyView {
    let title = RwSignal::new(fixture::TITLE.to_string());
    let genre = RwSignal::new(Some("van-xuoi".to_string()));
    let state = RwSignal::new(ActionState::Enabled);
    let (key, name) = person(0);
    let (other_key, other_name) = person(1);
    let body = view! {
        <ThemeScope theme=Some(ThemePreference::Dark) label="Bàn viết (Tối)">
            <div class="vkp-nested__pane" data-nested="dark">
                <Surface tone=SurfaceTone::Low radius=Radius::Xl padding=Space::S6 tag=vink_ui::SurfaceTag::Section label="Bản nháp mẫu">
                    <Stack gap=Space::S4>
                        <AuthorByline name=name.unwrap_or_default() identity_key=key.unwrap_or_default() meta=vec![fixture::CAPTION.to_string()] />
                        <TextField id="compose-title" label="Tiêu đề" value=title on_input=text_logger("compose-title", title) required=true />
                        <RadioGroup id="compose-genre" legend="Thể loại" options=genres() value=genre on_change=move |v: String| genre.set(Some(v)) />
                        <Stack direction=Direction::Row gap=Space::S3 wrap=true align=Align::Start>
                            <Button id="compose-save" state=state on_press=move |_| { state.set(ActionState::pending("Đang lưu…")); log("composition → Lưu"); }>"Lưu bản nháp"</Button>
                            <Button variant=ButtonVariant::Text on_press=move |_| state.set(ActionState::Enabled)>"Đặt lại"</Button>
                        </Stack>
                        <ThemeScope theme=Some(ThemePreference::Light) label="Thẻ đọc (Sáng)">
                            <div class="vkp-nested__pane" data-nested="light">
                                <Surface tone=SurfaceTone::Base radius=Radius::Lg padding=Space::S4 tag=vink_ui::SurfaceTag::Article>
                                    <Stack gap=Space::S2>
                                        <AuthorByline name=other_name.unwrap_or_default() identity_key=other_key.unwrap_or_default() size=AvatarSize::Spotlight meta=vec!["Thơ".to_string()] />
                                        <Text role=TypeRole::Reading>{fixture::READING}</Text>
                                        <AvatarGroup people=people(3) label="Người đã nhận xét" />
                                    </Stack>
                                </Surface>
                            </div>
                        </ThemeScope>
                    </Stack>
                </Surface>
            </div>
        </ThemeScope>
    };
    if narrow {
        view! { <div class="vkp-narrow" data-testid="narrow-frame">{body}</div> }.into_any()
    } else {
        body.into_any()
    }
}
