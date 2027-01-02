//! Reading UI only. Never use this preference for an author's document or account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Language {
    Vi,
    #[cfg_attr(not(any(feature = "csr", test)), allow(dead_code))]
    En,
}

impl Language {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Vi => "vi",
            Self::En => "en",
        }
    }

    #[cfg(any(feature = "csr", test))]
    pub(crate) fn name(self) -> &'static str {
        self.text("Tiếng Việt", "English")
    }

    #[cfg(any(feature = "csr", test))]
    pub(crate) fn result_prefix(self) -> &'static str {
        self.text(" (hiện là ", " (currently ")
    }

    #[cfg(any(feature = "csr", test))]
    pub(crate) fn text(self, vi: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Vi => vi,
            Self::En => en,
        }
    }

    /// Exhaustive Web pilot catalog (CHOICE-01 Option A): missing a translation fails to compile.
    pub(crate) fn copy(self, key: CopyKey) -> &'static str {
        match (self, key) {
            (_, CopyKey::PickerSettings) => "Ngôn ngữ đọc",
            (Self::Vi, CopyKey::PickerTitle) => "Ngôn ngữ",
            (Self::En, CopyKey::PickerTitle) => "Language",
            (Self::Vi, CopyKey::PickerClose) => "Đóng",
            (Self::En, CopyKey::PickerClose) => "Close",
            (Self::Vi, CopyKey::PickerAuto) => "Tự động",
            (Self::En, CopyKey::PickerAuto) => "Automatic",
            (_, CopyKey::PickerVi) => "Tiếng Việt",
            (_, CopyKey::PickerEn) => "English",
            (Self::Vi, CopyKey::PickerScope) => {
                "Chỉ áp dụng cho các màn đọc. Lưu trên trình duyệt này."
            }
            (Self::En, CopyKey::PickerScope) => "Reading screens only. Saved in this browser.",
            (Self::Vi, CopyKey::PickerSaved) => "Đã lưu lựa chọn trên trình duyệt này.",
            (Self::En, CopyKey::PickerSaved) => "Selection saved in this browser.",
            (Self::Vi, CopyKey::PickerReadError) => "Chưa đọc được lựa chọn đã lưu.",
            (Self::En, CopyKey::PickerReadError) => "Couldn’t read the saved selection.",
            (Self::Vi, CopyKey::PickerSaveError) => "Chưa lưu được",
            (Self::En, CopyKey::PickerSaveError) => "Couldn’t save",
            (Self::Vi, CopyKey::ActionRetry) => "Thử lại",
            (Self::En, CopyKey::ActionRetry) => "Retry",
            (Self::Vi, CopyKey::NavMain) => "Điều hướng chính",
            (Self::En, CopyKey::NavMain) => "Main navigation",
            (Self::Vi, CopyKey::NavSkip) => "Bỏ qua tới nội dung",
            (Self::En, CopyKey::NavSkip) => "Skip to content",
            (Self::Vi, CopyKey::NavExplore) => "Văn đàn",
            (Self::En, CopyKey::NavExplore) => "Circle",
            (Self::Vi, CopyKey::NavSketches) => "Nét",
            (Self::En, CopyKey::NavSketches) => "Sketches",
            (Self::Vi, CopyKey::NavDesk) => "Bàn viết",
            (Self::En, CopyKey::NavDesk) => "Writing Desk",
            (Self::Vi, CopyKey::NavProfile) => "Cá nhân",
            (Self::En, CopyKey::NavProfile) => "Profile",
            (Self::Vi, CopyKey::NavResults) => "Về kết quả tìm kiếm",
            (Self::En, CopyKey::NavResults) => "Back to search results",
            (Self::Vi, CopyKey::NavBack) => "Quay lại",
            (Self::En, CopyKey::NavBack) => "Back",
            (Self::Vi, CopyKey::NavSignIn) => "Đăng nhập",
            (Self::En, CopyKey::NavSignIn) => "Sign in",
            (Self::Vi, CopyKey::ReaderSlow) => "Vẫn đang tải…",
            (Self::En, CopyKey::ReaderSlow) => "Still loading…",
            (Self::Vi, CopyKey::ReaderCheckLink) => "Hãy kiểm tra lại đường dẫn.",
            (Self::En, CopyKey::ReaderCheckLink) => "Check the link and try again.",
            (Self::Vi, CopyKey::ReaderContentError) => "Chưa thể tải nội dung lúc này.",
            (Self::En, CopyKey::ReaderContentError) => "Couldn’t load this content right now.",
            (Self::Vi, CopyKey::ReaderListError) => "Chưa thể tải danh sách lúc này.",
            (Self::En, CopyKey::ReaderListError) => "Couldn’t load this list right now.",
            (Self::Vi, CopyKey::ReaderRetryRequiresJs) => "Cần JavaScript để thử lại.",
            (Self::En, CopyKey::ReaderRetryRequiresJs) => "JavaScript is required to retry.",
            (Self::Vi, CopyKey::ReaderErrorTitle) => "Chưa tải được tác phẩm",
            (Self::En, CopyKey::ReaderErrorTitle) => "Couldn’t load this work.",
            (Self::Vi, CopyKey::ReaderLoading) => "Đang mở tác phẩm…",
            (Self::En, CopyKey::ReaderLoading) => "Opening work…",
            (Self::Vi, CopyKey::ReaderRefresh) => "Làm mới",
            (Self::En, CopyKey::ReaderRefresh) => "Refresh",
            (Self::Vi, CopyKey::ReaderRefreshing) => "Đang tải…",
            (Self::En, CopyKey::ReaderRefreshing) => "Loading…",
            (Self::Vi, CopyKey::ReaderLoadError) => "Tạm thời chưa đọc được nội dung.",
            (Self::En, CopyKey::ReaderLoadError) => "Couldn’t load this work.",
            (Self::Vi, CopyKey::ReaderNotFound) => "Không tìm thấy tác phẩm",
            (Self::En, CopyKey::ReaderNotFound) => "Work not found",
            (Self::Vi, CopyKey::ReaderCached) => "Đang đọc bản đã tải trước đó.",
            (Self::En, CopyKey::ReaderCached) => "Reading a previously loaded version.",
            (Self::Vi, CopyKey::ReaderRefreshError) => {
                "Chưa kiểm tra được bản mới. Bạn vẫn đang đọc bản đã tải trước đó."
            }
            (Self::En, CopyKey::ReaderRefreshError) => {
                "Couldn’t check for updates. You’re reading a previously loaded version."
            }
            (Self::Vi, CopyKey::ReaderUpdated) => "Tác phẩm vừa có bản cập nhật.",
            (Self::En, CopyKey::ReaderUpdated) => "An update is available.",
            (Self::Vi, CopyKey::ReaderUpdateHint) => {
                "Bạn vẫn đang đọc bản đã mở. Xem bản mới sẽ đưa bạn về đầu tác phẩm."
            }
            (Self::En, CopyKey::ReaderUpdateHint) => {
                "You’re still reading the earlier version. Opening the update takes you to the start."
            }
            (Self::Vi, CopyKey::ReaderShowUpdate) => "Xem bản mới",
            (Self::En, CopyKey::ReaderShowUpdate) => "Open update",
            (Self::Vi, CopyKey::ReaderHiddenBadge) => "Không hiển thị",
            (Self::En, CopyKey::ReaderHiddenBadge) => "Hidden",
            (Self::Vi, CopyKey::ReaderHiddenTitle) => "Nội dung đã được ẩn",
            (Self::En, CopyKey::ReaderHiddenTitle) => "This work is hidden",
            (Self::Vi, CopyKey::ReaderHiddenDetail) => {
                "Tác phẩm này không còn hiển thị với người đọc."
            }
            (Self::En, CopyKey::ReaderHiddenDetail) => "This work is no longer visible to readers.",
            (Self::Vi, CopyKey::ReaderDeletedBadge) => "Đã xóa",
            (Self::En, CopyKey::ReaderDeletedBadge) => "Deleted",
            (Self::Vi, CopyKey::ReaderDeletedTitle) => "Tác phẩm đã bị xóa",
            (Self::En, CopyKey::ReaderDeletedTitle) => "This work has been deleted",
            (Self::Vi, CopyKey::ReaderDeletedDetail) => {
                "Bạn vẫn có thể đọc các nhận xét còn hiển thị."
            }
            (Self::En, CopyKey::ReaderDeletedDetail) => "You can still read visible comments.",
            (Self::Vi, CopyKey::ReaderWithdrawnBadge) => "Gỡ sau kiểm duyệt",
            (Self::En, CopyKey::ReaderWithdrawnBadge) => "Removed after review",
            (Self::Vi, CopyKey::ReaderWithdrawnTitle) => "Bản này đã bị gỡ sau khi kiểm duyệt.",
            (Self::En, CopyKey::ReaderWithdrawnTitle) => "This version was removed after review.",
            (Self::Vi, CopyKey::ReaderWithdrawnDetail) => {
                "Bản công khai của tác phẩm đã được rút sau khi kiểm duyệt."
            }
            (Self::En, CopyKey::ReaderWithdrawnDetail) => {
                "The public version was withdrawn after review."
            }
        }
    }

    #[cfg(any(feature = "csr", test))]
    fn parse(value: &str) -> Option<Self> {
        match value {
            "vi" => Some(Self::Vi),
            "en" => Some(Self::En),
            _ => None,
        }
    }
}

