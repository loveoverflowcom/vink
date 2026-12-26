package vink.ui.preview

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import vink.ui.*

private enum class AccountPage(val title: String) {
    Home("Tài khoản"), Login("Đăng nhập"), Profile("Hồ sơ"), Saved("Đã lưu"), Settings("Cài đặt")
}

private data class Book(val title: String, val author: String, val date: String, val excerpt: String)
private val books = listOf(
    Book("Những lá thư mẹ viết rồi cất trong hộp bánh quy thiếc", "Đặng Minh Khuê", "20/12", "“Mẹ để đèn ngoài hiên,” cô nói, rồi đứng nép sang một bên để chiếc áo mưa khỏi chạm…"),
    Book("Tháng Chạp, ngày không gió", "Trần Quốc Bảo", "15/12", "Sáng nay bà phơi lại tấm chăn bông. Nắng mỏng, mà cả sân thơm mùi vải cũ."),
    Book("Ngõ chiều mưa", "Nguyễn Hoài Thương", "22/12", "Mưa khẽ chạm vào ô cửa nhỏ\nMột dòng còn đợi nét mực khô…"),
)

@Composable
internal fun AccountSample(scenario: String, hostChoice: MutableState<ThemePreference>?, navigate: (String) -> Unit) {
    val selection: MutableState<ThemePreference> = hostChoice ?: rememberSaveable { mutableStateOf(ThemePreference.System) }
    var choice by selection
    var page by rememberSaveable { mutableStateOf(if (scenario == "auth-required") AccountPage.Login else AccountPage.Home) }
    var saved by rememberSaveable { mutableStateOf(books.indices.toList()) }
    val theme = if (choice == ThemePreference.System) LocalVink.current.preference else choice
    val name = if (scenario == "long") VinkFixture.COMBINING else "Nguyễn Thị Ánh Tuyết"
    VinkScope(theme = theme) {
        Column(
            Modifier.fillMaxWidth().background(LocalVink.current.colors[ColorRole.BgPage]).semantics { paneTitle = page.title },
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            if (page != AccountPage.Home && page != AccountPage.Login) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    VinkIconButton(IconName.ArrowBack, "Về Tài khoản", { page = AccountPage.Home })
                    VinkHeading(page.title, HeadingLevel.H1, role = TypeRole.Section)
                }
            }
            if (page == AccountPage.Home || page == AccountPage.Profile) {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    VinkAvatar(name, "anhtuyet", size = AvatarSize.Spotlight, decorative = true, narrow = true)
                    Column {
                        VinkHeading(name, HeadingLevel.H2, role = TypeRole.Section)
                        VinkText("@anhtuyet", role = TypeRole.Label, tone = TextTone.Muted)
                    }
                }
            }
            when (page) {
                AccountPage.Login -> SampleLogin({ page = AccountPage.Home }, navigate)
                AccountPage.Settings -> {
                    VinkSurface(Modifier.fillMaxWidth(), SurfaceTone.Content, Radius.Xl, Space.S2) {
                        Column {
                            VinkButton("Quyền riêng tư", { navigate("#privacy") }, variant = ButtonVariant.Text, leading = IconName.VerifiedUserOutline)
                            VinkDivider(decorative = true)
                            VinkButton("Quản lý tài khoản", { navigate("#account") }, variant = ButtonVariant.Text, leading = IconName.PersonOutline)
                        }
                    }
                    VinkHeading("Chế độ màu", HeadingLevel.H2, role = TypeRole.Section)
                    VinkThemePicker(choice, { choice = it })
                    VinkButton("Đăng xuất", { page = AccountPage.Login }, variant = ButtonVariant.Text, leading = IconName.Logout)
                }
                AccountPage.Profile -> {
                    VinkText("Viết về những con phố cũ và người ở lại.")
                    VinkDivider(decorative = true)
                    Column(Modifier.clickable { navigate("#screen.reader/default") }, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        VinkText("Tản văn · 18/12", role = TypeRole.Caption, tone = TextTone.Muted)
                        VinkHeading(VinkFixture.TITLE.removePrefix("[Mẫu] "), HeadingLevel.H2, role = TypeRole.Title)
                        VinkText(VinkFixture.READING.substringBefore("\n\n"), role = TypeRole.Excerpt)
                        Box(Modifier.align(Alignment.End)) { WorkCounts(Counts(17, 3, 204)) }
                    }
                }
                AccountPage.Home -> {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        AccountAction("Hồ sơ", IconName.PersonOutline) { page = AccountPage.Profile }
                        AccountAction("Chỉnh sửa", IconName.EditOutline) { navigate("#edit-profile") }
                        AccountAction("Cài đặt", IconName.Settings) { page = AccountPage.Settings }
                    }
                    VinkHeading("Đọc gần đây", HeadingLevel.H2, role = TypeRole.Title)
                    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        for ((index, book) in books.reversed().withIndex()) {
                            val time = listOf("2 giờ trước", "Hôm qua", "3 ngày trước")[index]
                            Column(Modifier.width(228.dp).background(LocalVink.current.colors[ColorRole.BgContent], RoundedCornerShape(20.dp))
                                .clickable { navigate("#screen.reader/default") }.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                                VinkText(time, Modifier.clearAndSetSemantics { contentDescription = "Đã đọc $time" }, TypeRole.Caption, TextTone.Primary)
                                VinkText(book.title, role = TypeRole.Title)
                                VinkText(book.author, role = TypeRole.Label)
                            }
                        }
                    }
                    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, itemVerticalAlignment = Alignment.CenterVertically) {
                        VinkHeading("Đã lưu", HeadingLevel.H2, role = TypeRole.Title)
                        VinkButton("Tất cả", { page = AccountPage.Saved }, variant = ButtonVariant.Text)
                    }
                }
                AccountPage.Saved -> Unit
            }
            if (page == AccountPage.Home || page == AccountPage.Saved) {
                if (saved.isEmpty()) VinkText("Chưa có bài nào", tone = TextTone.Muted)
                for (index in if (page == AccountPage.Home) saved.take(2) else saved) {
                    val book = books[index]
                    Row(Modifier.fillMaxWidth().clickable { navigate("#screen.reader/default") }) {
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            VinkHeading(book.title, HeadingLevel.H3, role = TypeRole.Title)
                            VinkText(book.excerpt, role = TypeRole.Excerpt, tone = TextTone.Muted)
                            VinkText("${book.author} · ${book.date}", role = TypeRole.Caption, tone = TextTone.Muted)
                        }
                        VinkIconButton(IconName.BookmarkBorder, "Bỏ lưu ${book.title}", { saved = saved - index })
                    }
                    VinkDivider(decorative = true)
                }
            }
        }
    }
}

