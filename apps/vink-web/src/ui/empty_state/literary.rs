//! Original Vink line drawings. A shared 160 × 120 canvas keeps the two
//! silhouettes aligned. All colour comes from the host, including forced colours.
use leptos::prelude::*;

pub(super) enum Illustration {
    Works,
    Collections,
}

impl Illustration {
    pub(super) fn render(self) -> AnyView {
        let (name, outline, accent) = match self {
            Self::Works => ("works", NOTEBOOK, NIB),
            Self::Collections => ("collections", BOOKS, RIBBON),
        };
        view! {
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 120"
                width="160" height="120" aria-hidden="true" focusable="false"
                data-illustration=name fill="none" stroke="currentColor"
                stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                <path d=outline />
                <path d=accent fill="currentColor" fill-rule="evenodd" stroke="none" />
                <path d="M55 12Q56 20 62 21Q56 22 55 30Q54 22 48 21Q54 20 55 12Z
                    M74 29Q74 33 78 34Q74 35 74 39Q73 35 70 34Q73 33 74 29Z"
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
