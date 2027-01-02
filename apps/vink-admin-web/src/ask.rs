//! What a confirmation dialog of Vink Admin asks (#1353): its title, the consequence, and who
//! will read the words typed into it. Copy only, no DOM: every dialog projects one [`Ask`].
//!
//! A field is a message (“Lời nhắn gửi …”) only where the App shows that text to the person
//! named. Everything else is an internal reason: the audit keeps it, nobody else reads it.

/// Longest reason of a work or appeal decision, and of a report's conclusion (`DecisionReason`).
pub const MAX_DECISION_REASON: usize = 240;

/// Longest reason of a comment decision (`ModerationReason`).
pub const MAX_COMMENT_REASON: usize = 500;

/// Longest note of a member or seat change (`GrantNote` in `services/vink-app`).
pub const MAX_GRANT_NOTE: usize = 200;

/// Why a bot's profile has no Moderator or seat card, and why the App refuses to give it one.
pub const BOT_HOLDS_NO_ROLE: &str = "Bot không thể làm Moderator hoặc giữ ghế Admin.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    RejectComment,
    HideComment,
    RestoreComment,
    RemoveComment,
    Unpublish,
    CorrectToApproved,
    CorrectToRejected,
    /// Holds the display name of the reviewer who loses the case, when someone holds it.
    TakeOver(Option<String>),
    Release,
    UpholdAppeal,
    ReverseAppeal,
    PauseAutomation,
    ResumeAutomation,
    ReviewPolicy,
    Appoint(String),
    /// Extends an appointment that ends. The App never shortens one, so an indefinite
    /// appointment has no such dialog.
    Renew(String),
    RevokeModerator(String),
    AddSeat(String),
    RemoveSeat {
        name: String,
        own: bool,
    },
}

/// Who reads the text of a dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reader {
    CommentWriter,
    WorkAuthor,
    AdminsOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    pub reader: Reader,
    pub max: usize,
    /// `ModerationReason` keeps line breaks; `DecisionReason` and `GrantNote` are one line.
    pub multiline: bool,
}

impl Field {
    const fn new(reader: Reader, max: usize) -> Self {
        Self {
            reader,
            max,
            multiline: max == MAX_COMMENT_REASON,
        }
    }

    pub const fn label(self) -> &'static str {
        match self.reader {
            Reader::CommentWriter => "Lời nhắn gửi người viết",
            Reader::WorkAuthor => "Lời nhắn gửi tác giả",
            Reader::AdminsOnly => "Lý do nội bộ",
        }
    }

    pub fn count(self, raw: &str) -> String {
        format!("{}/{}", raw.trim().chars().count(), self.max)
    }

    /// The rule the App applies, so a refused text is caught before it is sent.
    pub fn error(self, raw: &str) -> Option<String> {
        let normalized = raw.replace("\r\n", "\n");
        let text = normalized.trim();
        if text.is_empty() {
            return Some(match self.reader {
                Reader::AdminsOnly => "Nhập lý do.".into(),
                Reader::CommentWriter | Reader::WorkAuthor => "Nhập lời nhắn.".into(),
            });
        }
        if text.chars().count() > self.max {
            return Some(format!("Tối đa {} ký tự.", self.max));
        }
        if text
            .chars()
            .any(|c| c.is_control() && !(self.multiline && c == '\n'))
        {
            return Some(if self.multiline {
                "Bỏ ký tự điều khiển.".into()
            } else {
                "Chỉ viết một dòng.".into()
            });
        }
        None
    }
}

/// The `DecisionReason::parse` rule of `services/vink-app` for a reason written on the page itself;
/// a dialog says it through [`Field::error`].
pub fn decision_reason_error(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Some("Nhập lý do để lưu vào lịch sử kiểm duyệt.");
    }
    if trimmed.chars().count() > MAX_DECISION_REASON {
        return Some("Lý do tối đa 240 ký tự.");
    }
    if trimmed.chars().any(char::is_control) {
        return Some("Lý do phải nằm trên một dòng và không chứa ký tự điều khiển.");
    }
    None
}

/// The message an appeal decision sends to the author, written on the page before confirming.
pub const APPEAL_MESSAGE: Field = Field::new(Reader::WorkAuthor, MAX_DECISION_REASON);

/// Every automation change carries the same internal reason.
pub const AUTOMATION_REASON: Field = Field::new(Reader::AdminsOnly, MAX_DECISION_REASON);