#[allow(dead_code)] // Picker/refresh variants are consumed in csr/test; catalog matches spec 1:1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CopyKey {
    PickerSettings,
    PickerTitle,
    PickerClose,
    PickerAuto,
    PickerVi,
    PickerEn,
    PickerScope,
    PickerSaved,
    PickerReadError,
    PickerSaveError,
    ActionRetry,
    NavMain,
    NavSkip,
    NavExplore,
    NavSketches,
    NavDesk,
    NavProfile,
    NavResults,
    NavBack,
    NavSignIn,
    ReaderSlow,
    ReaderCheckLink,
    ReaderContentError,
    ReaderListError,
    ReaderRetryRequiresJs,
    ReaderErrorTitle,
    ReaderLoading,
    ReaderRefresh,
    ReaderRefreshing,
    ReaderLoadError,
    ReaderNotFound,
    ReaderCached,
    ReaderRefreshError,
    ReaderUpdated,
    ReaderUpdateHint,
    ReaderShowUpdate,
    ReaderHiddenBadge,
    ReaderHiddenTitle,
    ReaderHiddenDetail,
    ReaderDeletedBadge,
    ReaderDeletedTitle,
    ReaderDeletedDetail,
    ReaderWithdrawnBadge,
    ReaderWithdrawnTitle,
    ReaderWithdrawnDetail,
}

