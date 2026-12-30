//! Worker-only code delivery over Resend HTTPS or a private local outbox.
//! The challenge and delivery intent are committed before either transport runs.
//! Errors are reduced to a category and numeric status; no provider text is retained.

use std::future::Future;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::email_code::{Code, EmailAddress};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecurityEvent {
    Enabled,
    Rotated,
    Disabled,
    Used,
    Regenerated,
    Requested,
    Reminder,
    Cancelled,
    Completed,
    OperatorRemoved,
}
impl SecurityEvent {
    pub(crate) fn parse(event: &str) -> Option<Self> {
        Some(match event {
            "enabled" => Self::Enabled,
            "rotated" => Self::Rotated,
            "disabled" => Self::Disabled,
            "used" => Self::Used,
            "regenerated" => Self::Regenerated,
            "recovery_requested" => Self::Requested,
            "recovery_reminder" => Self::Reminder,
            "recovery_cancelled" => Self::Cancelled,
            "recovery_completed" => Self::Completed,
            "operator_removed" => Self::OperatorRemoved,
            _ => return None,
        })
    }
    fn label(self) -> &'static str {
        match self {
            Self::Enabled => "factor_enabled",
            Self::Rotated => "factor_rotated",
            Self::Disabled => "factor_disabled",
            Self::Used => "recovery_used",
            Self::Regenerated => "recovery_regenerated",
            Self::Requested => "recovery_requested",
            Self::Reminder => "recovery_reminder",
            Self::Cancelled => "recovery_cancelled",
            Self::Completed => "recovery_completed",
            Self::OperatorRemoved => "operator_removed",
        }
    }
    fn text(self) -> &'static str {
        match self {
            Self::Requested => {
                "Có yêu cầu gỡ xác thực hai bước cho tài khoản Vink của bạn. Sau 7 ngày chờ, người yêu cầu phải xác minh lại trong 7 ngày tiếp theo."
            }
            Self::Reminder => {
                "Sắp hết thời gian chờ gỡ xác thực hai bước. Vink sẽ yêu cầu đăng nhập bước một và mã email mới trước khi gỡ."
            }
            Self::Cancelled => "Yêu cầu khôi phục xác thực hai bước đã bị hủy.",
            Self::Completed => {
                "Đã gỡ xác thực hai bước và đăng xuất mọi thiết bị. Hãy đăng nhập lại và thiết lập ngay ứng dụng xác thực mới."
            }
            Self::OperatorRemoved => {
                "Người vận hành đã gỡ xác thực hai bước và đăng xuất mọi thiết bị. Hãy đăng nhập lại và thiết lập ngay ứng dụng xác thực mới."
            }
            Self::Enabled => "Bạn đã bật xác thực hai bước.",
            Self::Rotated => "Bạn đã đổi ứng dụng xác thực.",
            Self::Disabled => "Bạn đã tắt xác thực hai bước.",
            Self::Used => "Một mã dự phòng vừa được sử dụng.",
            Self::Regenerated => "Bạn đã tạo bộ mã dự phòng mới. Bộ cũ đã hết hiệu lực.",
        }
    }
}

mod resend;
pub use resend::{Resend, ResendSettings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Management,
    FactorRecovery,
    Notice(SecurityEvent),
    SignIn,
    ChangeEmail,
    /// Proof for creating a new account with a password.
    RegisterPassword,
    ResetPassword,
    DeleteAccount,
    /// Second factor of a Staff sign-in (#747 Q14), mailed only after the password verified.
    StaffSignIn,
    /// Mailbox proof before creating a new account from Google sign-in on a third-party mailbox.
    GoogleSignUp,
    /// Mailbox proof before linking a Google account to an existing Vink account.
    GoogleLink,
    /// `vink-identity mail test`: proves the transport end to end. Never stored (the outbox
    /// schema accepts only the code purposes) and its text contains no usable code.
    TransportCheck,
}