@Composable
private fun AccountAction(label: String, icon: IconName, action: () -> Unit) {
    val theme = LocalVink.current
    Button(action, Modifier.heightIn(min = 48.dp), contentPadding = PaddingValues(horizontal = 12.dp, vertical = 8.dp),
        colors = ButtonDefaults.buttonColors(theme.colors[ColorRole.ActionTonalContainer], theme.colors[ColorRole.ActionTonalContent])) {
        VinkIcon(icon, size = IconSize.Small)
        Spacer(Modifier.width(6.dp))
        Text(label, style = theme.text(VinkTextRoles.Label))
    }
}

@Composable
private fun SampleLogin(open: () -> Unit, navigate: (String) -> Unit) {
    // Disposable local fields. Never save, log or forward sample credentials.
    var email by remember { mutableStateOf(TextFieldValue()) }
    var password by remember { mutableStateOf(TextFieldValue()) }
    var error by remember { mutableStateOf<String?>(null) }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        VinkBrandMark(Modifier.align(Alignment.CenterHorizontally).padding(vertical = 24.dp).size(56.dp))
        VinkText("Email", role = TypeRole.Label)
        UnderlineField("Email", email, { email = it; error = null }, icon = IconName.Mail)
        VinkText("Mật khẩu", role = TypeRole.Label)
        UnderlineField("Mật khẩu", password, { password = it; error = null }, icon = IconName.LockOutline, password = true, errorText = error)
        Box(Modifier.align(Alignment.End)) {
            VinkButton("Quên mật khẩu?", { navigate("#forgot-password") }, variant = ButtonVariant.Text)
        }
        VinkButton("Đăng nhập", {
            if (email.text.isBlank() || password.text.isBlank()) error = "Nhập email và mật khẩu."
            else open()
        }, Modifier.fillMaxWidth(), leading = IconName.Login)
        VinkButton("Tiếp tục với Google", open, Modifier.fillMaxWidth(), ButtonVariant.Tonal, leading = IconName.Login)
        VinkButton("Dùng mã email", { navigate("#email-code") }, Modifier.fillMaxWidth(), ButtonVariant.Tonal, leading = IconName.Mail)
        VinkButton("Tạo tài khoản", { navigate("#register") }, Modifier.fillMaxWidth(), ButtonVariant.Text, leading = IconName.PersonAdd)
    }
}
