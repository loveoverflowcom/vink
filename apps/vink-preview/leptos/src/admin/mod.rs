//! Vink Admin UX draft in Leptos Preview (PR 1/4 of #832, #833).
//!
//! LayoutSpec: `docs/domains/moderation/admin-layout-spec.md`.
//! Lifecycle: temporary Preview-only draft. When real Admin UI replaces a screen, remove that
//! screen's draft code, fixtures and tests; shared shell/list/history helpers stay until unused.

mod audit;
mod audit_fixture;
mod audit_host;
pub mod backend;
pub mod fb_backend;
mod fb_fixture;
mod fb_host;
pub mod fb_model;
mod feedback;
pub mod fixture;
pub mod flow;
mod groups;
pub mod history;
mod host;
mod last_seat;
pub mod list;
mod members;
mod mod_appeal;
pub mod mod_backend;
mod mod_comment;
pub mod mod_fixture;
pub mod mod_model;
mod mod_shared;
mod mod_work;
mod moderation;
mod profile;

use leptos::prelude::*;
use vink_ui::values::{CatalogEntry, Scenario};
use vink_ui::{
    AdaptiveScaffold, BottomNavigation, Button, ButtonVariant, HeadingLevel, Icon, IconName,
    NavContext, NavDestination, NavLayout, NavigationRail, PanelContent, Problem, ProblemKind,
    RailPreference, RecoveryIntent, StatePanel, TopBar, WindowClass,
};

use audit::{AuditEventPage, AuditPage};
use feedback::{FeedbackDetailPage, FeedbackGroupPage};
use groups::{FixtureControls, ReauthDialog, SystemGroupPage};
use history::{Group, Route};
use host::{AdminHost, Gate};
use last_seat::LastSeatPage;
use members::MembersPage;
use mod_appeal::AppealDetailPage;
use mod_comment::CommentDetailPage;
use mod_work::WorkDetailPage;
use moderation::ModerationPage;
use profile::ProfilePage;

/// Gallery registration for the Leptos-only Vink Admin draft (`#admin/<scenario>`).
/// PR 2–4 (#834, #835, #836) add their scenarios and group views here without touching the
/// shared UI System catalog or CMP.
pub const ENTRY: CatalogEntry = CatalogEntry {
    id: "admin",
    family: "screen",
    label: "Vink Admin — Bản nháp",
    summary: "Bản nháp UX bốn nhóm (Thành viên · Kiểm duyệt & AI · Phản hồi · Hệ thống), dùng fixture cục bộ với shell thích ứng.",
    scenarios: &[
        Scenario {
            id: "default",
            label: "Thành viên (14 người, 5/trang)",
        },
        Scenario {
            id: "loading",
            label: "Đang tải (giữ phản hồi)",
        },
        Scenario {
            id: "no-results",
            label: "Tìm không khớp",
        },
        Scenario {
            id: "error",
            label: "Lỗi đọc đầu tiên",
        },
        Scenario {
            id: "reauth",
            label: "Quá 5 phút (cần xác thực lại)",
        },
        Scenario {
            id: "last-seat",
            label: "Ghế Admin cuối cùng",
        },
        Scenario {
            id: "session-expired",
            label: "Hết phiên Staff (401)",
        },
        Scenario {
            id: "permission-lost",
            label: "Mất quyền Admin (403)",
        },
        Scenario {
            id: "moderation",
            label: "Kiểm duyệt & AI · Cấu hình & Hàng chờ (PR 2)",
        },
        Scenario {
            id: "moderation-paused",
            label: "Kiểm duyệt & AI · MOD-14 đang dừng & quá 5 phút",
        },
        Scenario {
            id: "moderation-work",
            label: "Kiểm duyệt & AI · Chi tiết ca & lịch sử tác phẩm",
        },
        Scenario {
            id: "moderation-appeal",
            label: "Kiểm duyệt & AI · Kết luận phản đối (Admin)",
        },
        Scenario {
            id: "moderation-comment",
            label: "Kiểm duyệt & AI · Hậu kiểm nhận xét & OP-03 A",
        },
        Scenario {
            id: "feedback",
            label: "Phản hồi · Hộp tiếp nhận (PR 3)",
        },
        Scenario {
            id: "feedback-detail",
            label: "Phản hồi · Chi tiết báo cáo chuyển lên Admin",
        },
        Scenario {
            id: "feedback-empty",
            label: "Phản hồi · Hộp trống",
        },
        Scenario {
            id: "feedback-error",
            label: "Phản hồi · Lỗi đọc đầu tiên",
        },
        Scenario {
            id: "feedback-session-expired",
            label: "Phản hồi · Hết phiên Staff (401)",
        },
        Scenario {
            id: "feedback-permission-lost",
            label: "Phản hồi · Mất quyền Admin (403)",
        },
        Scenario {
            id: "system",
            label: "Hệ thống · Phiên Staff và Nhật ký",
        },
        Scenario {
            id: "audit",
            label: "Nhật ký · Tra cứu xuyên ca",
        },
    ],
    leptos: "implemented-unverified",
    cmp: "unsupported",
};

