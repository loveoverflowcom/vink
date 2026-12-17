//! Original Vink drawings inherit the theme. Keep the textured #258 WebPs at
//! their intrinsic ratio and use simpler, square drawings for the two /me rows.
use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyArtwork {
    NoResults,
    /// Desk private first-use only (#259).
    FirstDraft,
    NoPublicWorks,
    NoCollections,
    Saved,
    Inbox,
    Discussion,
    Following,
    Endorsers,
    Ranking,
    RecentPreview,
    SavedPreview,
}

impl EmptyArtwork {
    pub(crate) fn render(self) -> AnyView {
        let (name, outline, accent) = match self {
            Self::NoResults => return webp("/pkg/empty/vink-empty-no-results.webp"),
            Self::FirstDraft => return webp("/pkg/empty/vink-empty-first-draft.webp"),
            Self::RecentPreview => return miniature("recent", HISTORY),
            Self::SavedPreview => return miniature("bookmark", BOOKMARK),
            Self::NoPublicWorks => ("works", NOTEBOOK, NIB),
            Self::NoCollections => ("collections", BOOKS, RIBBON),
            Self::Saved => ("saved", JOURNAL, BOOKMARK_RIBBON),
            Self::Inbox => ("inbox", LETTER, SEAL),
            Self::Discussion => ("discussion", TEA_FOR_TWO, QUOTE_AND_HEART),
            Self::Following => ("following", FLIGHT, WING),
            Self::Endorsers => ("endorsers", RIPPLES, INK),
            Self::Ranking => ("ranking", LAUREL, STAR),
        };
        view! {
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 120"
                width="160" height="120" aria-hidden="true" focusable="false"
                data-illustration=name fill="none" stroke="currentColor"
                stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                <path d=outline />
                <path d=accent fill="currentColor" fill-rule="evenodd" stroke="none" />
                <path d="M55 12Q56 20 62 21Q56 22 55 30Q54 22 48 21Q54 20 55 12Z
                    M71 14Q71 18 75 19Q71 20 71 24Q70 20 67 19Q70 18 71 14Z"
                    stroke-width="1.5" />
                <path d="M25 78Q16 64 19 45M18 58Q5 54 7 43Q18 47 18 58Z
                    M19 49Q15 37 28 29Q30 42 19 49Z M19 65Q20 54 31 53Q30 62 19 65Z"
                    stroke-width="1.6" />
                <circle cx="39" cy="32" r="1.8" fill="currentColor" stroke="none" />
            </svg>
        }
        .into_any()
    }
}

// The lifted pen leaves a break in the far edge of the page.
const NOTEBOOK: &str = "
    M79 55Q62 39 36 46L21 91Q51 82 79 99Q104 82 137 91L125 56
    M79 55Q92 42 113 45M79 55V99
    M25 91L21 99Q46 91 72 103Q79 111 86 103Q110 91 137 99L133 91
    M39 58Q54 55 68 62M36 68Q53 65 68 72M33 78Q46 75 56 79
    M105 63L136 16Q141 9 147 14Q152 18 147 25L116 71Z
    M109 57L120 65M132 22L145 31Q149 34 146 39L137 52
    M93 84Q98 85 102 84";
const NIB: &str = "
    M106 65L115 71Q112 75 111 80L97 83L99 70Q103 69 106 65Z
    M97 83L104 74A2 2 0 1 1 105.5 75Z";

const BOOKS: &str = "
    M32 57Q26 48 36 44L106 33Q110 32 114 34L144 45L72 58Z
    M34 45L72 58Q66 63 72 71L34 59Q31 58 32 57
    M72 71L103 66M116 64L144 59Q139 52 144 45
    M78 64L103 60M116 58L137 54
    M33 59L24 62Q18 68 25 76L65 89L142 76Q137 70 142 62L137 60
    M24 62L65 75L103 69M116 67L142 62M65 75Q59 82 65 89
    M71 81L99 76M121 73L135 70
    M29 78L24 80Q18 87 25 94L65 107L144 94Q139 88 144 80L137 77
    M24 80L65 93L144 80M65 93Q59 100 65 107M71 99L137 88
    M43 49Q40 54 43 61M49 51Q46 56 49 63
    M34 66Q31 71 34 78M39 68Q36 73 39 80
    M34 84Q31 89 34 96M39 86Q36 91 39 98
    M68 46L90 42L104 47";
const RIBBON: &str = "M104 52L117 49Q114 55 117 78L110 74L104 81Q102 61 104 52Z";

fn webp(src: &'static str) -> AnyView {
    view! {
        <img class="vk-empty-state__art" src=crate::asset_url(src) alt="" width="512" height="427" decoding="async" />
    }.into_any()
}

fn miniature(name: &'static str, outline: &'static str) -> AnyView {
    view! {
        <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40" width="40" height="40"
            aria-hidden="true" focusable="false" data-illustration=name fill="none"
            stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
            <path d=outline />
        </svg>
    }
    .into_any()
}

// Clock tucked into an open book, and a ribbon folded over a bound volume.
const HISTORY: &str = "
    M4 14Q12 12 19 17V35Q12 30 3 32Z M19 35Q26 30 36 32L35 22
    M7 19Q11 18 15 21M7 24Q11 23 15 26M23 27L30 25
    M20 11A8 8 0 1 1 21 17M16 8L20 12L24 8M28 7V12L32 14";