impl Ask {
    /// Stable name for the draft store and for tests.
    pub const fn key(&self) -> &'static str {
        match self {
            Self::RejectComment => "comment-reject",
            Self::HideComment => "comment-hide",
            Self::RestoreComment => "comment-restore",
            Self::RemoveComment => "comment-remove",
            Self::Unpublish => "unpublish",
            Self::CorrectToApproved => "correct-approved",
            Self::CorrectToRejected => "correct-rejected",
            Self::TakeOver(_) => "takeover",
            Self::Release => "release",
            Self::UpholdAppeal => "appeal-uphold",
            Self::ReverseAppeal => "appeal-reverse",
            Self::PauseAutomation => "automation-pause",
            Self::ResumeAutomation => "automation-resume",
            Self::ReviewPolicy => "automation-policy",
            Self::Appoint(_) => "appoint",
            Self::Renew(_) => "renew",
            Self::RevokeModerator(_) => "revoke-moderator",
            Self::AddSeat(_) => "add-seat",
            Self::RemoveSeat { .. } => "remove-seat",
        }
    }

    pub fn title(&self) -> String {
        match self {
            Self::RejectComment => "Từ chối nhận xét này?".into(),
            Self::HideComment => "Ẩn nhận xét này?".into(),
            Self::RestoreComment => "Khôi phục nhận xét này?".into(),
            Self::RemoveComment => "Gỡ bỏ nhận xét này?".into(),
            Self::Unpublish => "Thu hồi bản đang công khai?".into(),
            Self::CorrectToApproved => "Đổi quyết định thành duyệt?".into(),
            Self::CorrectToRejected => "Đổi quyết định thành từ chối?".into(),
            Self::TakeOver(_) => "Tiếp quản bài này?".into(),
            Self::Release => "Thôi duyệt bài này?".into(),
            Self::UpholdAppeal => "Giữ nguyên quyết định?".into(),
            Self::ReverseAppeal => "Đảo quyết định?".into(),
            Self::PauseAutomation => "Dừng tự động duyệt?".into(),
            Self::ResumeAutomation => "Chạy lại tự động duyệt?".into(),
            Self::ReviewPolicy => "Đổi chế độ duyệt tác phẩm".into(),
            Self::Appoint(name) => format!("Bổ nhiệm {name} làm Moderator?"),
            Self::Renew(name) => format!("Gia hạn quyền Moderator của {name}?"),
            Self::RevokeModerator(name) => format!("Thu hồi quyền Moderator của {name}?"),
            Self::AddSeat(name) => format!("Cấp ghế Admin cho {name}?"),
            Self::RemoveSeat { name, .. } => format!("Thu hồi ghế Admin của {name}?"),
        }
    }

    /// The action as a noun phrase, shown while the person signs in again for it.
    pub fn task(&self) -> String {
        self.title().trim_end_matches('?').to_owned()
    }

    /// The button that confirms. “Tiếp tục” where the App always asks for a recent sign-in next.
    pub const fn confirm(&self) -> &'static str {
        match self {
            Self::ResumeAutomation | Self::Appoint(_) | Self::Renew(_) | Self::AddSeat(_) => {
                "Tiếp tục"
            }
            Self::PauseAutomation => "Dừng ngay",
            _ => self.act(),
        }
    }

    /// The action itself, on the last button of a second sign-in.
    pub const fn act(&self) -> &'static str {
        match self {
            Self::RejectComment => "Từ chối",
            Self::HideComment => "Ẩn nhận xét",
            Self::RestoreComment => "Khôi phục",
            Self::RemoveComment => "Gỡ bỏ",
            Self::Unpublish => "Thu hồi",
            Self::CorrectToApproved => "Đổi thành duyệt",
            Self::CorrectToRejected => "Đổi thành từ chối",
            Self::TakeOver(_) => "Tiếp quản",
            Self::Release => "Thôi duyệt",
            Self::UpholdAppeal => "Giữ nguyên",
            Self::ReverseAppeal => "Đảo quyết định",
            Self::PauseAutomation => "Dừng",
            Self::ResumeAutomation => "Chạy lại",
            Self::ReviewPolicy => "Đổi chế độ",
            Self::Appoint(_) => "Bổ nhiệm",
            Self::Renew(_) => "Gia hạn",
            Self::RevokeModerator(_) => "Thu hồi quyền",
            Self::AddSeat(_) => "Cấp ghế",
            Self::RemoveSeat { .. } => "Thu hồi ghế",
        }
    }

    /// What follows from confirming; empty when the title already says all of it.
    pub fn consequence(&self) -> String {
        match self {
            Self::HideComment => "Có thể khôi phục sau.".into(),
            Self::RemoveComment => "Không khôi phục được.".into(),
            Self::Unpublish => "Tác giả vẫn giữ bài và bản nháp.".into(),
            Self::CorrectToRejected => "Bản đang công khai sẽ bị rút.".into(),
            Self::TakeOver(Some(holder)) => format!("{holder} sẽ mất lượt duyệt."),
            Self::Release => "Lời nhắn đang viết sẽ mất.".into(),
            Self::UpholdAppeal => "Tác giả không phản đối tiếp được.".into(),
            Self::ReverseAppeal => "Bài công khai ngay nếu tác giả vẫn muốn đăng.".into(),
            Self::PauseAutomation => "Mọi bài sẽ chờ người duyệt.".into(),
            Self::ResumeAutomation | Self::ReviewPolicy => "Chỉ áp dụng cho bài gửi từ giờ.".into(),
            Self::RevokeModerator(_) => "Bài đang duyệt dở trở lại hàng chờ.".into(),
            Self::AddSeat(_) => "Không kèm quyền Moderator.".into(),
            Self::RemoveSeat { own: true, .. } => "Bạn sẽ mất quyền vào Vink Admin ngay.".into(),
            Self::RejectComment
            | Self::RestoreComment
            | Self::CorrectToApproved
            | Self::TakeOver(None)
            | Self::Appoint(_)
            | Self::Renew(_)
            | Self::RemoveSeat { own: false, .. } => String::new(),
        }
    }

    pub const fn field(&self) -> Option<Field> {
        Some(match self {
            Self::RejectComment | Self::HideComment | Self::RemoveComment => {
                Field::new(Reader::CommentWriter, MAX_COMMENT_REASON)
            }
            Self::RestoreComment => Field::new(Reader::AdminsOnly, MAX_COMMENT_REASON),
            Self::Unpublish | Self::CorrectToApproved | Self::CorrectToRejected => {
                Field::new(Reader::WorkAuthor, MAX_DECISION_REASON)
            }
            Self::TakeOver(_) => Field::new(Reader::AdminsOnly, MAX_DECISION_REASON),
            Self::PauseAutomation | Self::ResumeAutomation | Self::ReviewPolicy => {
                AUTOMATION_REASON
            }
            Self::Appoint(_)
            | Self::Renew(_)
            | Self::RevokeModerator(_)
            | Self::AddSeat(_)
            | Self::RemoveSeat { .. } => Field::new(Reader::AdminsOnly, MAX_GRANT_NOTE),
            Self::Release | Self::UpholdAppeal | Self::ReverseAppeal => return None,
        })
    }

    pub const fn danger(&self) -> bool {
        matches!(
            self,
            Self::HideComment
                | Self::RemoveComment
                | Self::Unpublish
                | Self::CorrectToRejected
                | Self::PauseAutomation
                | Self::RevokeModerator(_)
                | Self::RemoveSeat { .. }
        )
    }

    /// Only the emergency stop carries the warning tile.
    pub const fn warns(&self) -> bool {
        matches!(self, Self::PauseAutomation)
    }

    /// The heading and the sentence after the App reports that the person's authority changed
    /// while this action waited. Nothing was written.
    pub fn overtaken(&self) -> Option<(&'static str, String)> {
        let (title, name, seat) = match self {
            Self::Appoint(name) => ("Chưa bổ nhiệm được", name, false),
            Self::Renew(name) => ("Chưa gia hạn được", name, false),
            Self::RevokeModerator(name) => ("Chưa thu hồi được quyền", name, false),
            Self::AddSeat(name) => ("Chưa cấp được ghế", name, true),
            Self::RemoveSeat { name, .. } => ("Chưa thu hồi được ghế", name, true),
            _ => return None,
        };
        let what = if seat { "Ghế Admin" } else { "Quyền" };
        Some((title, format!("{what} của {name} vừa thay đổi.")))
    }

    /// The same dialog when the account turned out to be a bot (#1293 D7): asking again cannot
    /// help, so it gives the rule instead of a change of authority.
    pub fn refused_for_bot(&self) -> Option<(&'static str, String)> {
        let (title, _) = self.overtaken()?;
        let title = match self {
            Self::AddSeat(_) => "Chưa cấp ghế được",
            _ => title,
        };
        Some((title, BOT_HOLDS_NO_ROLE.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Table 5 of #1353, word for word: title, consequence, field label and limit.
    #[test]
    fn the_fourteen_dialogs_carry_the_agreed_copy() {
        let khoa = || "Bùi Đăng Khoa".to_owned();
        let table: [_; 14] = [
            (
                Ask::HideComment,
                "Ẩn nhận xét này?",
                "Có thể khôi phục sau.",
                Some(("Lời nhắn gửi người viết", 500)),
            ),
            (
                Ask::RestoreComment,
                "Khôi phục nhận xét này?",
                "",
                Some(("Lý do nội bộ", 500)),
            ),
            (
                Ask::RemoveComment,
                "Gỡ bỏ nhận xét này?",
                "Không khôi phục được.",
                Some(("Lời nhắn gửi người viết", 500)),
            ),
            (
                Ask::Unpublish,
                "Thu hồi bản đang công khai?",
                "Tác giả vẫn giữ bài và bản nháp.",
                Some(("Lời nhắn gửi tác giả", 240)),
            ),
            (
                Ask::TakeOver(Some("Nguyễn Thị Hạ Vy".into())),
                "Tiếp quản bài này?",
                "Nguyễn Thị Hạ Vy sẽ mất lượt duyệt.",
                Some(("Lý do nội bộ", 240)),
            ),
            (
                Ask::Release,
                "Thôi duyệt bài này?",
                "Lời nhắn đang viết sẽ mất.",
                None,
            ),
            (
                Ask::UpholdAppeal,
                "Giữ nguyên quyết định?",
                "Tác giả không phản đối tiếp được.",
                None,
            ),
            (
                Ask::ReverseAppeal,
                "Đảo quyết định?",
                "Bài công khai ngay nếu tác giả vẫn muốn đăng.",
                None,
            ),
            (
                Ask::PauseAutomation,
                "Dừng tự động duyệt?",
                "Mọi bài sẽ chờ người duyệt.",
                Some(("Lý do nội bộ", 240)),
            ),
            (
                Ask::ResumeAutomation,
                "Chạy lại tự động duyệt?",
                "Chỉ áp dụng cho bài gửi từ giờ.",
                Some(("Lý do nội bộ", 240)),
            ),
            (
                Ask::ReviewPolicy,
                "Đổi chế độ duyệt tác phẩm",
                "Chỉ áp dụng cho bài gửi từ giờ.",
                Some(("Lý do nội bộ", 240)),
            ),
            (
                Ask::Appoint(khoa()),
                "Bổ nhiệm Bùi Đăng Khoa làm Moderator?",
                "",
                Some(("Lý do nội bộ", 200)),
            ),
            (
                Ask::RevokeModerator(khoa()),
                "Thu hồi quyền Moderator của Bùi Đăng Khoa?",
                "Bài đang duyệt dở trở lại hàng chờ.",
                Some(("Lý do nội bộ", 200)),
            ),
            (
                Ask::AddSeat(khoa()),
                "Cấp ghế Admin cho Bùi Đăng Khoa?",
                "Không kèm quyền Moderator.",
                Some(("Lý do nội bộ", 200)),
            ),
        ];
        for (ask, title, consequence, field) in table {
            assert_eq!(ask.title(), title);
            assert_eq!(ask.consequence(), consequence, "{title}");
            assert_eq!(
                ask.field().map(|field| (field.label(), field.max)),
                field,
                "{title}"
            );
        }
    }

    #[test]
    fn a_field_accepts_its_limit_and_refuses_one_more_character() {
        for ask in [Ask::HideComment, Ask::Unpublish, Ask::Appoint("A".into())] {
            let field = ask.field().unwrap();
            assert_eq!(field.error(&"ệ".repeat(field.max)), None, "{ask:?}");
            assert!(field.error(&"ệ".repeat(field.max + 1)).is_some(), "{ask:?}");
            assert_eq!(field.count("  ổn  "), format!("2/{}", field.max));
        }
        let message = Ask::HideComment.field().unwrap();
        assert_eq!(message.error("  ").as_deref(), Some("Nhập lời nhắn."));
        assert_eq!(message.error("dòng 1\r\ndòng 2"), None);
        let internal = Ask::PauseAutomation.field().unwrap();
        assert_eq!(internal.error("").as_deref(), Some("Nhập lý do."));
        assert!(internal.error("dòng 1\ndòng 2").is_some());
    }

    #[test]
    fn an_overtaken_appointment_names_the_person_and_only_member_actions_have_one() {
        assert_eq!(
            Ask::Appoint("Bùi Đăng Khoa".into()).overtaken(),
            Some((
                "Chưa bổ nhiệm được",
                "Quyền của Bùi Đăng Khoa vừa thay đổi.".into()
            ))
        );
        assert_eq!(Ask::HideComment.overtaken(), None);
        let rule = "Bot không thể làm Moderator hoặc giữ ghế Admin.".to_owned();
        assert_eq!(
            Ask::Appoint("Bản tin Sách mới".into()).refused_for_bot(),
            Some(("Chưa bổ nhiệm được", rule.clone()))
        );
        assert_eq!(
            Ask::AddSeat("Bản tin Sách mới".into()).refused_for_bot(),
            Some(("Chưa cấp ghế được", rule))
        );
        assert_eq!(Ask::HideComment.refused_for_bot(), None);
        assert_eq!(
            Ask::Appoint("Bùi Đăng Khoa".into()).task(),
            "Bổ nhiệm Bùi Đăng Khoa làm Moderator"
        );
        assert_eq!(Ask::TakeOver(None).consequence(), "");
        // The dialog leads to the second sign-in; the action is named where it really happens.
        let appoint = Ask::Appoint("Bùi Đăng Khoa".into());
        assert_eq!((appoint.confirm(), appoint.act()), ("Tiếp tục", "Bổ nhiệm"));
        assert_eq!(Ask::PauseAutomation.confirm(), "Dừng ngay");
    }
}