impl Purpose {
    pub fn label(self) -> &'static str {
        match self {
            Purpose::Management => "factor_management",
            Purpose::FactorRecovery => "factor_recovery",
            Purpose::Notice(event) => event.label(),
            Purpose::SignIn => "sign_in",
            Purpose::ChangeEmail => "change_email",
            Purpose::RegisterPassword => "register_password",
            Purpose::ResetPassword => "reset_password",
            Purpose::DeleteAccount => "delete_account",
            Purpose::StaffSignIn => "staff_sign_in",
            Purpose::GoogleSignUp => "google_sign_up",
            Purpose::GoogleLink => "google_link",
            Purpose::TransportCheck => "transport_check",
        }
    }

    pub(crate) fn from_label(label: &str) -> Option<Self> {
        match label {
            "factor_recovery" => Some(Purpose::FactorRecovery),
            "factor_management" => Some(Purpose::Management),
            "sign_in" => Some(Purpose::SignIn),
            "change_email" => Some(Purpose::ChangeEmail),
            "register_password" => Some(Purpose::RegisterPassword),
            "reset_password" => Some(Purpose::ResetPassword),
            "delete_account" => Some(Purpose::DeleteAccount),
            "staff_sign_in" => Some(Purpose::StaffSignIn),
            "google_sign_up" => Some(Purpose::GoogleSignUp),
            "google_link" => Some(Purpose::GoogleLink),
            _ => None,
        }
    }
}

/// One code to deliver. `delivery` is the challenge id, which is not a secret on its own.
#[derive(Debug, Clone)]
pub struct Message {
    pub cancellation: Option<(String, crate::credential::ChallengeHandle)>,
    pub delivery: Uuid,
    pub to: EmailAddress,
    pub code: Code,
    pub purpose: Purpose,
    pub expires_at: OffsetDateTime,
}

/// Why a transport did not accept a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Timeout,
    Connect,
    Tls,
    /// A retryable response, or a local condition worth retrying.
    Transient {
        status: Option<u16>,
    },
    /// Provider requested a minimum delay before another attempt.
    ProviderRetry {
        status: u16,
        after: Duration,
    },
    /// Definitive provider refusal, such as an invalid payload or credential.
    Permanent {
        status: Option<u16>,
    },
    /// Local configuration became unusable (e.g. key file rotation).
    Configuration,
}

impl Failure {
    pub fn label(self) -> &'static str {
        match self {
            Failure::Timeout => "timeout",
            Failure::Connect => "connect",
            Failure::Tls => "tls",
            Failure::Transient { .. } | Failure::ProviderRetry { .. } => "transient",
            Failure::Permanent { .. } => "permanent",
            Failure::Configuration => "configuration",
        }
    }

    pub fn status(self) -> Option<u16> {
        match self {
            Failure::Transient { status } | Failure::Permanent { status } => status,
            Failure::ProviderRetry { status, .. } => Some(status),
            _ => None,
        }
    }

    /// Only a definitive refusal ends a delivery before its attempts or its code run out.
    pub(crate) fn is_permanent(self) -> bool {
        matches!(self, Failure::Permanent { .. })
    }
}

