//! Sample pieces for the Nét specimen. Written for this preview; no editor has checked a source
//! or approved a piece. Lines of Truyện Kiều are in the public domain; the Kafka line is a trial
//! translation. None of this is content for the product.

use super::model::{Art, Block, Frame, Sketch, Tag, Voice};

const fn tag(slug: &'static str, label: &'static str) -> Tag {
    Tag { slug, label }
}

const NGUYEN_DU: Tag = tag("nguyen-du", "Nguyễn Du");
const KAFKA: Tag = tag("franz-kafka", "Franz Kafka");
const HUGO: Tag = tag("victor-hugo", "Victor Hugo");
const KIEU: Tag = tag("truyen-kieu", "Truyện Kiều");
const KHON_KHO: Tag = tag("nhung-nguoi-khon-kho", "Những người khốn khổ");
const NOBEL: Tag = tag("nobel-van-hoc", "Nobel Văn học");
const TAC_GIA: Tag = tag("tac-gia", "Tác giả");
const TIEU_SU: Tag = tag("tieu-su", "Tiểu sử");
const PHAN_TICH: Tag = tag("phan-tich", "Phân tích");
const KY_THUAT: Tag = tag("ky-thuat", "Kỹ thuật");
const NGAU_HUNG: Tag = tag("ngau-hung", "Ngẫu hứng");
const THO: Tag = tag("tho", "Thơ");
const SANG_TAC: Tag = tag("sang-tac", "Sáng tác");
const GIAI_THUONG: Tag = tag("giai-thuong", "Giải thưởng");
const PHE_BINH: Tag = tag("phe-binh", "Phê bình");
const DICH_THUAT: Tag = tag("dich-thuat", "Dịch thuật");
const NGON_NGU: Tag = tag("ngon-ngu", "Ngôn ngữ");
const THI_PHAP: Tag = tag("thi-phap", "Thi pháp");
const GIAI_THOAI: Tag = tag("giai-thoai", "Giai thoại");
const HIEN_THUC: Tag = tag("chu-nghia-hien-thuc", "Chủ nghĩa hiện thực");
const PHAP: Tag = tag("van-hoc-phap", "Văn học Pháp");
const CHIEM_NGHIEM: Tag = tag("chiem-nghiem", "Chiêm nghiệm");
const XUAT_BAN: Tag = tag("xuat-ban", "Xuất bản");
const CHUYEN_THE: Tag = tag("chuyen-the", "Chuyển thể");
const LICH_SU: Tag = tag("lich-su-van-hoc", "Lịch sử văn học");
const TRUONG_PHAI: Tag = tag("truong-phai", "Trường phái");

const fn editor(text: &'static str) -> Block {
    Block {
        voice: Voice::Editor,
        verse: false,
        text,
    }
}

const fn verse(text: &'static str, source: &'static str) -> Block {
    Block {
        voice: Voice::Work { source },
        verse: true,
        text,
    }
}

const fn passage(text: &'static str, source: &'static str) -> Block {
    Block {
        voice: Voice::Work { source },
        verse: false,
        text,
    }
}

const BOAT: Art = Art {
    alt: "Hình vẽ một cánh buồm nhỏ trên mặt nước rộng lúc chiều",
    svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 640" preserveAspectRatio="xMidYMid slice"><rect width="800" height="640" fill="#e7dcf7"/><circle cx="560" cy="250" r="86" fill="#f6e7b8"/><path d="M0 330h800v310H0z" fill="#8f78bd"/><path d="M0 330h800v70H0z" fill="#b7a3da"/><path d="M474 352h172l-22 12H496z" fill="#f6e7b8" opacity=".8"/><path d="M286 332l34-96 4 96z" fill="#35205a"/><path d="M328 332l2-74 30 74z" fill="#4e3477"/><path d="M268 338h112l-16 20h-80z" fill="#2b1050"/><path d="M0 470c120-30 210 22 330 0s230-30 470 6v164H0z" fill="#6a5298"/><path d="M0 556c160-26 300 18 440-2s240-14 360 4v82H0z" fill="#4e3477"/></svg>"##,
};

