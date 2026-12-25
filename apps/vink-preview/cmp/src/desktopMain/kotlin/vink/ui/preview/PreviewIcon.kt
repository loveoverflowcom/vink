package vink.ui.preview

import java.awt.Taskbar
import java.awt.image.BufferedImage
import javax.imageio.ImageIO

/** The approved Vink badge for the Desktop window, synced from the Web brand assets at build time. */
internal object PreviewIcon {
    fun load(): BufferedImage =
        checkNotNull(PreviewIcon::class.java.getResource("/vink-brand/quote-badge-512.png")) { "missing Vink badge" }
            .let(ImageIO::read)

    /** macOS ignores the window icon and shows the Dock one. */
    fun showInDock(badge: BufferedImage) {
        if (!Taskbar.isTaskbarSupported()) return
        val taskbar = Taskbar.getTaskbar()
        if (taskbar.isSupported(Taskbar.Feature.ICON_IMAGE)) taskbar.iconImage = badge
    }
}