/// Subject and plain-text body in Vietnamese. The code appears only in the body.
pub(crate) fn render(message: &Message) -> (String, String) {
    let action = match message.purpose {
        Purpose::FactorRecovery => "xác minh yêu cầu gỡ xác thực hai bước trên Vink",
        Purpose::Management => "quản lý xác thực hai bước trên Vink",
        Purpose::Notice(event) => {
            if let Some((origin, key)) = &message.cancellation {
                return (
                    "Yêu cầu khôi phục xác thực hai bước trên Vink".into(),
                    format!(
                        "{}\n\nNếu bạn không yêu cầu, hãy mở liên kết sau và xác nhận hủy ngay. Chỉ mở liên kết sẽ không hủy.\n{origin}/account/two-factor/recovery#{}\n",
                        event.text(),
                        key.encode()
                    ),
                );
            }
            return (
                "Thông báo bảo mật Vink".into(),
                format!(
                    "{} Nếu bạn không thực hiện thao tác này, hãy kiểm tra bảo mật tài khoản ngay.",
                    event.text()
                ),
            );
        }
        Purpose::SignIn => "đăng nhập Vink",
        Purpose::ChangeEmail => "xác nhận địa chỉ email mới cho tài khoản Vink",
        Purpose::RegisterPassword => "tạo tài khoản Vink",
        Purpose::ResetPassword => "đặt lại mật khẩu Vink",
        Purpose::DeleteAccount => "xác nhận xóa vĩnh viễn tài khoản Vink",
        Purpose::StaffSignIn => "đăng nhập Vink Admin",
        Purpose::GoogleSignUp => "tạo tài khoản Vink bằng Google",
        Purpose::GoogleLink => "liên kết Google với tài khoản Vink đang có",
        Purpose::TransportCheck => {
            return (
                "Vink: thư kiểm tra đường gửi".into(),
                "Đây là thư kiểm tra đường gửi thư của Vink do người vận hành yêu cầu.\n\
                 Thư không chứa mã và không cần làm gì.\n\n\
                 Vink — thư tự động, vui lòng không trả lời.\n"
                    .into(),
            );
        }
    };
    let subject = format!("Mã {action}");
    let ignore = match message.purpose {
        Purpose::FactorRecovery => {
            "Không chia sẻ mã. Nếu bạn không yêu cầu, hãy kiểm tra bảo mật tài khoản ngay."
        }
        Purpose::ResetPassword => {
            "Nếu bạn không yêu cầu đặt lại mật khẩu, hãy bỏ qua thư và giữ riêng mã này."
        }
        Purpose::DeleteAccount => {
            "Nếu bạn không yêu cầu xóa tài khoản, hãy bỏ qua thư và giữ riêng mã này."
        }
        Purpose::RegisterPassword | Purpose::GoogleSignUp => {
            "Nếu bạn không yêu cầu mã này, hãy bỏ qua thư; tài khoản sẽ chỉ được tạo sau khi xác minh."
        }
        Purpose::GoogleLink => {
            "Nếu bạn không yêu cầu mã này, hãy bỏ qua thư; tài khoản Google sẽ không được liên kết nếu không có mã."
        }
        Purpose::StaffSignIn => {
            "Mã này chỉ được gửi sau khi mật khẩu của bạn được nhập đúng. Nếu không phải bạn, hãy đổi mật khẩu ngay và giữ riêng mã này."
        }
        _ => {
            "Nếu bạn không yêu cầu mã này, hãy bỏ qua thư; không ai đăng nhập được nếu không có mã."
        }
    };
    let body = format!(
        "Mã {action} của bạn là {code}.\n\n\
         Mã chỉ dùng được một lần, trên trình duyệt hoặc ứng dụng vừa yêu cầu, và hết hạn sau 10 phút.\n\
         {ignore}\n\n\
         Vink — thư tự động, vui lòng không trả lời.\n",
        code = message.code.expose(),
    );
    (subject, body)
}

pub type SendFuture<'a> = Pin<Box<dyn Future<Output = Result<(), Failure>> + Send + 'a>>;

/// One way of handing a rendered message to the outside world. Implementations reduce every
/// failure to a [`Failure`] (never provider text) and must tolerate the same message twice
/// (delivery is at least once).
pub trait MailSender: Send + Sync + 'static {
    /// Reported by readiness and logs (`local_outbox`, `resend_api`).
    fn label(&self) -> &'static str;
    /// Digest of the exact provider payload, if this transport needs stable cross-process retries.
    fn payload_fingerprint(&self, _message: &Message) -> Option<[u8; 32]> {
        None
    }
    fn send<'a>(&'a self, message: &'a Message) -> SendFuture<'a>;
}

/// The sender the worker uses; any [`MailSender`].
pub type Transport = Arc<dyn MailSender>;

impl MailSender for LocalOutbox {
    fn label(&self) -> &'static str {
        "local_outbox"
    }

    fn send<'a>(&'a self, message: &'a Message) -> SendFuture<'a> {
        Box::pin(std::future::ready(self.deliver(message)))
    }
}

/// Writes each message to `<dir>/<challenge id>.txt`.
#[derive(Debug, Clone)]
pub struct LocalOutbox {
    dir: PathBuf,
}

