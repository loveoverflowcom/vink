package vink.mobile.shared.testing

import kotlin.io.encoding.Base64

/**
 * `[Mẫu]` Small WebP files drawn by Vink with Pillow 11.3 / libwebp 1.5: four flat quadrants, red
 * and green above blue and yellow, so a turned or cut picture shows in its corners. In the two
 * alpha files the yellow quadrant is transparent.
 */
internal object SamplePictures {
    /** 48 × 96, `VP8 `. */
    val portrait get() = Base64.decode("UklGRooAAABXRUJQVlA4IH4AAADQBgCdASowAGAAPjEWiEKiISEYDHQAIAMEoA0qmhfgH4AaYD8AP103gGZ+AbJulVSranfAma3iy7EAk6IMwAAA/vRQrZJm8CnOE6jCkvnEOA9Ng1AUAH84puXEoCA9hMLuNv3WXzPgJWqbUP/4ECKz9D7EblP9/DsA2dSLAAA=")

    /** 40 × 30, `VP8L`. */
    val losslessAlpha get() = Base64.decode("UklGRkIAAABXRUJQVlA4TDYAAAAvJ0AHEB8gECBTIkQIIxBIQh13LIEAIUegIKnzH0DbtkBNwDQMJjGJyY783BH9nwBz2EUodgE=")

    /** 40 × 30, `VP8X` with `ALPH` and `VP8 `. */
    val lossyAlpha get() = Base64.decode("UklGRvYAAABXRUJQVlA4WAoAAAAQAAAAJwAAHQAAQUxQSBYAAAABDzD/ERFCIEA48F9rQEBE/yegV+ECVlA4ILoAAABQBwCdASooAB4APi0QhkKhoQ1TAAwBYloAHfj8A/Cv9mebP0v7gfsrhK/wA9gH8AwgD1/9wl3kAD8/gMZfmMisITlKAP75CmcjZsaP//5rtpm1/pGttd+kcD//+luAtUp/jK2C8O+eMrYKpA8XjES2hfWUcwmcRDyEAB+b8PjuWIkvm6Sj4QVS5Q2KHtG2bpZwxTLhucy4dvxUr//uQVn//835qO+oqMatQMVnHZiMXPSa5M+HRrOaAAA=")

    /** 16 × 16, two frames. */
    val animated get() = Base64.decode("UklGRsoAAABXRUJQVlA4WAoAAAACAAAADwAADwAAQU5JTQYAAAAAAAAAAABBTk1GUAAAAAAAAAAAAA8AAA8AAGQAAAJWUDggOAAAANABAJ0BKhAAEAABQCYloAADXrcpom4AAP7wx/t4L3+TEH//2L+Vr/+2h/3bf//ucD//DD+yM/AAQU5NRkYAAAAAAAAAAAAPAAAPAABkAAAAVlA4IC4AAAA0AQCdASoQABAAAAAmJaAAA3AA/vUnX//7aH//tof/+2h/1Hf/43+rXyZDgAAA")
}