pub fn specimen(id: &str, scenario: &str) -> Option<AnyView> {
    if id != ENTRY.id {
        return None;
    }
    let scenario = ENTRY
        .scenarios
        .iter()
        .find(|s| s.id == scenario)
        .map_or("default", |s| s.id);
    Some(view! { <AdminDraft scenario=scenario /> }.into_any())
}

#[component]
fn AdminDraft(scenario: &'static str) -> impl IntoView {
    let host = AdminHost::provide(scenario);
    let frame_ref = NodeRef::<leptos::html::Div>::new();
    let frame_width = RwSignal::new(0.0_f64);
    let rail_pref = RwSignal::new(None::<RailPreference>);

    #[cfg(feature = "csr")]
    {
        Effect::new(move |_| observe_frame_width(frame_ref, frame_width));
        let popstate = window_event_listener(leptos::ev::popstate, move |ev| {
            if let Some(idx) = host::read_popstate_index(&ev) {
                host.apply_popstate(idx);
            }
        });
        on_cleanup(move || popstate.remove());
    }
    #[cfg(not(feature = "csr"))]
    let _ = &frame_ref;

    let layout = Memo::new(move |_| {
        let w = frame_width.get();
        // Before ResizeObserver fires (or in non-CSR renders), default to Expanded.
        let window_class = if w <= 0.0 {
            WindowClass::Expanded
        } else {
            WindowClass::from_css_px(w)
        };
        NavLayout::resolve(window_class, NavContext::default(), rail_pref.get())
    });

    let toggle_rail = Callback::new(move |()| {
        if let Some(next) = layout.get_untracked().next_preference() {
            rail_pref.set(Some(next));
        }
    });

    let current_group = Memo::new(move |_| host.history.with(|h| h.current().group()));

    let destinations = move || {
        Group::ALL
            .into_iter()
            .map(|group| {
                (
                    NavDestination::new(
                        group.key(),
                        group.label(),
                        group.icon(),
                        format!("#admin/{}", group.scenario()),
                    ),
                    Signal::derive(move || current_group.get() == group),
                )
            })
            .collect::<Vec<_>>()
    };

    let on_navigate = Callback::new(move |key: String| {
        if let Some(group) = Group::parse(&key) {
            host.navigate_group(group);
        }
    });

    let open_system = move |ev: leptos::ev::MouseEvent| {
        if ev.button() == 0 && !ev.meta_key() && !ev.ctrl_key() && !ev.shift_key() && !ev.alt_key()
        {
            ev.prevent_default();
            host.navigate_group(Group::System);
        }
    };

    let open_home = move |ev: leptos::ev::MouseEvent| {
        if ev.button() == 0 && !ev.meta_key() && !ev.ctrl_key() && !ev.shift_key() && !ev.alt_key()
        {
            ev.prevent_default();
            host.navigate_group(Group::Members);
        }
    };

    view! {
        <div id="admin" class="vkp-adm" data-scenario=scenario>
            <FixtureControls />

            <div
                id="adm-frame"
                class="vkp-adm-frame"
                node_ref=frame_ref
                data-layout=move || layout.get().id()
            >
                <AdaptiveScaffold
                    id="adm-shell"
                    main_id="adm-main"
                    skip_label="Bỏ qua điều hướng"
                    fixed=Signal::derive(move || layout.get())
                    rail=move || view! {
                        <NavigationRail
                            id="adm-rail"
                            label="Vink Admin"
                            nav_label="Nhóm quản trị"
                            expanded=Signal::derive(move || layout.get().rail_expanded())
                            expand_label="Mở rộng thanh điều hướng"
                            collapse_label="Thu gọn thanh điều hướng"
                            on_toggle=toggle_rail
                            destinations=destinations()
                            on_navigate=on_navigate
                            brand=move || view! {
                                <a class="vkp-adm-brand" href="#admin/default" on:click=open_home>
                                    "Vink Admin"
                                </a>
                            }
                            account=move || view! {
                                <a
                                    id="adm-rail-session"
                                    class="vkp-adm-account"
                                    href="#admin/system"
                                    aria-label="Phiên quản trị — Quản trị viên mẫu"
                                    on:click=open_system
                                >
                                    <Icon name=IconName::Person />
                                    <span class="vkp-adm-account__name">{fixture::VIEWER_NAME}</span>
                                </a>
                            }
                        />
                    }
                    top_bar=move || view! {
                        <TopBar
                            brand=move || view! {
                                <a class="vkp-adm-brand" href="#admin/default" on:click=open_home>
                                    "Vink Admin"
                                </a>
                            }
                            actions=move || view! {
                                <a
                                    id="adm-top-session"
                                    class="vkp-adm-account"
                                    href="#admin/system"
                                    aria-label="Phiên quản trị"
                                    on:click=open_system
                                >
                                    <Icon name=IconName::Person />
                                </a>
                            }
                        />
                    }
                    bar=move || view! {
                        <BottomNavigation
                            id="adm-bottom"
                            label="Nhóm quản trị"
                            destinations=destinations()
                            on_navigate=on_navigate
                        />
                    }
                    overlays=|| view! { <ReauthDialog /> }
                >
                    <div
                        id="adm-main"
                        class="vkp-adm-main"
                        tabindex="-1"
                        role="region"
                        aria-label="Nội dung Vink Admin"
                        data-gate=move || match host.gate.get() {
                            Gate::Active => "active",
                            Gate::SessionExpired => "session-expired",
                            Gate::PermissionLost => "permission-lost",
                        }
                    >
                        {move || match host.gate.get() {
                            Gate::SessionExpired => {
                                let problem = Problem::new(
                                    ProblemKind::SessionExpired,
                                    "Phiên quản trị đã hết hạn",
                                    "Phiên Staff đã hết hạn hoặc bị thu hồi. Dữ liệu Staff đã được gỡ khỏi màn hình. Đăng nhập lại để tiếp tục.",
                                )
                                .with_action(RecoveryIntent::Reauthenticate, "Đăng nhập lại (mẫu)")
                                .unwrap_or_else(|_| Problem::fallback(ProblemKind::SessionExpired));
                                view! {
                                    <div id="adm-gate-expired" class="vkp-adm-gate">
                                        <StatePanel
                                            content=Signal::stored(PanelContent::from_problem(&problem))
                                            heading=HeadingLevel::H1
                                            on_recover=move |intent: RecoveryIntent| {
                                                if intent == RecoveryIntent::Reauthenticate {
                                                    host.sign_in_again();
                                                }
                                            }
                                        />
                                    </div>
                                }
                                .into_any()
                            }
                            Gate::PermissionLost => {
                                let problem = Problem::new(
                                    ProblemKind::Forbidden,
                                    "Tài khoản không còn quyền quản trị",
                                    "Tài khoản này không còn giữ ghế Admin hoặc đã bị hạn chế. Dữ liệu Staff đã được gỡ khỏi màn hình. Nếu hệ thống còn 0 ghế Admin, người vận hành cần chạy lệnh `vink-app admin add` để phục hồi.",
                                );
                                view! {
                                    <div id="adm-gate-lost" class="vkp-adm-gate">
                                        <StatePanel
                                            content=Signal::stored(PanelContent::from_problem(&problem))
                                            heading=HeadingLevel::H1
                                        >
                                            <Button
                                                id="adm-gate-reset"
                                                variant=ButtonVariant::Outlined
                                                on_press=move |_| host.reset_fixture()
                                            >"Đặt lại fixture (mẫu)"</Button>
                                        </StatePanel>
                                    </div>
                                }
                                .into_any()
                            }
                            Gate::Active => match host.history.with(|h| h.current().clone()) {
                                Route::Members => view! { <MembersPage /> }.into_any(),
                                Route::Profile(id) => view! { <ProfilePage principal_id=id /> }.into_any(),
                                Route::LastSeat(id) => view! { <LastSeatPage principal_id=id /> }.into_any(),
                                Route::Moderation => view! { <ModerationPage /> }.into_any(),
                                Route::ModerationWork(id) => view! { <WorkDetailPage work_id=id /> }.into_any(),
                                Route::ModerationAppeal(id) => view! { <AppealDetailPage appeal_id=id /> }.into_any(),
                                Route::ModerationComment(id) => view! { <CommentDetailPage comment_id=id /> }.into_any(),
                                Route::Feedback => view! { <FeedbackGroupPage /> }.into_any(),
                                Route::FeedbackDetail(id) => view! { <FeedbackDetailPage report_id=id /> }.into_any(),
                                Route::System => view! { <SystemGroupPage /> }.into_any(),
                                Route::Audit => view! { <AuditPage /> }.into_any(),
                                Route::AuditEvent(id) => view! { <AuditEventPage id=id /> }.into_any(),
                            },
                        }}
                    </div>
                </AdaptiveScaffold>
            </div>
        </div>
    }
}