impl LocalOutbox {
    /// The directory must exist and grant nothing to group or others (`chmod 700`): messages
    /// contain live codes.
    pub fn open(dir: &Path) -> Result<Self, String> {
        let meta = std::fs::metadata(dir)
            .map_err(|_| format!("directory {} does not exist", dir.display()))?;
        if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
            return Err(format!(
                "{} must be a directory without group or other access (chmod 700)",
                dir.display()
            ));
        }
        Ok(Self {
            dir: dir.to_path_buf(),
        })
    }

    // Only expose a complete file, even after a crash between write and acknowledgement.
    fn publish_notice(&self, path: &Path, text: &str) -> Result<(), Failure> {
        let temp = self.dir.join(format!(".{}.tmp", Uuid::now_v7().simple()));
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .mode(0o600)
            .write(true)
            .open(&temp)
            .map_err(|_| Failure::Transient { status: None })?;
        let result = file
            .write_all(text.as_bytes())
            .and_then(|()| file.sync_all())
            .and_then(|()| std::fs::hard_link(&temp, path));
        let _ = std::fs::remove_file(temp);
        match result {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
            Err(_) => Err(Failure::Transient { status: None }),
        }
    }

    /// Idempotent per challenge: a repeated delivery (at-least-once) finds the file already
    /// written and succeeds without touching it.
    pub(crate) fn deliver(&self, message: &Message) -> Result<(), Failure> {
        let (subject, body) = render(message);
        let path = self.dir.join(format!("{}.txt", message.delivery.simple()));
        if let Purpose::Notice(event) = message.purpose {
            let text = format!(
                "To: {}\nSubject: {subject}\nX-Vink-Purpose: {}\n\n{body}",
                message.to.as_str(),
                event.label()
            );
            return self.publish_notice(&path, &text);
        }
        let expires = message
            .expires_at
            .format(&Rfc3339)
            .map_err(|_| Failure::Configuration)?;
        let text = format!(
            "To: {to}\nSubject: {subject}\nX-Vink-Purpose: {purpose}\nX-Vink-Expires-At: {expires}\nX-Vink-Code: {code}\n\n{body}",
            to = message.to.as_str(),
            purpose = message.purpose.label(),
            code = message.code.expose(),
        );
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => return Ok(()),
            Err(_) => return Err(Failure::Transient { status: None }),
        };
        // No fsync: a message lost in a crash only means the person asks for a new code.
        file.write_all(text.as_bytes())
            .map_err(|_| Failure::Transient { status: None })
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::MetadataExt;

    use super::*;

    fn scratch(name: &str, mode: u32) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vink-outbox-{name}-{}", Uuid::now_v7()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
        dir
    }

    fn message(code: &str) -> Message {
        Message {
            cancellation: None,
            delivery: Uuid::now_v7(),
            to: EmailAddress::parse("nguoi.viet@vi-du.vn").unwrap(),
            code: Code::parse(code).unwrap(),
            purpose: Purpose::SignIn,
            expires_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn the_outbox_is_private_and_idempotent_per_challenge() {
        assert!(LocalOutbox::open(Path::new("/nonexistent/vink-outbox")).is_err());
        let open = scratch("open", 0o750);
        assert!(LocalOutbox::open(&open).is_err());
        let dir = scratch("private", 0o700);
        let outbox = LocalOutbox::open(&dir).unwrap();
        let first = message("012345");
        outbox.deliver(&first).unwrap();
        let path = dir.join(format!("{}.txt", first.delivery.simple()));
        assert_eq!(std::fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("X-Vink-Code: 012345"), "{text}");
        assert!(
            text.contains("Mã đăng nhập Vink của bạn là 012345"),
            "{text}"
        );
        // A duplicate delivery of the same challenge succeeds and leaves the message intact.
        let mut duplicate = first.clone();
        duplicate.code = Code::parse("999999").unwrap();
        outbox.deliver(&duplicate).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&open).unwrap();
    }

    #[test]
    fn google_sign_up_and_google_link_emails_are_distinct_for_the_mailbox_owner() {
        let mut sign_up = message("112233");
        sign_up.purpose = Purpose::GoogleSignUp;
        let mut link = message("445566");
        link.purpose = Purpose::GoogleLink;

        assert_eq!(
            Purpose::from_label("google_sign_up"),
            Some(Purpose::GoogleSignUp)
        );
        assert_eq!(
            Purpose::from_label("google_link"),
            Some(Purpose::GoogleLink)
        );

        let (sub_up, body_up) = render(&sign_up);
        let (sub_link, body_link) = render(&link);
        assert_ne!(sub_up, sub_link);
        assert!(sub_up.contains("tạo tài khoản"), "{sub_up}");
        assert!(body_up.contains("112233") && !sub_up.contains("112233"));
        assert!(
            sub_link.contains("liên kết Google với tài khoản Vink đang có"),
            "{sub_link}"
        );
        assert!(body_link.contains("445566") && !sub_link.contains("445566"));
    }
}