/// Only the scratch CSR host provides this context, including when Vietnamese is selected.
pub(crate) fn pilot_enabled() -> bool {
    #[cfg(feature = "csr")]
    {
        leptos::prelude::use_context::<leptos::prelude::RwSignal<ReadingLanguage>>().is_some()
    }
    #[cfg(not(feature = "csr"))]
    {
        false
    }
}

#[inline]
pub(crate) fn current() -> Language {
    #[cfg(any(feature = "csr", test))]
    {
        use leptos::prelude::Get;
        leptos::prelude::use_context::<leptos::prelude::RwSignal<ReadingLanguage>>()
            .map_or(Language::Vi, |state| state.get().effective())
    }
    #[cfg(not(any(feature = "csr", test)))]
    {
        Language::Vi
    }
}

#[inline]
pub(crate) fn current_code() -> &'static str {
    current().code()
}

#[inline]
pub(crate) fn copy(key: CopyKey) -> &'static str {
    current().copy(key)
}

#[cfg(any(feature = "csr", test))]
pub(crate) fn picker_trigger_label(language: Language) -> String {
    format!("Ngôn ngữ · Language: {}", language.name())
}

#[cfg(any(feature = "csr", test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Persistence {
    Loaded,
    Unknown,
    Saved,
    Unsaved,
}

#[cfg(any(feature = "csr", test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReadingLanguage {
    pub(crate) manual: Option<Language>,
    device: Option<Language>,
    pub(crate) persistence: Persistence,
}