const TABLE: Art = Art {
    alt: "Hình vẽ hai chén trà đối diện nhau trên chiếc bàn tròn",
    svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 640" preserveAspectRatio="xMidYMid slice"><rect width="800" height="640" fill="#f1e4ea"/><path d="M0 0h260v640H0z" fill="#d8b7c6"/><ellipse cx="420" cy="430" rx="300" ry="96" fill="#7b4a60"/><ellipse cx="420" cy="414" rx="300" ry="96" fill="#a06a83"/><path d="M236 330h120c0 52-22 84-60 84s-60-32-60-84z" fill="#fff7fa"/><ellipse cx="296" cy="330" rx="60" ry="14" fill="#5a2f42"/><path d="M488 352h120c0 52-22 84-60 84s-60-32-60-84z" fill="#2f1a24"/><ellipse cx="548" cy="352" rx="60" ry="14" fill="#d8b7c6"/><path d="M286 300c-16-26 16-40 0-70M310 300c-16-26 16-40 0-70" stroke="#a06a83" stroke-width="7" fill="none" stroke-linecap="round"/></svg>"##,
};

const DOOR: Art = Art {
    alt: "Hình vẽ một hành lang dài với cánh cửa hé sáng ở cuối",
    svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 640" preserveAspectRatio="xMidYMid slice"><rect width="800" height="640" fill="#35205a"/><path d="M0 0l290 180v280L0 640z" fill="#2b1050"/><path d="M800 0L510 180v280l290 180z" fill="#4e3477"/><path d="M0 640l290-180h220l290 180z" fill="#6a5298"/><path d="M290 180h220v280H290z" fill="#1d0a38"/><path d="M350 230h90v230h-90z" fill="#f6e7b8"/><path d="M440 230l46 24v206h-46z" fill="#8f78bd"/><path d="M350 460h90l110 180H230z" fill="#f6e7b8" opacity=".35"/></svg>"##,
};

/// A filler for the long list: two frames and the same kind of ending.
macro_rules! short {
    ($id:literal, $title:literal, $description:literal, $tags:expr, $first:literal, $second:literal $(,)?) => {
        Sketch {
            id: $id,
            title: $title,
            description: $description,
            tags: $tags,
            frames: &[
                Frame {
                    blocks: &[editor($first)],
                },
                Frame {
                    blocks: &[editor($second)],
                },
            ],
            prompt: "Viết hai câu tiếp theo ý của bài này.",
            art: None,
        }
    };
}

