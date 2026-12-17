//! Web Push on this browser (#940). The browser grants permission; Vink records the opt-in.
//! This model derives what the switch may show from both facts, without storing either.
use leptos::prelude::*;
use vink_ui::{Button, ButtonVariant, Switch};

use super::Notifications;

pub(super) const SERVICE_WORKER_PATH: &str = "/vink-service-worker.js";
pub(super) const SERVICE_WORKER_SCOPE: &str = "/";
pub(super) const SWITCH: &str = "device-push-switch";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Support {
    /// Not inspected yet (server render and the first browser frame).
    #[default]
    Unknown,
    Unsupported,
    /// iOS/iPadOS exposes Web Push only to a Home Screen web app.
    NeedsHomeScreen,
    Available,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Permission {
    #[default]
    Default,
    Granted,
    Denied,
}

/// Registration capability of this environment. `Unknown` until a config is read: a device
/// without a local subscription reads none before the member asks to enable push.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Capability {
    #[default]
    Unknown,
    Available,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Snapshot {
    pub support: Support,
    pub permission: Permission,
    pub capability: Capability,
    /// The Notifications binding readable by the current session is active.
    pub binding_active: bool,
    /// The browser holds a push subscription for the Product registration.
    pub subscribed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Busy {
    Reading,
    Enabling,
    Disabling,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Problem {
    Offline,
    Network,
    /// The permission prompt closed without a choice.
    Dismissed,
    /// The browser could not create or read a subscription.
    Subscribe,
    /// The binding, key or scope changed under the command.
    Changed,
    Quota,
    Session,
    Unavailable,
    Rejected,
}

impl Problem {
    pub(super) fn from_response(status: u16, code: &str) -> Self {
        match (status, code) {
            (401 | 403, _) => Self::Session,
            (409, _) | (422, "push_scope_mismatch") => Self::Changed,
            (429, _) => Self::Quota,
            (503, _) => Self::Unavailable,
            _ => Self::Rejected,
        }
    }

    fn message(self) -> &'static str {
        match self {
            Self::Offline => "Chưa có kết nối mạng. Thử lại khi có mạng.",
            Self::Network => "Chưa liên lạc được với Vink. Thông báo trên thiết bị chưa thay đổi.",
            Self::Dismissed => {
                "Chưa có quyền thông báo. Thử bật lại. Nếu không thấy lời nhắc, hãy cho phép thông báo trong cài đặt trang web của trình duyệt."
            }
            Self::Subscribe => "Trình duyệt chưa tạo được đăng ký thông báo. Thử lại sau.",
            Self::Changed => "Trạng thái trên thiết bị vừa thay đổi. Thử lại.",
            Self::Quota => {
                "Tài khoản đã bật thông báo trên nhiều thiết bị nhất có thể. Tắt trên một thiết bị khác rồi thử lại."
            }
            Self::Session => "Phiên đăng nhập đã thay đổi. Kiểm tra lại phiên rồi thử lại.",
            Self::Unavailable => {
                "Vink tạm chưa nhận đăng ký thông báo. Hộp thư vẫn hoạt động như thường."
            }
            Self::Rejected => "Vink chưa ghi nhận thay đổi. Vui lòng thử lại.",
        }
    }
}

/// What the switch renders. `checked` only follows a binding Vink has acknowledged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct View {
    pub checked: bool,
    pub recheck: bool,
    pub enabled: bool,
    pub status: &'static str,
    pub guide: Option<&'static str>,
}

const OFF: &str = "Báo trên thiết bị này khi có thông báo mới, kể cả lúc đã đóng Vink. Hộp thư vẫn hoạt động khi tắt.";
const ON: &str = "Đang bật trên trình duyệt này. Màn khóa chỉ hiện “Bạn có thông báo mới”.";
const ON_BLOCKED: &str = "Trình duyệt đang chặn thông báo nên thiết bị này không hiện được. Tắt tại đây, hoặc cho phép lại trong cài đặt trang web của trình duyệt.";
const DENIED: &str = "Trình duyệt đang chặn thông báo của Vink. Cho phép trong cài đặt trang web của trình duyệt, rồi bật lại.";
const UNSUPPORTED: &str = "Trình duyệt này chưa hỗ trợ thông báo đẩy. Hãy thử trình duyệt khác hoặc mở Hộp thư để đọc thông báo.";
const HOME_SCREEN: &str = "Trên iPhone và iPad, mở Vink từ Màn hình chính để bật thông báo.";
const HOME_SCREEN_GUIDE: &str =
    "Trong Safari, chạm Chia sẻ, chọn “Thêm vào MH chính”, rồi mở Vink từ biểu tượng mới.";

impl Snapshot {
    pub(super) fn on(self) -> bool {
        self.binding_active && self.subscribed
    }

    pub(super) fn view(self, busy: Option<Busy>, problem: Option<Problem>) -> View {
        let on = self.on();
        let can_enable = self.support == Support::Available
            && self.permission != Permission::Denied
            && self.capability != Capability::Unavailable;
        let enabled = busy.is_none() && (on || can_enable);
        let mut guide = None;
        let status = match (busy, problem) {
            (Some(Busy::Reading), _) => "Đang kiểm tra trình duyệt…",
            (Some(Busy::Enabling), _) => "Đang bật…",
            (Some(Busy::Disabling), _) => "Đang tắt…",
            (None, _) if !on && self.support == Support::NeedsHomeScreen => {
                guide = Some(HOME_SCREEN_GUIDE);
                HOME_SCREEN
            }
            (None, _) if !on && self.support == Support::Unsupported => UNSUPPORTED,
            (None, _) if !on && self.support == Support::Unknown => "Đang kiểm tra trình duyệt…",
            (None, _) if !on && self.permission == Permission::Denied => DENIED,
            (None, _) if !on && self.capability == Capability::Unavailable => {
                Problem::Unavailable.message()
            }
            (None, Some(Problem::Dismissed)) if !on && self.permission == Permission::Default => {
                Problem::Dismissed.message()
            }
            (None, Some(error)) if error != Problem::Dismissed => error.message(),
            (None, _) if on && self.permission == Permission::Denied => ON_BLOCKED,
            (None, _) if on => ON,
            (None, _) => OFF,
        };
        View {
            checked: on,
            recheck: self.support == Support::Available
                && (self.permission == Permission::Denied
                    || (!on && self.capability == Capability::Unavailable)
                    || (!on
                        && self.permission == Permission::Default
                        && problem == Some(Problem::Dismissed))),
            enabled: enabled && self.support != Support::Unknown,
            status,
            guide,
        }
    }
}

/// The device switch in Cài đặt → Thông báo (#1152). The inbox keeps its list first and no
/// longer hosts this control. Server render and hydration both start at `Unknown`; mounting
/// reads the browser and never asks for permission.
#[component]
fn DevicePush(owner: Notifications) -> impl IntoView {
    let snapshot = RwSignal::new(Snapshot::default());
    let busy = RwSignal::new(None::<Busy>);
    let problem = RwSignal::new(None::<Problem>);
    #[cfg(feature = "browser")]
    let device = super::device_browser::Device::connect(owner.session, snapshot, busy, problem);
    #[cfg(not(feature = "browser"))]
    let _ = owner;
    let view = Memo::new(move |_| snapshot.get().view(busy.get(), problem.get()));
    let on_change = Callback::new(move |enable: bool| {
        #[cfg(feature = "browser")]
        if enable {
            device.enable();
        } else {
            device.disable();
        }
        #[cfg(not(feature = "browser"))]
        let _ = enable;
    });
    view! {
        <div class="vk-notif-device">
            <Switch id=SWITCH label="Thông báo đẩy trên thiết bị này"
                checked=Signal::derive(move || view.with(|view| view.checked))
                disabled=Signal::derive(move || view.with(|view| !view.enabled))
                on_change />
            <p id="device-push-status" class="vk-notif-device__status" role="status"
                aria-busy=move || busy.get().is_some().to_string()>
                {move || view.with(|view| view.status)}
            </p>
            {move || view.with(|view| view.guide).map(|guide| view! {
                <p class="vk-notif-device__guide">{guide}</p>
            })}
            <Show when=move || view.with(|v| v.recheck)>
                <Button id="device-push-recheck" variant=ButtonVariant::Text on_press=move |_| {
                    #[cfg(feature = "browser")]
                    device.recheck();
                }>"Kiểm tra lại"</Button>
            </Show>
        </div>
    }
}

/// Cài đặt → Thông báo: the only place a member turns Web Push on or off for this browser.
/// Rendered only while the session has a Notifications scope, so a guest or a session without
/// the scope never mounts the browser bridge.
#[component]
pub(crate) fn NotificationSettings() -> impl IntoView {
    let owner = Notifications::current();
    view! {
        <Show when=move || owner.available()>
            <section id="notification-settings" class="vk-notif-settings grid min-w-0 gap-vk-2"
                aria-labelledby="notification-settings-title">
                <vink_ui::Heading id="notification-settings-title" level=vink_ui::HeadingLevel::H2
                    role=vink_ui::TypeRole::Title class:vk-account-setting-row=true>
                    <vink_ui::Icon name=vink_ui::IconName::NotificationsNone />
                    "Thông báo"
                </vink_ui::Heading>
                <DevicePush owner />
            </section>
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn available() -> Snapshot {
        Snapshot {
            support: Support::Available,
            ..Snapshot::default()
        }
    }

    #[test]
    fn the_switch_is_on_only_for_an_acknowledged_binding_with_a_local_subscription() {
        let granted = Snapshot {
            permission: Permission::Granted,
            ..available()
        };
        assert!(
            !granted.view(None, None).checked,
            "permission alone is not an opt-in"
        );
        let subscribed_for_someone_else = Snapshot {
            subscribed: true,
            ..granted
        };
        assert!(!subscribed_for_someone_else.view(None, None).checked);
        let lost_subscription = Snapshot {
            binding_active: true,
            ..granted
        };
        assert!(!lost_subscription.view(None, None).checked);
        let on = Snapshot {
            binding_active: true,
            subscribed: true,
            ..granted
        };
        assert_eq!(on.view(None, None).status, ON);
        assert!(on.view(None, None).checked && on.view(None, None).enabled);
    }

    #[test]
    fn a_failed_enable_never_reads_as_on() {
        let attempt = Snapshot {
            permission: Permission::Granted,
            subscribed: true,
            ..available()
        };
        for problem in [
            Problem::Network,
            Problem::Rejected,
            Problem::Changed,
            Problem::Quota,
            Problem::Unavailable,
        ] {
            let view = attempt.view(None, Some(problem));
            assert!(!view.checked, "{problem:?}");
            assert_eq!(view.status, problem.message());
        }
    }

    #[test]
    fn blocked_states_disable_enabling_but_keep_turning_off_available() {
        let denied = Snapshot {
            permission: Permission::Denied,
            ..available()
        };
        assert!(!denied.view(None, None).enabled);
        assert_eq!(denied.view(None, None).status, DENIED);
        let denied_but_bound = Snapshot {
            binding_active: true,
            subscribed: true,
            ..denied
        };
        assert!(denied_but_bound.view(None, None).enabled);
        assert_eq!(denied_but_bound.view(None, None).status, ON_BLOCKED);
        let closed = Snapshot {
            capability: Capability::Unavailable,
            ..available()
        };
        assert!(!closed.view(None, None).enabled);
        let closed_but_bound = Snapshot {
            binding_active: true,
            subscribed: true,
            ..closed
        };
        assert!(closed_but_bound.view(None, None).enabled);
    }

    #[test]
    fn unsupported_and_home_screen_states_explain_without_a_switch_action() {
        let unsupported = Snapshot {
            support: Support::Unsupported,
            ..Snapshot::default()
        };
        assert!(!unsupported.view(None, None).enabled);
        assert_eq!(unsupported.view(None, None).status, UNSUPPORTED);
        let ios = Snapshot {
            support: Support::NeedsHomeScreen,
            ..Snapshot::default()
        };
        let view = ios.view(None, None);
        assert!(!view.enabled);
        assert_eq!(view.guide, Some(HOME_SCREEN_GUIDE));
        let server = Snapshot::default().view(None, None);
        assert!(!server.enabled && !server.checked);
    }

    #[test]
    fn dismissed_only_explains_an_actionable_default_permission() {
        let dismissed = Some(Problem::Dismissed);
        let default = available().view(None, dismissed);
        assert!(default.enabled && !default.checked && default.recheck);
        assert_eq!(default.status, Problem::Dismissed.message());
        for snapshot in [
            Snapshot {
                permission: Permission::Denied,
                ..available()
            },
            Snapshot {
                permission: Permission::Granted,
                ..available()
            },
            Snapshot {
                support: Support::NeedsHomeScreen,
                ..available()
            },
            Snapshot {
                support: Support::Unsupported,
                ..available()
            },
            Snapshot {
                capability: Capability::Unavailable,
                ..available()
            },
        ] {
            assert_eq!(snapshot.view(None, dismissed), snapshot.view(None, None));
        }
    }

    #[test]
    fn busy_states_lock_the_switch() {
        let on = Snapshot {
            permission: Permission::Granted,
            binding_active: true,
            subscribed: true,
            ..available()
        };
        for busy in [Busy::Reading, Busy::Enabling, Busy::Disabling] {
            assert!(!on.view(Some(busy), None).enabled);
        }
    }

    #[test]
    fn responses_map_to_one_recovery_each() {
        assert_eq!(
            Problem::from_response(401, "unauthenticated"),
            Problem::Session
        );
        assert_eq!(Problem::from_response(403, "forbidden"), Problem::Session);
        for code in [
            "push_binding_changed",
            "push_vapid_version_mismatch",
            "push_subscription_conflict",
        ] {
            assert_eq!(Problem::from_response(409, code), Problem::Changed);
        }
        assert_eq!(
            Problem::from_response(422, "push_scope_mismatch"),
            Problem::Changed
        );
        assert_eq!(
            Problem::from_response(429, "push_quota_exceeded"),
            Problem::Quota
        );
        assert_eq!(
            Problem::from_response(503, "push_unavailable"),
            Problem::Unavailable
        );
        assert_eq!(
            Problem::from_response(422, "idempotency_key_reused"),
            Problem::Rejected
        );
    }
}
