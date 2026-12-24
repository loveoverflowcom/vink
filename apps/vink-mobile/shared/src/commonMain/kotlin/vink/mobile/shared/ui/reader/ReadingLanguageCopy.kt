package vink.mobile.shared.ui.reader

import vink.mobile.core.reader.ReadingLanguage

/**
 * Exhaustive VI/EN copy catalog for CMP Reader and language picker (`CHOICE-01 = Option A`,
 * matching Web PR #1206 and `docs/domains/public-reading/reading-language.md`).
 *
 * Language endonyms (`Tiếng Việt`, `English`) are never translated. Author text, titles, names
 * and tags remain untranslated.
 */
data class ReaderCopy(
    val language: ReadingLanguage,
    val pickerTitle: String,
    val pickerClose: String,
    val pickerAuto: String,
    val pickerVi: String,
    val pickerEn: String,
    val pickerScopeMobile: String,
    val pickerSavedMobile: String,
    val pickerReadError: String,
    val pickerSaveError: String,
    val retry: String,
    val back: String,
    val refresh: String,
    val refreshing: String,
    val regionLabel: String,
    val loading: String,
    val slow: String,
    val loadingRetry: String,
    val notFoundTitle: String,
    val notFoundMessage: String,
    val unavailableTitle: String,
    val unavailableMessage: String,
    val unreadableTitle: String,
    val unreadableMessage: String,
    val updateAvailable: String,
    val showUpdate: String,
    val refreshFailed: String,
    val hiddenBadge: String,
    val hiddenTitle: String,
    val hiddenDetail: String,
    val deletedBadge: String,
    val deletedTitle: String,
    val deletedDetail: String,
    val withdrawnBadge: String,
    val withdrawnTitle: String,
    val withdrawnDetail: String,
    val untitled: String,
    val deletedAccount: String,
    val unknownAuthor: String,
    val moderatorBadge: String,
    val imageFailed: String,
    private val retryImagePrefix: String,
    private val viewTagPrefix: String,
    private val resultPrefix: String,
) {
    /** Bilingual trigger accessible name from V3 spec so any reader can find the picker. */
    fun pickerTrigger(effective: ReadingLanguage): String =
        "Ngôn ngữ · Language: ${effective.nativeName}"

    /** Hidden state description attached to the Automatic option tile. */
    fun pickerResult(effective: ReadingLanguage): String =
        "$resultPrefix${effective.nativeName})"

    /** Tells one failed picture's action from another's; [number] counts from 1 in reading order. */
    fun retryImage(number: Int): String = "$retryImagePrefix$number"

    fun viewTag(label: String): String = "$viewTagPrefix$label"

    companion object {
        val Vi = ReaderCopy(
            language = ReadingLanguage.Vi,
            pickerTitle = "Ngôn ngữ",
            pickerClose = "Đóng",
            pickerAuto = "Tự động",
            pickerVi = "Tiếng Việt",
            pickerEn = "English",
            pickerScopeMobile = "Chỉ áp dụng cho các màn đọc. Lưu trên thiết bị này.",
            pickerSavedMobile = "Đã lưu lựa chọn trên thiết bị này.",
            pickerReadError = "Chưa đọc được lựa chọn đã lưu.",
            pickerSaveError = "Chưa lưu được",
            retry = "Thử lại",
            back = "Quay lại",
            refresh = "Làm mới",
            refreshing = "Đang tải…",
            regionLabel = "tác phẩm",
            loading = "Đang mở tác phẩm…",
            slow = "Vẫn đang tải…",
            loadingRetry = "Đang tải…",
            notFoundTitle = "Không tìm thấy tác phẩm",
            notFoundMessage = "Hãy kiểm tra lại đường dẫn.",
            unavailableTitle = "Tạm thời chưa đọc được nội dung.",
            unavailableMessage = "Chưa thể tải nội dung lúc này.",
            unreadableTitle = "Chưa thể hiển thị tác phẩm này.",
            unreadableMessage = "Phiên bản ứng dụng hiện tại chưa đọc được dữ liệu trả về.",
            updateAvailable = "Tác phẩm vừa có bản cập nhật.",
            showUpdate = "Xem bản mới",
            refreshFailed = "Chưa kiểm tra được bản mới. Bạn vẫn đang đọc bản đã tải trước đó.",
            hiddenBadge = "Không hiển thị",
            hiddenTitle = "Nội dung đã được ẩn",
            hiddenDetail = "Tác phẩm này không còn hiển thị với người đọc.",
            deletedBadge = "Đã xóa",
            deletedTitle = "Tác phẩm đã bị xóa",
            deletedDetail = "Tác giả đã xóa tác phẩm này.",
            withdrawnBadge = "Gỡ sau kiểm duyệt",
            withdrawnTitle = "Bản này đã bị gỡ sau khi kiểm duyệt.",
            withdrawnDetail = "Bản công khai của tác phẩm đã được rút sau khi kiểm duyệt.",
            untitled = "Chưa đặt tên",
            deletedAccount = "Tài khoản đã xóa",
            unknownAuthor = "Chưa xác nhận được tác giả",
            moderatorBadge = "Điều phối viên",
            imageFailed = "Chưa tải được ảnh này.",
            retryImagePrefix = "Thử lại ảnh ",
            viewTagPrefix = "Xem chủ đề ",
            resultPrefix = "(hiện là ",
        )

        // Preserve the pre-pilot Reader wording when the picker is unavailable.
        val legacyVi = Vi.copy(
            refreshing = "Đang làm mới…",
            notFoundTitle = "Không tìm thấy trang này.",
        )

        val En = ReaderCopy(
            language = ReadingLanguage.En,
            pickerTitle = "Language",
            pickerClose = "Close",
            pickerAuto = "Automatic",
            pickerVi = "Tiếng Việt",
            pickerEn = "English",
            pickerScopeMobile = "Reading screens only. Saved on this device.",
            pickerSavedMobile = "Selection saved on this device.",
            pickerReadError = "Couldn’t read the saved selection.",
            pickerSaveError = "Couldn’t save",
            retry = "Retry",
            back = "Back",
            refresh = "Refresh",
            refreshing = "Loading…",
            regionLabel = "work",
            loading = "Opening work…",
            slow = "Still loading…",
            loadingRetry = "Loading…",
            notFoundTitle = "Work not found",
            notFoundMessage = "Check the link and try again.",
            unavailableTitle = "Couldn’t load this work.",
            unavailableMessage = "Couldn’t load this content right now.",
            unreadableTitle = "Couldn’t display this work.",
            unreadableMessage = "This app version can’t read the returned data.",
            updateAvailable = "An update is available.",
            showUpdate = "Open update",
            refreshFailed = "Couldn’t check for updates. You’re reading a previously loaded version.",
            hiddenBadge = "Hidden",
            hiddenTitle = "This work is hidden",
            hiddenDetail = "This work is no longer visible to readers.",
            deletedBadge = "Deleted",
            deletedTitle = "This work has been deleted",
            deletedDetail = "The author deleted this work.",
            withdrawnBadge = "Removed after review",
            withdrawnTitle = "This version was removed after review.",
            withdrawnDetail = "The public version was withdrawn after review.",
            untitled = "Untitled",
            deletedAccount = "Deleted account",
            unknownAuthor = "Author unavailable",
            moderatorBadge = "Moderator",
            imageFailed = "Couldn’t load this image.",
            retryImagePrefix = "Retry image ",
            viewTagPrefix = "View topic ",
            resultPrefix = "(currently ",
        )

        fun forLanguage(language: ReadingLanguage): ReaderCopy = when (language) {
            ReadingLanguage.Vi -> Vi
            ReadingLanguage.En -> En
        }
    }
}