const BOOKMARK: &str = "
    M30 5H10Q6 5 6 10V31Q6 27 10 27H33V8Q33 5 30 5Z
    M6 31Q6 35 10 35H33Q31 31 33 27M11 31H27M11 6V26
    M19 5V21L24 17L29 21V5M3 10H1M36 20L39 17M36 24H39";

const JOURNAL: &str = "
    M38 48Q38 41 46 40L112 28Q119 27 120 35L132 86L61 100Q50 102 49 92Z
    M49 92Q48 85 57 83L128 69M55 83L44 41M62 91L92 85M113 81L125 79
    M62 52L84 48M64 59L79 56M65 65L74 63
    M123 20L128 12M131 26L142 22M136 33L143 34M40 104H129";
const BOOKMARK_RIBBON: &str = "M86 33L102 30L116 95L106 89L99 99Z";

// An opened envelope. Leave the letter edges clear where the flaps meet.
const LETTER: &str = "
    M34 61L49 50M72 32L81 25Q85 22 89 25L100 33M122 50L137 61
    M49 70V38Q49 33 54 33H117Q122 33 122 38V70
    M63 46H106M63 54H96M63 62H81
    M34 61V99Q34 105 41 105H130Q137 105 137 99V61
    L98 84M34 61L73 84M36 102L75 83M96 83L135 102
    M131 37L140 31M134 44L145 43M125 28L128 20";
const SEAL: &str = "
    M85 94C65 82 78 71 85 80C93 71 105 82 85 94Z";

// Two cups wait on a closed book; the bubble opens with the quotation mark of the brand.
const TEA_FOR_TWO: &str = "
    M124 12C98 12 98 41 115 42Q116 46 110 50Q119 49 124 43C150 42 151 12 124 12Z M41 63H75V74C75
    84 69 89 58 89C47 89 41 84 41 74Z M41 67C31 64 30 80 43 80 M91 63H125V74C125 84 119 89 108
    89C97 89 91 84 91 74Z M125 67C135 64 136 80 123 80 M47 63Q58 69 69 63M97 63Q108 69 119 63 M53
    56Q49 51 53 46Q57 41 53 36M63 56Q59 51 63 46Q66 42 64 38 M35 92H132 M40 92Q30 92 30 100.5Q30
    109 40 109H138 M132 92Q138 92 138 96H41Q36 96 36 100.5Q36 105 41 105H138 M138 96Q134 100.5
    138 105M47 100.5H96";
const QUOTE_AND_HEART: &str = "
    M117 31C112.5 31 112 25 115 22.5Q117 20.8 119.5 20.6Q117.6 22.4 117.6 24.3C121.5 24.6 121 31
    117 31Z M128 31C123.5 31 123 25 126 22.5Q128 20.8 130.5 20.6Q128.6 22.4 128.6 24.3C132.5 24.6
    132 31 128 31ZM58 82C50 77 54 71.5 58 75.5C62 71.5 66 77 58 82Z M112 105H121V117L116.5
    113.5L112 117Z";

// A paper plane leaves the fold of a book.
const FLIGHT: &str = "
    M73 43L146 14L124 68L103 52L91 64L93 49Z M93 49L146 14L103 52
    M30 81Q53 74 77 87Q100 74 124 81L136 101Q105 94 77 107Q52 94 19 101Z
    M77 87V107M40 87Q53 85 65 90M91 90Q101 86 113 87
    M76 79L71 75M64 69C52 55 69 49 73 59C77 71 49 71 46 59M46 52L48 48";
const WING: &str = "M91 64L93 49L146 14L103 52Z";

const RIPPLES: &str = "
    M75 72C46 74 44 85 85 85C127 85 126 74 96 72
    M56 68C2 79 54 97 109 91C142 87 148 74 115 69
    M27 88Q44 104 98 100M111 99Q134 97 147 86
    M81 49L86 32L105 25L119 40L111 57L92 61Z
    M105 25L120 12Q124 8 128 12L139 23Q143 27 138 31L119 40
    M81 49L79 64L92 61M79 64L94 49A3 3 0 1 0 93 48";
const INK: &str = "M85 65C83 69 74 78 85 79C96 78 87 69 85 65Z M105 25L110 21L124 36L119 40Z";

const LAUREL: &str = "
    M72 100Q118 91 127 51M98 100Q52 91 43 51
    M46 61Q30 56 36 41Q48 45 46 61Z M52 73Q47 59 57 53Q63 64 52 73Z
    M57 80Q42 82 37 68Q52 66 57 80Z M72 91Q59 89 62 73Q75 77 72 91Z
    M78 94Q67 108 52 96Q61 87 78 94Z
    M124 61Q140 56 134 41Q122 45 124 61Z M118 73Q123 59 113 53Q107 64 118 73Z
    M113 80Q128 82 133 68Q118 66 113 80Z M98 91Q111 89 108 73Q95 77 98 91Z
    M92 94Q103 108 118 96Q109 87 92 94Z
    M67 35L63 29M103 35L108 28M85 27V18";
const STAR: &str = "M85 36L92 50L108 52L96 63L99 79L85 71L71 79L74 63L62 52L78 50Z
    M85 43L80 54L70 55L78 62L76 72L85 67L94 72L92 62L100 55L90 54Z";