pub const SAMPLES: &[Sketch] = &[
    Sketch {
        id: "canh-ngu-tinh",
        title: "Nghệ thuật tả cảnh ngụ tình trong Truyện Kiều",
        description: "Một cánh buồm ở xa nói được điều mà chữ “buồn” không nói nổi.",
        tags: &[KIEU, NGUYEN_DU, PHAN_TICH, KY_THUAT],
        frames: &[
            Frame {
                blocks: &[verse(
                    "Buồn trông cửa bể chiều hôm,\nThuyền ai thấp thoáng cánh buồm xa xa?",
                    "Nguyễn Du, Truyện Kiều, câu 1047–1048",
                )],
            },
            Frame {
                blocks: &[editor(
                    "Không câu nào nói Kiều nhớ nhà. Nhưng cánh buồm cứ ở xa, và không biết là của ai.",
                )],
            },
            Frame {
                blocks: &[
                    verse(
                        "Cảnh nào cảnh chẳng đeo sầu,\nNgười buồn cảnh có vui đâu bao giờ!",
                        "Nguyễn Du, Truyện Kiều, câu 1243–1244",
                    ),
                    editor("Gần hai trăm câu sau, Nguyễn Du tự gọi tên cách viết ấy."),
                ],
            },
            Frame {
                blocks: &[editor(
                    "Cảnh không tự buồn. Người nhìn chọn nhìn thứ gì, và thứ được chọn nói thay lòng người.",
                )],
            },
        ],
        prompt: "Tả một ô cửa sổ qua mắt người đang chờ tin. Đừng viết chữ “buồn” hay “lo”.",
        art: Some(BOAT),
    },
    Sketch {
        id: "nguyen-du-luu-lac",
        title: "Nguyễn Du và những năm tháng lưu lạc",
        description: "Trước khi viết về một người bị xô đẩy, ông đã sống mười năm như thế.",
        tags: &[NGUYEN_DU, TAC_GIA, TIEU_SU],
        frames: &[
            Frame {
                blocks: &[editor(
                    "Cuối thế kỷ 18, nhà Lê sụp đổ. Nguyễn Du, con một nhà quan lớn ở Thăng Long, về sống nhờ quê vợ ở Thái Bình.",
                )],
            },
            Frame {
                blocks: &[editor(
                    "Người đời sau gọi quãng ấy là “mười năm gió bụi”. Thơ chữ Hán của ông thời này hay nhắc tóc bạc, cơn ốm và cảnh ở nhờ.",
                )],
            },
            Frame {
                blocks: &[
                    verse(
                        "Trải qua một cuộc bể dâu,\nNhững điều trông thấy mà đau đớn lòng.",
                        "Nguyễn Du, Truyện Kiều, câu 3–4",
                    ),
                    editor(
                        "Hai câu gần đầu Truyện Kiều có thể đọc như lời của chính quãng đời đó.",
                    ),
                ],
            },
        ],
        prompt: "Kể về một người vừa mất chỗ ở quen thuộc. Chỉ nói về một món đồ người ấy mang theo.",
        art: None,
    },
    Sketch {
        id: "nguyen-du-gap-kafka",
        title: "Nếu Nguyễn Du gặp Kafka",
        description: "Hai người khách, một quán nước, và hai nhân vật không biết mình có tội gì.",
        tags: &[NGUYEN_DU, KAFKA, NGAU_HUNG],
        frames: &[
            Frame {
                blocks: &[editor(
                    "Một quán nước ven đường. Hai người khách đều đến sớm, và đều không biết mình đang đợi ai.",
                )],
            },
            Frame {
                blocks: &[editor(
                    "– Nhân vật của ông bị bắt vì tội gì?\n– Không ai nói cho anh ta biết. Còn cô gái của ông?\n– Cha cô bị vu oan. Giá chuộc là ba trăm lạng.",
                )],
            },
            Frame {
                blocks: &[editor(
                    "Họ im lặng khá lâu. Cách nhau hơn một thế kỷ, cả hai cùng viết về người bị một guồng máy gọi đúng tên mình.",
                )],
            },
        ],
        prompt: "Cho hai nhân vật từ hai cuốn sách bạn thích ngồi chung một bàn. Viết ba câu thoại.",
        art: Some(TABLE),
    },
    Sketch {
        id: "tho-ve-nguyen-du",
        title: "Một bài thơ viết về Nguyễn Du",
        description: "Ông từng hỏi ba trăm năm nữa ai sẽ khóc mình. Đây là một câu trả lời nhỏ.",
        tags: &[NGUYEN_DU, THO, SANG_TAC],
        frames: &[
            Frame {
                blocks: &[verse(
                    "Người đi qua bến không đò,\nhỏi thăm cỏ, cỏ vàng khô không lời.\nBa trăm năm nữa, ai ngồi\nđọc câu thơ cũ, thấy người còn đau.",
                    "Ban biên tập Vink",
                )],
            },
            Frame {
                blocks: &[verse(
                    "Đèn khuya một ngọn, trang đầu,\ngió lùa qua chữ, chữ rầu hơn đêm.\nGấp trang lại, tiếng mưa thêm:\nTố Như ơi, có ai tìm được đâu.",
                    "Ban biên tập Vink",
                )],
            },
            Frame {
                blocks: &[editor(
                    "Tố Như là tên tự của Nguyễn Du. Con số ba trăm năm lấy từ bài thơ chữ Hán ông viết khi đọc về nàng Tiểu Thanh.",
                )],
            },
        ],
        prompt: "Viết bốn câu gửi một người đã mất mà bạn chỉ biết qua sách.",
        art: None,
    },
    Sketch {
        id: "tac-pham-nobel",
        title: "Điều gì làm nên một tác phẩm đoạt giải Nobel?",
        description: "Câu hỏi có một chỗ sai ngay từ đầu, và chỗ sai ấy đáng đọc hơn câu trả lời.",
        tags: &[NOBEL, GIAI_THUONG, PHE_BINH],
        frames: &[
            Frame {
                blocks: &[editor(
                    "Di chúc năm 1895 của Alfred Nobel dành giải văn chương cho người viết ra tác phẩm xuất sắc nhất “theo một hướng lý tưởng”.",
                )],
            },
            Frame {
                blocks: &[editor(
                    "Hơn một trăm năm sau, người ta vẫn tranh luận “hướng lý tưởng” nghĩa là gì.",
                )],
            },
            Frame {
                blocks: &[editor(
                    "Giải thường được trao cho một người viết, không phải cho một cuốn sách. Lời tuyên dương gọi tên một cách nhìn.",
                )],
            },
            Frame {
                blocks: &[editor(
                    "Câu hỏi hay hơn có lẽ là: người này cho ta nhìn thấy điều gì mà trước đó chưa có tên?",
                )],
            },
        ],
        prompt: "Chọn một cuốn sách bạn yêu. Viết một câu tuyên dương cho nó, không dùng chữ “hay”.",
        art: None,
    },
    Sketch {
        id: "kafka-bat-an",
        title: "Cách Kafka tạo cảm giác bất an trong văn xuôi",
        description: "Chuyện lạ nhất được kể bằng giọng bình thường nhất.",
        tags: &[KAFKA, KY_THUAT, PHAN_TICH],
        frames: &[
            Frame {
                blocks: &[passage(
                    "Một sáng nọ, Gregor Samsa tỉnh dậy sau những giấc mơ bất an và thấy mình đã biến thành một con bọ khổng lồ ngay trên giường.",
                    "Franz Kafka, Hóa thân, 1915. Bản dịch thử của Preview",
                )],
            },
            Frame {
                blocks: &[editor(
                    "Chuyện không thể tin được nằm ngay câu đầu, bằng giọng của một bản báo cáo. Không có tiếng hét nào.",
                )],
            },
            Frame {
                blocks: &[editor(
                    "Ít dòng sau, Gregor lo trễ tàu đi làm. Nỗi bất an đến từ chỗ mọi thứ khác vẫn chạy như cũ.",
                )],
            },
        ],
        prompt: "Kể một việc không thể xảy ra bằng giọng của một lá đơn xin nghỉ phép.",
        art: Some(DOOR),
    },
    short!(
        "hugo-waterloo",
        "Những người khốn khổ: vì sao Victor Hugo dừng câu chuyện để tả trận Waterloo suốt hàng chục trang",
        "Một quãng rẽ dài, và lý do người đọc vẫn đi theo.",
        &[HUGO, KHON_KHO, HIEN_THUC, PHAP],
        "Hugo bỏ nhân vật lại và dẫn ta ra một cánh đồng đã im tiếng súng từ lâu.",
        "Khi quay về, ta hiểu vì sao một kẻ lục túi người chết lại quan trọng với cả câu chuyện.",
    ),
    short!(
        "dich-tho",
        "Dịch thơ là giữ lại điều gì?",
        "Vần, nhịp, hình ảnh, nghĩa. Hiếm khi giữ được cả bốn.",
        &[DICH_THUAT, THO, NGON_NGU],
        "Người dịch thơ luôn mất một thứ. Điều khó là chọn mất thứ gì.",
        "Có bản dịch giữ nghĩa mà mất tiếng hát. Có bản giữ tiếng hát và viết lại cả bài.",
    ),
    short!(
        // Stored in NFD on purpose: combining marks must render and fold like NFC.
        "luc-bat",
        "Lu\u{323}c ba\u{301}t đi bă\u{300}ng chân na\u{300}o",
        "Nhịp chẵn, vần lưng, và chỗ ngắt làm câu thơ khựng lại.",
        &[THI_PHAP, THO, KY_THUAT],
        "Câu sáu bước đều. Câu tám mang vần của câu sáu vào giữa lòng mình.",
        "Ngắt lẻ một nhịp là đủ để người đọc thấy có chuyện.",
    ),
    short!(
        "ban-thao-bi-tu-choi",
        "Những bản thảo từng bị từ chối",
        "Thư từ chối không nói được cuốn sách sẽ đi tới đâu.",
        &[XUAT_BAN, GIAI_THOAI],
        "Nhà xuất bản đọc một bản thảo trong một buổi chiều. Người viết sống với nó nhiều năm.",
        "Một lời từ chối chỉ nói về buổi chiều ấy.",
    ),
    short!(
        "tu-trang-sach-len-man-anh",
        "Từ trang sách lên màn ảnh, câu văn đi đâu?",
        "Phim không có “anh nghĩ rằng”. Nó phải tìm một cánh tay, một khoảng lặng.",
        &[CHUYEN_THE, PHE_BINH],
        "Trong sách, nhân vật nghĩ. Trên phim, nhân vật rửa một cái cốc đã sạch.",
        "Chuyển thể hay không chép lại câu văn. Nó tìm một việc làm thay cho câu văn.",
    ),
    short!(
        "lang-man-va-hien-thuc",
        "Lãng mạn và hiện thực không ngồi ở hai đầu bàn",
        "Hai trường phái thường được dạy như đối thủ. Các trang viết thì không biết điều đó.",
        &[TRUONG_PHAI, LICH_SU, HIEN_THUC],
        "Tên gọi trường phái thường đến sau khi sách đã in.",
        "Một trang tả mưa có thể rất thật và rất mơ cùng một lúc.",
    ),
    short!(
        "im-lang",
        "Im lặng cũng là một câu thoại",
        "Khi nhân vật không trả lời, người đọc trả lời thay.",
        &[CHIEM_NGHIEM, KY_THUAT],
        "“Anh có yêu em không?” Anh ta đi tắt bếp.",
        "Người viết vừa để trống một chỗ. Người đọc tự bước vào đó.",
    ),
    short!(
        "truyen-kieu-may-ban",
        "Truyện Kiều có bao nhiêu bản?",
        "Không còn bản chép tay của tác giả. Mỗi bản in là một lần đoán.",
        &[KIEU, NGUYEN_DU, LICH_SU],
        "Cùng một câu, bản này chép khác bản kia một chữ. Một chữ đủ đổi cả giọng.",
        "Đọc Kiều hôm nay là đọc cả công của những người đã so từng bản.",
    ),
    short!(
        "tu-lay",
        "Từ láy làm được gì mà từ đơn không làm được?",
        "“Buồn” là một trạng thái. “Buồn buồn” là một buổi chiều.",
        &[NGON_NGU, KY_THUAT],
        "“Xa” là khoảng cách. “Xa xa” là người đang đứng nhìn.",
        "Từ láy kéo dài âm thanh, và kéo theo cả thời gian của người đọc.",
    ),
    short!(
        "kafka-va-max-brod",
        "Người bạn không đốt bản thảo của Kafka",
        "Kafka dặn đốt hết. Max Brod đã không làm.",
        &[KAFKA, GIAI_THOAI, TIEU_SU],
        "Phần lớn những gì ta đọc của Kafka hôm nay tồn tại vì một lời dặn không được nghe theo.",
        "Ta mang ơn Brod, và vẫn nên thấy hơi áy náy.",
    ),
    short!(
        "cau-dai",
        "Câu văn dài của Hugo thở bằng dấu phẩy",
        "Đọc thành tiếng một lần là thấy.",
        &[HUGO, PHAP, KY_THUAT],
        "Mỗi dấu phẩy là một bậc thang. Người đọc leo mà không hay.",
        "Dấu chấm đến muộn, nên khi đến nó nặng như một cánh cửa.",
    ),
    short!(
        "ten-nhan-vat",
        "Đặt tên cho một người chưa từng tồn tại",
        "Cái tên đến trước tính cách, hay ngược lại?",
        &[CHIEM_NGHIEM, SANG_TAC],
        "Có nhân vật đứng yên cho tới khi được gọi đúng tên.",
        "Thử đổi tên nhân vật chính. Nếu truyện không đổi, tên cũ chưa làm gì cả.",
    ),
];