#[cfg(any(feature = "csr", test))]
impl ReadingLanguage {
    /// The platform already ordered the tags. Never split or rank a raw HTTP header.
    fn load(
        stored: Result<Option<String>, ()>,
        mut languages: impl Iterator<Item = String>,
    ) -> Self {
        let device = languages.find_map(|tag| {
            let locale = icu_locale_core::Locale::try_from_str(&tag).ok()?;
            Language::parse(locale.id.language.as_str())
        });
        Self {
            device,
            persistence: if stored.is_err() {
                Persistence::Unknown
            } else {
                Persistence::Loaded
            },
            manual: stored.ok().flatten().as_deref().and_then(Language::parse),
        }
    }

    pub(crate) fn automatic(self) -> Language {
        self.device.unwrap_or(Language::Vi)
    }

    pub(crate) fn effective(self) -> Language {
        self.manual.unwrap_or_else(|| self.automatic())
    }

    /// One synchronous operation per intent. Retrying uses the current mode, never an old value.
    pub(crate) fn select(
        &mut self,
        manual: Option<Language>,
        write: impl FnOnce(Option<&str>) -> bool,
    ) {
        self.manual = manual;
        self.persistence = if write(manual.map(Language::code)) {
            Persistence::Saved
        } else {
            Persistence::Unsaved
        };
    }
}

#[cfg(any(feature = "csr", test))]
fn pilot(
    enabled: bool,
    complete: bool,
    read: impl FnOnce() -> ReadingLanguage,
) -> Option<ReadingLanguage> {
    (enabled && complete).then(read)
}

#[cfg(feature = "csr")]
pub(crate) mod browser {
    use super::*;
    use leptos::prelude::*;

    const KEY: &str = "vink.ui.reading-language";

    fn storage() -> Result<web_sys::Storage, ()> {
        window().local_storage().ok().flatten().ok_or(())
    }

    pub(crate) fn write(value: Option<&str>) -> bool {
        storage().is_ok_and(|store| match value {
            Some(code) => store.set_item(KEY, code).is_ok(),
            None => store.remove_item(KEY).is_ok(),
        })
    }

    /// Only the scratch CSR host opts into the picker and Reader pilot.
    pub(crate) fn bootstrap() -> Option<ReadingLanguage> {
        let marker = document()
            .query_selector("head meta[name='vink-reading-language']")
            .ok()??;
        let local = matches!(
            window().location().hostname().as_deref(),
            Ok("127.0.0.1" | "localhost" | "[::1]")
        );
        pilot(
            local,
            marker.get_attribute("content").as_deref() == Some("picker"),
            || {
                let stored = storage().and_then(|store| store.get_item(KEY).map_err(|_| ()));
                let languages = window().navigator().languages();
                ReadingLanguage::load(stored, languages.iter().filter_map(|tag| tag.as_string()))
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn open(
        case: &Value,
        stored: Option<String>,
        languages: &Value,
        failed: bool,
    ) -> Option<ReadingLanguage> {
        let enabled = case["enabled"].as_bool().unwrap_or(true);
        let complete = case["complete"].as_bool().unwrap_or(true);
        pilot(enabled, complete, || {
            assert!(enabled && complete, "disabled pilot must not touch storage");
            let tags = languages
                .as_array()
                .unwrap()
                .iter()
                .map(|tag| tag.as_str().unwrap().to_owned());
            ReadingLanguage::load(if failed { Err(()) } else { Ok(stored) }, tags)
        })
    }

    fn check(id: &str, state: Option<ReadingLanguage>, expected: &Value) {
        let Some(state) = state else {
            assert_eq!(expected, "off/vi/default", "{id}");
            return;
        };
        let mode = match state.persistence {
            Persistence::Unknown => "unknown",
            _ => state.manual.map_or("auto", Language::code),
        };
        let source = match (state.manual, state.device) {
            (Some(_), _) => "manual",
            (_, Some(_)) => "device",
            _ => "default",
        };
        assert_eq!(
            expected,
            &format!("{mode}/{}/{source}", state.effective().code()),
            "{id}"
        );
    }

    #[test]
    fn replay_shared_language_vectors() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../docs/domains/public-reading/reading-language-vectors.json"
        ))
        .unwrap();
        assert_eq!(fixture["format"], "vink-reading-language-v1");
        let mut ids = std::collections::BTreeSet::new();
        for case in fixture["cases"].as_array().unwrap() {
            let id = case["id"].as_str().unwrap();
            assert!(ids.insert(id));
            let mut stored = case["stored"].as_str().map(str::to_owned);
            let mut state = open(
                case,
                stored.clone(),
                &case["languages"],
                case["readError"] == true,
            );
            check(id, state, &case["expect"]);
            for step in case["steps"].as_array().into_iter().flatten() {
                if step["reopen"].is_array() {
                    state = open(case, stored.clone(), &step["reopen"], false);
                } else {
                    let current = state.as_mut().unwrap();
                    let mode = match step["select"].as_str() {
                        Some("auto") => None,
                        Some(code) => Some(Language::parse(code).unwrap()),
                        None => {
                            assert_eq!(step["retry"], true);
                            assert_eq!(current.persistence, Persistence::Unsaved);
                            current.manual
                        }
                    };
                    let failed = step["failed"] == true;
                    let mut operation = None;
                    current.select(mode, |code| {
                        operation = Some(
                            code.map_or_else(|| "remove".to_owned(), |code| format!("set:{code}")),
                        );
                        if !failed {
                            stored = code.map(str::to_owned);
                        }
                        !failed
                    });
                    assert_eq!(step["operation"], operation.unwrap(), "{id}");
                    assert_eq!(current.persistence == Persistence::Unsaved, failed, "{id}");
                }
                check(id, state, &step["expect"]);
            }
        }
        assert_eq!(ids.len(), 20);
    }

