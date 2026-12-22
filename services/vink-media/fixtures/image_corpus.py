"""Sinh lại image-corpus.txt cho kiểm thử ảnh của vink-media.

Chạy trên macOS với Pillow 11.3.0: python3 services/vink-media/fixtures/image_corpus.py
Các dòng `chrome-*` là đầu ra thật của Chrome nên được giữ nguyên từ tệp hiện có. Mỗi ảnh là
canvas 96 × 64 (`alpha: false` nền trắng, `alpha: true` trong suốt, `colorSpace: "display-p3"`)
vẽ hai hình chữ nhật cùng chữ "Tiếng Việt" rồi gọi `toDataURL("image/webp", 0.82)`.
"""

import base64
import io
import pathlib

from PIL import Image, ImageDraw, ImageFont, features

CORPUS = pathlib.Path(__file__).with_name("image-corpus.txt")
FONT = ImageFont.truetype("/System/Library/Fonts/Supplemental/Times New Roman.ttf", 22)
# Mục orientation của EXIF big-endian: tag 0x0112, kiểu SHORT, một giá trị.
ORIENTATION = b"\x01\x12\x00\x03\x00\x00\x00\x01\x00"
XMP = (
    b'<x:xmpmeta xmlns:x="adobe:ns:meta/"><secret>PRIVATE-XMP</secret></x:xmpmeta>'
)


def save(image, kind, **options):
    buffer = io.BytesIO()
    image.save(buffer, kind, **options)
    return buffer.getvalue()


def page():
    """Trang dọc có chữ Việt, bốn góc bốn màu để nhận ra chiều xoay."""
    image = Image.new("RGB", (120, 176), "white")
    draw = ImageDraw.Draw(image)
    for corner, color in [
        ((0, 0), (220, 30, 30)),
        ((96, 0), (30, 160, 60)),
        ((0, 152), (30, 60, 210)),
        ((96, 152), (240, 200, 40)),
    ]:
        x, y = corner
        draw.rectangle((x, y, x + 23, y + 23), fill=color)
    for index, line in enumerate(["Đường về", "nhà ngoại", "có hoa ổi", "rụng trắng"]):
        draw.text((10, 32 + index * 28), line, font=FONT, fill=(20, 20, 20))
    return image


def camera_exif():
    exif = Image.Exif()
    exif[0x0112] = 6
    exif[0x010F] = "VinkTestCamera"
    exif[0x0131] = "corpus"
    gps = exif.get_ifd(0x8825)
    gps[1], gps[2] = "N", (10.0, 46.0, 30.0)
    gps[3], gps[4] = "E", (106.0, 41.0, 42.0)
    gps[29] = "2026:12:22"
    return exif


def transparent():
    image = Image.new("RGBA", (64, 48), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rectangle((8, 8, 40, 40), fill=(200, 40, 40, 255))
    draw.rectangle((28, 16, 56, 44), fill=(20, 80, 200, 128))
    return image


def corpus():
    upright, exif, rgba = page(), camera_exif(), transparent()
    # Orientation 6 dựng ảnh nằm này trở lại thành trang dọc.
    stored = upright.transpose(Image.Transpose.ROTATE_90)
    small = upright.resize((60, 88), Image.Resampling.LANCZOS)
    rotated = exif.tobytes()
    level = rotated.replace(ORIENTATION + b"\x06", ORIENTATION + b"\x01")
    first, *rest = [Image.new("RGB", (16, 16), c) for c in ("red", "green", "blue")]
    animation = {"save_all": True, "append_images": rest, "duration": 80}
    return {
        "upright.png": save(upright, "PNG", optimize=True),
        "exif6-gps.jpg": save(
            stored, "JPEG", quality=92, exif=exif, xmp=XMP, comment=b"PRIVATE-COMMENT"
        ),
        "progressive.jpg": save(
            small, "JPEG", quality=90, progressive=True, subsampling=2
        ),
        "gray.jpg": save(small.convert("L"), "JPEG", quality=90),
        "cmyk.jpg": save(Image.new("CMYK", (16, 16), (0, 200, 200, 0)), "JPEG"),
        "alpha.png": save(rgba, "PNG", optimize=True),
        "palette-trns.png": save(rgba.quantize(16), "PNG", optimize=True),
        "gray-alpha.png": save(rgba.convert("LA"), "PNG", optimize=True),
        "lossless-alpha.webp": save(rgba, "WEBP", lossless=True, exact=True),
        "lossy-metadata.webp": save(small, "WEBP", quality=82, exif=level, xmp=XMP),
        "exif6.webp": save(stored.resize((88, 60)), "WEBP", quality=82, exif=rotated),
        "animated.png": save(first, "PNG", **animation),
        "animated.webp": save(first, "WEBP", **animation),
        "animated.gif": save(first, "GIF", **animation),
        "still.gif": save(first, "GIF"),
    }


def main():
    captured = [
        line for line in CORPUS.read_text().splitlines() if line.startswith("chrome-")
    ]
    lines = [
        "# Tên và base64 của từng ảnh kiểm thử. Sinh bằng image_corpus.py"
        f" (Pillow {Image.__version__}, libwebp {features.version('webp')}).",
        *(f"{name} {base64.b64encode(data).decode()}" for name, data in corpus().items()),
        *captured,
    ]
    CORPUS.write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