#[cfg(feature = "csr")]
fn observe_frame_width(frame: NodeRef<leptos::html::Div>, width: RwSignal<f64>) {
    use wasm_bindgen::{JsCast, closure::Closure};
    let Some(el) = frame.get() else {
        return;
    };
    let measured = el.clone();
    let measure = move || {
        let _ = width.try_set(measured.client_width() as f64);
    };
    measure();
    let callback = Closure::<dyn FnMut()>::new(measure);
    if let Ok(observer) = web_sys::ResizeObserver::new(callback.as_ref().unchecked_ref()) {
        observer.observe(&el);
        let stored = StoredValue::new_local(Some((observer, callback)));
        on_cleanup(move || {
            if let Some((observer, _)) = stored.try_update_value(Option::take).flatten() {
                observer.disconnect();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_admin_scenario_renders_without_duplicate_ids() {
        for scenario in ENTRY.scenarios {
            let html = Owner::new().with(|| specimen(ENTRY.id, scenario.id).unwrap().to_html());
            assert!(
                html.contains(&format!("data-scenario=\"{}\"", scenario.id)),
                "{}",
                scenario.id
            );
            let mut ids: Vec<&str> = html
                .split(" id=\"")
                .skip(1)
                .filter_map(|rest| rest.split('"').next())
                .collect();
            ids.sort_unstable();
            let dups: Vec<&str> = ids
                .windows(2)
                .filter_map(|w| (w[0] == w[1]).then_some(w[0]))
                .collect();
            assert!(
                dups.is_empty(),
                "duplicate ids in scenario {}: {dups:?}",
                scenario.id
            );
        }
    }
}
