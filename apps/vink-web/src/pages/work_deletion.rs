//! Owner-only deletion, shared by Bàn viết and the editor.
use leptos::prelude::*;
use vink_ui::{ActionState, Button, ButtonVariant, Dialog, DialogKind, DialogRole};

use crate::account::Session;
use crate::contract::publication::SetPrivateRequest;
#[cfg(feature = "browser")]
use crate::{api, contract::ApiError, read_lifecycle::RequestId};

#[derive(Clone, PartialEq)]
struct Target {
    work: String,
    title: String,
    scope: String,
    trigger: String,
    draft_version: Option<i64>,
}

#[derive(Clone)]
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
enum Phase {
    Reading,
    Ready(i64),
    Sending,
    Uncertain(SetPrivateRequest),
    ReadAgain(&'static str),
    Unavailable(&'static str),
}

#[derive(Clone, Copy)]
pub(super) struct WorkDeletion {
    session: Session,
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    fallback_focus: &'static str,
    target: RwSignal<Option<Target>>,
    phase: RwSignal<Phase>,
    open: RwSignal<bool>,
    #[cfg(feature = "browser")]
    read: RwSignal<Option<RequestId>>,
}

impl WorkDeletion {
    pub(super) fn new(session: Session, fallback_focus: &'static str) -> Self {
        let this = Self {
            session,
            fallback_focus,
            target: RwSignal::new(None),
            phase: RwSignal::new(Phase::Reading),
            open: RwSignal::new(false),
            #[cfg(feature = "browser")]
            read: RwSignal::new(None),
        };
        Effect::new(move |_| {
            let scope = session.profile_scope.get();
            if this.target.with_untracked(|target| {
                target
                    .as_ref()
                    .is_some_and(|t| scope.as_ref() != Some(&t.scope))
            }) {
                this.open.set(false);
                this.target.set(None);
                this.phase.set(Phase::Reading);
                #[cfg(feature = "browser")]
                this.read.set(None);
            }
        });
        this
    }

    pub(super) fn show(self, work: String, title: String, trigger: String) {
        self.open_target(work, title, trigger, None);
    }

    pub(super) fn show_draft(self, work: String, title: String, trigger: String, version: i64) {
        self.open_target(work, title, trigger, Some(version));
    }

    fn open_target(self, work: String, title: String, trigger: String, draft_version: Option<i64>) {
        let Some(scope) = self.session.profile_scope.get_untracked() else {
            return;
        };
        if self.open.get_untracked() {
            return;
        }
        let target = Target {
            work,
            title,
            scope,
            trigger,
            draft_version,
        };
        let recovering = self.target.with_untracked(|previous| {
            previous.as_ref().is_some_and(|previous| {
                previous.scope == target.scope
                    && previous.work == target.work
                    && previous.draft_version == target.draft_version
            })
        }) && self
            .phase
            .with_untracked(|phase| matches!(phase, Phase::Uncertain(_)));
        self.target.set(Some(target));
        self.open.set(true);
        if !recovering {
            self.load();
        }
    }

    fn sending(self) -> bool {
        self.phase.with(|phase| matches!(phase, Phase::Sending))
    }

    fn dismiss(self) {
        if self
            .phase
            .with_untracked(|phase| matches!(phase, Phase::Sending))
        {
            return;
        }
        self.open.set(false);
        #[cfg(feature = "browser")]
        {
            self.read.set(None);
            let trigger = self
                .target
                .with_untracked(|target| target.as_ref().map(|target| target.trigger.clone()));
            request_animation_frame(move || {
                // The Editor's ResizeObserver settles its disclosure after the first frame.
                request_animation_frame(move || {
                    if self.open.try_get_untracked() != Some(false)
                        || !document()
                            .active_element()
                            .is_some_and(|el| el.tag_name() == "BODY")
                    {
                        return;
                    }
                    for id in trigger
                        .as_deref()
                        .into_iter()
                        .chain([self.fallback_focus, "noi-dung"])
                    {
                        let Some(element) = document().get_element_by_id(id) else {
                            continue;
                        };
                        if element.get_bounding_client_rect().height() == 0.0 {
                            continue;
                        }
                        crate::shell::focus_without_scroll(Some(element.clone()));
                        if document().active_element() == Some(element) {
                            break;
                        }
                    }
                });
            });
        }
    }

    #[cfg(feature = "browser")]
    fn live(self, target: &Target) -> bool {
        self.open.try_get_untracked() == Some(true)
            && self.session.profile_scope.try_get_untracked() == Some(Some(target.scope.clone()))
            && self
                .target
                .try_with_untracked(|t| t.as_ref() == Some(target))
                == Some(true)
    }

    fn load(self) {
        self.phase.set(Phase::Reading);
        #[cfg(feature = "browser")]
        if let Some(target) = self.target.get_untracked() {
            let ticket = RequestId::allocate();
            self.read.set(Some(ticket));
            leptos::task::spawn_local(async move {
                let result = api::load_publication_state(&target.work).await;
                if !self.live(&target) || self.read.try_get_untracked() != Some(Some(ticket)) {
                    return;
                }
                self.phase.set(match result {
                    Ok(state)
                        if state.work_id != target.work
                            || (target.draft_version.is_some() && state.pointer.is_some()) =>
                    {
                        Phase::Unavailable("Bài viết đã thay đổi. Hãy tải lại Bàn viết.")
                    }
                    Ok(state)
                        if state.lifecycle == crate::contract::publication::Lifecycle::Active =>
                    {
                        Phase::Ready(state.generation)
                    }
                    Ok(_) | Err(ApiError::NotFound | ApiError::WorkUnavailable) => unavailable(),
                    Err(ApiError::Unauthenticated | ApiError::Forbidden) => access_lost(),
                    Err(_) => Phase::ReadAgain("Chưa đọc được trạng thái bài viết. Hãy thử lại."),
                });
            });
        }
    }

    fn proceed(self, on_deleted: Callback<String>) {
        #[cfg(feature = "browser")]
        {
            let Some(target) = self.target.get_untracked().filter(|t| self.live(t)) else {
                return;
            };
            let request = match self.phase.get_untracked() {
                Phase::Ready(expected_generation) => {
                    let Some(bytes) = super::publication::entropy() else {
                        self.phase
                            .set(Phase::ReadAgain("Chưa thể tạo yêu cầu xóa. Hãy thử lại."));
                        return;
                    };
                    SetPrivateRequest {
                        draft_version: target.draft_version,
                        command_key: crate::endorsement_state::uuid_v4(bytes),
                        expected_generation,
                    }
                }
                // The Delete endpoint checks its durable receipt before the terminal-work fence.
                // Replaying this exact command recovers a committed response or submits the first
                // write at the same generation if it never arrived.
                Phase::Uncertain(request) => request,
                Phase::ReadAgain(_) => return self.load(),
                _ => return,
            };
            self.phase.set(Phase::Sending);
            leptos::task::spawn_local(async move {
                let result = api::delete_work(&target.work, &request).await;
                if matches!(&result, Ok(receipt) if receipt.outcome == "deleted") {
                    crate::public_reads::invalidate_withdrawn(&target.work);
                    if self.live(&target) {
                        self.open.set(false);
                        self.target.set(None);
                        self.phase.set(Phase::Reading);
                        on_deleted.run(target.work);
                    }
                    return;
                }
                if !self.live(&target) {
                    return;
                }
                self.phase.set(match result {
                    Err(ApiError::GenerationConflict { .. } | ApiError::WorkUnavailable)
                        if target.draft_version.is_some() =>
                    {
                        Phase::Unavailable(
                            "Bản nháp đã thay đổi hoặc không còn khả dụng. Hãy tải lại Bàn viết.",
                        )
                    }
                    Err(ApiError::GenerationConflict { .. }) => Phase::ReadAgain(
                        "Trạng thái công khai đã thay đổi. Hãy kiểm tra rồi xác nhận lại.",
                    ),
                    Err(ApiError::NotFound | ApiError::WorkUnavailable) => unavailable(),
                    Err(ApiError::Unauthenticated | ApiError::Forbidden) => access_lost(),
                    Err(ApiError::Invalid { .. } | ApiError::KeyReused) => {
                        Phase::ReadAgain("Máy chủ chưa chấp nhận yêu cầu xóa. Hãy kiểm tra lại.")
                    }
                    _ => Phase::Uncertain(request),
                });
            });
        }
        #[cfg(not(feature = "browser"))]
        let _ = on_deleted;
    }
}

#[cfg(feature = "browser")]
fn unavailable() -> Phase {
    Phase::Unavailable("Bài viết này không còn khả dụng.")
}

#[cfg(feature = "browser")]
fn access_lost() -> Phase {
    Phase::Unavailable("Phiên hiện tại không có quyền xóa bài viết này.")
}

#[component]
pub(super) fn DeleteWorkDialog(
    deletion: WorkDeletion,
    on_deleted: Callback<String>,
) -> impl IntoView {
    #[cfg(feature = "browser")]
    if let Some(navigation) = use_context::<crate::navigation::NavigationGuard>() {
        let registration = navigation.set_overlay(move |_| {
            let open = deletion.open.try_get_untracked() == Some(true);
            if open {
                deletion.dismiss();
            }
            open
        });
        on_cleanup(move || navigation.clear_overlay(registration));
    }
    view! {
        <Dialog id="delete-work-dialog" open=deletion.open title="Xóa bài viết?" focus_title=true
            role=DialogRole::AlertDialog kind=DialogKind::Sheet on_dismiss=move |_| deletion.dismiss()
            context=Signal::derive(move || deletion.target.with(|t| {
                t.as_ref().map(|target| if target.draft_version.is_some() {
                    format!("Bạn sẽ xóa bản nháp “{}” và các bản đã gửi của bài này. Bạn không thể hoàn tác.", target.title)
                } else {
                    format!("Bản nháp và nội dung đang công khai của “{}” sẽ bị xóa. Bạn không thể hoàn tác.", target.title)
                }).unwrap_or_default()
            }))
            actions=move || view! {
                <Button variant=ButtonVariant::Tonal id="cancel-work-deletion"
                    state=Signal::derive(move || if deletion.sending() {
                        ActionState::disabled("Đang xóa bài viết.")
                    } else { ActionState::Enabled })
                    on_press=move |_| deletion.dismiss()>
                    {move || if deletion.phase.with(|p| matches!(p, Phase::Uncertain(_) | Phase::Unavailable(_))) { "Đóng" } else { "Hủy" }}
                </Button>
                <Show when=move || deletion.phase.with(|phase| !matches!(phase, Phase::Unavailable(_)))>
                    <Button variant=Signal::derive(move || if deletion.phase.with(|phase| matches!(phase, Phase::Uncertain(_) | Phase::ReadAgain(_))) {
                            ButtonVariant::Filled
                        } else { ButtonVariant::Danger })
                        id="confirm-work-deletion"
                        state=Signal::derive(move || deletion.phase.with(|phase| match phase {
                            Phase::Reading => ActionState::disabled("Đang đọc trạng thái bài viết."),
                            Phase::Sending => ActionState::pending("Đang xóa…"),
                            _ => ActionState::Enabled,
                        }))
                        on_press=move |_| deletion.proceed(on_deleted)>
                            // Sending keeps the label; the reserved spinner shows progress.
                            {move || deletion.phase.with(|phase| match phase {
                                Phase::Uncertain(_) | Phase::ReadAgain(_) => "Kiểm tra lại",
                                _ => "Xóa bài viết",
                            })}
                    </Button>
                </Show>
            }
            attr:data-testid="delete-work-dialog">
            // While sending, the spinner is the visible feedback; the status stays for assistive tech.
            <p role="status" data-testid="delete-work-status"
                class=move || if deletion.sending() { "vk-ui-visually-hidden" } else { "wrap-anywhere empty:hidden" }>
                {move || deletion.phase.with(|phase| match phase {
                    Phase::Reading => "Đang đọc trạng thái bài viết…",
                    Phase::Ready(_) => "",
                    Phase::Sending => "Đang xóa bài viết…",
                    Phase::Uncertain(_) => "Chưa xác nhận được kết quả. Hãy kiểm tra lại yêu cầu đã gửi.",
                    Phase::ReadAgain(message) | Phase::Unavailable(message) => *message,
                })}
            </p>
        </Dialog>
    }
}