    #[test]
    fn web_pilot_copy_catalog_matches_spec_without_missing_or_raw_keys() {
        const TABLE: &[(&str, CopyKey)] = &[
            ("picker.settings", CopyKey::PickerSettings),
            ("picker.title", CopyKey::PickerTitle),
            ("picker.close (tên nút)", CopyKey::PickerClose),
            ("picker.auto", CopyKey::PickerAuto),
            ("picker.vi", CopyKey::PickerVi),
            ("picker.en", CopyKey::PickerEn),
            ("picker.scope (ẩn)", CopyKey::PickerScope),
            ("picker.saved (ẩn)", CopyKey::PickerSaved),
            ("picker.readError (ẩn)", CopyKey::PickerReadError),
            ("picker.saveError", CopyKey::PickerSaveError),
            ("action.retry", CopyKey::ActionRetry),
            ("nav.main (ẩn)", CopyKey::NavMain),
            ("nav.skip (ẩn đến khi focus)", CopyKey::NavSkip),
            ("nav.explore", CopyKey::NavExplore),
            ("nav.sketches", CopyKey::NavSketches),
            ("nav.desk", CopyKey::NavDesk),
            ("nav.profile", CopyKey::NavProfile),
            ("nav.results", CopyKey::NavResults),
            ("nav.back", CopyKey::NavBack),
            ("nav.signIn", CopyKey::NavSignIn),
            ("reader.slow", CopyKey::ReaderSlow),
            ("reader.checkLink", CopyKey::ReaderCheckLink),
            ("reader.contentError", CopyKey::ReaderContentError),
            ("reader.listError", CopyKey::ReaderListError),
            ("reader.retryRequiresJs", CopyKey::ReaderRetryRequiresJs),
            ("reader.errorTitle", CopyKey::ReaderErrorTitle),
            ("reader.loading", CopyKey::ReaderLoading),
            ("reader.refresh", CopyKey::ReaderRefresh),
            ("reader.refreshing", CopyKey::ReaderRefreshing),
            ("reader.loadError", CopyKey::ReaderLoadError),
            ("reader.notFound", CopyKey::ReaderNotFound),
            ("reader.cached", CopyKey::ReaderCached),
            ("reader.refreshError", CopyKey::ReaderRefreshError),
            ("reader.updated", CopyKey::ReaderUpdated),
            ("reader.updateHint", CopyKey::ReaderUpdateHint),
            ("reader.showUpdate", CopyKey::ReaderShowUpdate),
            ("reader.hidden.badge", CopyKey::ReaderHiddenBadge),
            ("reader.hidden.title", CopyKey::ReaderHiddenTitle),
            ("reader.hidden.detail", CopyKey::ReaderHiddenDetail),
            ("reader.deleted.badge", CopyKey::ReaderDeletedBadge),
            ("reader.deleted.title", CopyKey::ReaderDeletedTitle),
            ("reader.deleted.detail", CopyKey::ReaderDeletedDetail),
            ("reader.withdrawn.badge", CopyKey::ReaderWithdrawnBadge),
            ("reader.withdrawn.title", CopyKey::ReaderWithdrawnTitle),
            ("reader.withdrawn.detail", CopyKey::ReaderWithdrawnDetail),
        ];
        const MOBILE_ONLY: &[&str] = &["picker.scopeMobile (ẩn)", "picker.savedMobile (ẩn)"];
        const INTERPOLATED: &[&str] = &["picker.trigger (ẩn)", "picker.result (ẩn)"];

        let spec = include_str!("../../../docs/domains/public-reading/reading-language.md");
        let mut rows = std::collections::BTreeMap::new();
        let (_, table) = spec.split_once("| Khóa | Tiếng Việt | English |").unwrap();
        for line in table
            .lines()
            .skip(2)
            .take_while(|line| line.starts_with('|'))
        {
            let cells = line
                .trim()
                .strip_prefix('|')
                .unwrap()
                .strip_suffix('|')
                .unwrap();
            let mut cols = cells.split('|').map(str::trim);
            let key = cols.next().unwrap();
            let pair = (cols.next().unwrap(), cols.next().unwrap());
            assert!(cols.next().is_none(), "extra column for {key}");
            assert!(rows.insert(key, pair).is_none(), "duplicate spec key {key}");
        }
        assert_eq!(
            rows.len(),
            TABLE.len() + MOBILE_ONLY.len() + INTERPOLATED.len()
        );
        for key in MOBILE_ONLY.iter().chain(INTERPOLATED) {
            assert!(rows.contains_key(key), "missing spec key {key}");
        }
        let mut seen = std::collections::BTreeSet::new();
        for &(spec_key, copy_key) in TABLE {
            assert!(seen.insert(spec_key), "duplicate key mapping {spec_key}");
            let &(expected_vi, expected_en) = rows
                .get(spec_key)
                .unwrap_or_else(|| panic!("spec key missing from doc table: {spec_key}"));
            let vi = Language::Vi.copy(copy_key);
            let en = Language::En.copy(copy_key);
            assert_eq!(vi, expected_vi, "vi mismatch for {spec_key}");
            assert_eq!(en, expected_en, "en mismatch for {spec_key}");
            for value in [vi, en] {
                assert!(!value.trim().is_empty(), "empty value for {spec_key}");
                assert!(
                    !["picker.", "action.", "nav.", "reader."]
                        .iter()
                        .any(|prefix| value.contains(prefix)),
                    "raw key leaked in {spec_key}: {value}"
                );
            }
        }
        for spec_key in rows.keys() {
            assert!(
                seen.contains(spec_key)
                    || MOBILE_ONLY.contains(spec_key)
                    || INTERPOLATED.contains(spec_key),
                "unmapped pilot key in reading-language.md: {spec_key}"
            );
        }
        for (language, trigger, result) in [
            (
                Language::Vi,
                rows["picker.trigger (ẩn)"].0,
                rows["picker.result (ẩn)"].0,
            ),
            (
                Language::En,
                rows["picker.trigger (ẩn)"].1,
                rows["picker.result (ẩn)"].1,
            ),
        ] {
            assert_eq!(
                picker_trigger_label(language),
                trigger.replace("{tên}", language.name())
            );
            assert_eq!(
                format!("{}{{tên}})", language.result_prefix().trim_start()),
                result
            );
        }
    }
}
