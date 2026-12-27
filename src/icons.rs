//! Keyline Icons (https://keylineicons.com) rendered inline as Rune vector shapes.
//!
//! Rounded `duotone` style from Keyline Icons 4.1.0 (24x24 grid, MIT License — see
//! `THIRD_PARTY.md`). Extracted offline from `@keyline-icons/mcp`; no JS/runtime code.

use rune::{Color, El, FillRule, LineCap, LineJoin, Shape, StrokeStyle, el};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Note,
    Folder,
    FolderPlus,
    Checklist,
    Bell,
    Plus,
    Minus,
    Search,
    Trash,
    Pin,
    Sun,
    Moon,
    Settings,
    ChevronUp,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    Close,
    Clock,
    Calendar,
    Download,
    Play,
    Volume,
    VolumeMute,
    Edit,
    Check,
    Flag,
    Inbox,
    Sparkles,
    Cloud,
    Sync,
    Share,
    Device,
    ListBullet,
    ListNumbered,
    Quote,
    Keyboard,
    History,
    Comment,
    Paperclip,
    File,
    Image,
    Upload,
}

/// One vector layer of a Keyline icon. Filled layers carry the muted duotone tint;
/// stroked layers carry the 2-unit keyline (scaled to the rendered point size).
#[derive(Clone, Copy, Debug)]
pub struct IconPart {
    pub d: &'static str,
    pub fill: bool,
    pub even_odd: bool,
    pub muted: bool,
    pub miter: bool,
}

impl Icon {
    /// The upstream Keyline Icons name for this glyph.
    pub fn keyline_name(self) -> &'static str {
        match self {
            Icon::Note => "file-text",
            Icon::Folder => "folder",
            Icon::FolderPlus => "folder-plus",
            Icon::Checklist => "list-checks",
            Icon::Bell => "bell",
            Icon::Plus => "plus",
            Icon::Minus => "minus",
            Icon::Search => "search",
            Icon::Trash => "bin",
            Icon::Pin => "pin",
            Icon::Sun => "sun",
            Icon::Moon => "moon",
            Icon::Settings => "settings",
            Icon::ChevronUp => "chevron-up",
            Icon::ChevronDown => "chevron-down",
            Icon::ChevronLeft => "chevron-left",
            Icon::ChevronRight => "chevron-right",
            Icon::Close => "x",
            Icon::Clock => "clock",
            Icon::Calendar => "calendar",
            Icon::Download => "download",
            Icon::Play => "play",
            Icon::Volume => "volume",
            Icon::VolumeMute => "volume-x",
            Icon::Edit => "pen",
            Icon::Check => "check",
            Icon::Flag => "flag",
            Icon::Inbox => "inbox",
            Icon::Sparkles => "sparkles",
            Icon::Cloud => "cloud",
            Icon::Sync => "refresh-cw",
            Icon::Share => "share",
            Icon::Device => "monitor",
            Icon::ListBullet => "list",
            Icon::ListNumbered => "list-ordered",
            Icon::Quote => "quote",
            Icon::Keyboard => "keyboard",
            Icon::History => "history",
            Icon::Comment => "message-square",
            Icon::Paperclip => "paperclip",
            Icon::File => "file",
            Icon::Image => "image",
            Icon::Upload => "upload",
        }
    }

    /// The SVG layers of this glyph in its rounded duotone style.
    pub fn parts(self) -> &'static [IconPart] {
        match self {
            Icon::Note => NOTE,
            Icon::Folder => FOLDER,
            Icon::FolderPlus => FOLDER_PLUS,
            Icon::Checklist => CHECKLIST,
            Icon::Bell => BELL,
            Icon::Plus => PLUS,
            Icon::Minus => MINUS,
            Icon::Search => SEARCH,
            Icon::Trash => TRASH,
            Icon::Pin => PIN,
            Icon::Sun => SUN,
            Icon::Moon => MOON,
            Icon::Settings => SETTINGS,
            Icon::ChevronUp => CHEVRON_UP,
            Icon::ChevronDown => CHEVRON_DOWN,
            Icon::ChevronLeft => CHEVRON_LEFT,
            Icon::ChevronRight => CHEVRON_RIGHT,
            Icon::Close => CLOSE,
            Icon::Clock => CLOCK,
            Icon::Calendar => CALENDAR,
            Icon::Download => DOWNLOAD,
            Icon::Play => PLAY,
            Icon::Volume => VOLUME,
            Icon::VolumeMute => VOLUME_MUTE,
            Icon::Edit => EDIT,
            Icon::Check => CHECK,
            Icon::Flag => FLAG,
            Icon::Inbox => INBOX,
            Icon::Sparkles => SPARKLES,
            Icon::Cloud => CLOUD,
            Icon::Sync => SYNC,
            Icon::Share => SHARE,
            Icon::Device => DEVICE,
            Icon::ListBullet => LIST_BULLET,
            Icon::ListNumbered => LIST_NUMBERED,
            Icon::Quote => QUOTE,
            Icon::Keyboard => KEYBOARD,
            Icon::History => HISTORY,
            Icon::Comment => COMMENT,
            Icon::Paperclip => PAPERCLIP,
            Icon::File => FILE,
            Icon::Image => IMAGE,
            Icon::Upload => UPLOAD,
        }
    }
}

// file-text
const NOTE: &[IconPart] = &[
    IconPart {
        d: r#"M14 1C14.2652 1 14.5195 1.1054 14.707 1.293L20.707 7.293C20.8946 7.4805 21 7.7348 21 8V18C21 20.7614 18.7614 23 16 23H8C5.2386 23 3 20.7614 3 18V6C3 3.2386 5.2386 1 8 1H14Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M20 8L14 2M14 2L14 5C14 6.6569 15.3431 8 17 8L20 8M8 13L12 13M8 17L16 17"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// folder
const FOLDER: &[IconPart] = &[IconPart {
    d: r#"M3 7C3 5.3431 4.3431 4 6 4L8.6716 4C9.202 4 9.7107 4.2107 10.0858 4.5858L11.4142 5.9142C11.7893 6.2893 12.298 6.5 12.8284 6.5L18 6.5C19.6569 6.5 21 7.8431 21 9.5L21 17C21 18.6569 19.6569 20 18 20L6 20C4.3431 20 3 18.6569 3 17Z"#,
    fill: false,
    even_odd: false,
    muted: false,
    miter: false,
}];

// folder-plus
const FOLDER_PLUS: &[IconPart] = &[
    IconPart {
        d: r#"M2 7C2 4.7909 3.7909 3 6 3L8.6716 3C9.4672 3 10.2303 3.3161 10.7929 3.8787L12.1213 5.2071C12.3089 5.3946 12.5632 5.5 12.8284 5.5L18 5.5C20.2091 5.5 22 7.2909 22 9.5L22 10C22 10.5523 21.5523 11 21 11L14 11C12.3431 11 11 12.3431 11 14L11 20C11 20.5523 10.5523 21 10 21L6 21C3.7909 21 2 19.2091 2 17Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M18 14L18 20M15 17L21 17"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// list-checks
const CHECKLIST: &[IconPart] = &[
    IconPart {
        d: r#"M12 7L22 7M12 17L22 17"#,
        fill: false,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M2 7L4 9L8 5M2 17L4 19L8 15"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// bell
const BELL: &[IconPart] = &[
    IconPart {
        d: r#"M12 2C15.3137 2 18 4.68629 18 8C18 10.3517 18.4669 11.6977 18.8944 12.5528C19.1215 13.007 19.3311 13.3166 19.545 13.673C19.7216 13.9674 20 14.4387 20 15C20 16.1046 19.1046 17 18 17H6C4.8954 17 4 16.1046 4 15C4 14.4387 4.2784 13.9674 4.455 13.673C4.6689 13.3166 4.8785 13.007 5.1056 12.5528C5.5331 11.6977 6 10.3517 6 8C6 4.68629 8.68629 2 12 2Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M10.2679 20C10.6252 20.6188 11.2855 21 12 21C12.7145 21 13.3748 20.6188 13.7321 20"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// plus
const PLUS: &[IconPart] = &[IconPart {
    d: r#"M5 12H19M11.995 19.005V5.005"#,
    fill: false,
    even_odd: false,
    muted: false,
    miter: false,
}];

// minus
const MINUS: &[IconPart] = &[IconPart {
    d: r#"M5 12H19"#,
    fill: false,
    even_odd: false,
    muted: false,
    miter: false,
}];

// search
const SEARCH: &[IconPart] = &[
    IconPart {
        d: r#"M10 2C14.4184 2 18 5.5816 18 10C18 14.4184 14.4184 18 10 18C5.5816 18 2 14.4184 2 10C2 5.5816 5.5816 2 10 2Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M15 15L21 21"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// bin
const TRASH: &[IconPart] = &[
    IconPart {
        d: r#"M5 6H19V19C19 21.2091 17.2091 23 15 23H9C6.79086 23 5 21.2091 5 19V6Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M10 2L14 2M4 7L20 7"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// pin
const PIN: &[IconPart] = &[
    IconPart {
        d: r#"M8.1645 15.8355L3.9804 20.0196"#,
        fill: false,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M13.0265 2.5858C13.4015 2.2108 13.9102 2.0001 14.4407 2.0001C14.9711 2.0001 15.4798 2.2108 15.8549 2.5858L21.4142 8.1451C21.7892 8.5202 21.9999 9.0289 21.9999 9.5593C21.9999 10.0898 21.7892 10.5985 21.4142 10.9735L20.039 12.3487C19.6639 12.7238 19.1552 12.9345 18.6248 12.9345C18.0943 12.9345 17.5856 12.7238 17.2105 12.3487L16.8814 12.0196L15.2304 13.6706C15.814 15.5889 16.1198 17.581 16.1385 19.5861C16.1386 19.5923 16.1386 19.5985 16.1386 19.6048C16.1386 20.1352 15.9279 20.6439 15.5528 21.019L15.1575 21.4143C14.7825 21.7893 14.2737 22.0001 13.7433 22.0001C13.2129 22.0001 12.7042 21.7893 12.3291 21.4143L2.5857 11.6709C2.2107 11.2958 1.9999 10.7871 1.9999 10.2567C1.9999 9.7263 2.2107 9.2175 2.5857 8.8425L2.981 8.4472C3.3561 8.0721 3.8648 7.8614 4.3952 7.8614C4.4015 7.8614 4.4077 7.8614 4.4139 7.8615C6.419 7.8802 8.4111 8.186 10.3294 8.7696L11.9804 7.1186L11.6513 6.7895C11.2762 6.4144 11.0655 5.9057 11.0655 5.3752C11.0655 4.8448 11.2762 4.3361 11.6513 3.961L13.0265 2.5858Z"#,
        fill: true,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// sun
const SUN: &[IconPart] = &[
    IconPart {
        d: r#"M17.5 12C17.5 15.0377 15.0377 17.5 12 17.5C8.9624 17.5 6.5 15.0377 6.5 12C6.5 8.9624 8.9624 6.5 12 6.5C15.0377 6.5 17.5 8.9624 17.5 12Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M20.5 12L22 12M18.0104 18.0104L19.0711 19.0711M12 20.5L12 22M5.9896 18.0104L4.9289 19.0711M3.5 12L2 12M5.9896 5.9896L4.9289 4.9289M12 3.5L12 2M18.0104 5.9896L19.0711 4.9289"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// moon
const MOON: &[IconPart] = &[IconPart {
    d: r#"M21 12C21 16.9706 16.9706 21 12 21C7.0294 21 3 16.9706 3 12C3 7.0294 7.0294 3 12 3C9.9618 5.5477 10.1652 9.2206 12.4723 11.5277C14.7794 13.8348 18.4523 14.0382 21 12Z"#,
    fill: false,
    even_odd: false,
    muted: false,
    miter: false,
}];

// settings
const SETTINGS: &[IconPart] = &[
    IconPart {
        d: r#"M12.6613 1C13.9228 1 14.9584 1.96 15.1096 3.19L15.3439 5.12C15.3448 5.12 15.3463 5.13 15.3478 5.14L15.3713 5.24C15.3734 5.25 15.3757 5.26 15.3791 5.26C15.4195 5.37 15.4927 5.45 15.5822 5.51L15.5851 5.51L15.7375 5.6C15.7434 5.6 15.7498 5.61 15.756 5.61L15.8107 5.63C15.8178 5.64 15.8258 5.64 15.8332 5.64C15.933 5.67 16.0404 5.67 16.1359 5.63L17.9035 4.86C19.0639 4.36 20.3958 4.83 21.0119 5.92L21.673 7.09C22.2453 8.11 22.0458 9.39 21.2053 10.17L21.0217 10.33L19.5099 11.5L19.4982 11.5C19.4884 11.51 19.4807 11.52 19.4767 11.53L19.4201 11.58C19.3492 11.67 19.3058 11.88 19.3058 12C19.3058 12.17 19.3836 12.4 19.5002 12.49L21.0314 13.68L21.206 13.83L21.3571 13.98C22.0679 14.77 22.2092 15.96 21.673 16.91L21.0119 18.08C20.3957 19.17 19.0649 19.64 17.9045 19.14L16.1349 18.37C16.006 18.32 15.8589 18.33 15.7365 18.4L15.5929 18.48C15.5908 18.48 15.5883 18.49 15.5861 18.49L15.5754 18.49C15.4547 18.57 15.3663 18.7 15.3469 18.86L15.1096 20.81C14.9584 22.04 13.9228 23 12.6613 23H11.339C10.0773 23 9.0401 22.04 8.8888 20.81L8.6525 18.86L8.6496 18.85L8.6437 18.82L8.6359 18.79L8.6115 18.72C8.6089 18.71 8.6062 18.7 8.6027 18.7C8.5622 18.61 8.4994 18.54 8.423 18.5C8.4205 18.49 8.4181 18.49 8.4152 18.49L8.4084 18.48L8.2619 18.4C8.1394 18.33 7.9916 18.32 7.8635 18.37L6.0959 19.14C5.0106 19.6 3.7699 19.22 3.1105 18.27L2.9821 18.07L2.3254 16.91C1.7152 15.82 1.9819 14.44 2.9689 13.68L4.4992 12.49C4.5053 12.49 4.5113 12.48 4.5168 12.48L4.5637 12.43C4.5693 12.43 4.5753 12.42 4.5803 12.42C4.6503 12.33 4.6935 12.12 4.6935 12C4.6935 11.88 4.6504 11.67 4.5803 11.58L4.5637 11.57L4.5168 11.52C4.5113 11.52 4.5053 11.51 4.4992 11.51L2.9689 10.32C1.9819 9.56 1.7152 8.18 2.3254 7.09L2.9819 5.93L3.1115 5.73C3.7711 4.78 5.011 4.4 6.0959 4.86L7.9107 5.65C8.0121 5.66 8.2465 5.61 8.3378 5.56C8.4621 5.48 8.6315 5.3 8.6515 5.14L8.8888 3.19C9.0401 1.96 10.0773 1 11.339 1H12.6613Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M12 8.5C13.933 8.5 15.5 10.07 15.5 12C15.5 13.93 13.933 15.5 12 15.5C10.067 15.5 8.5 13.93 8.5 12C8.5 10.07 10.067 8.5 12 8.5ZM12 10.5C11.1716 10.5 10.5 11.17 10.5 12C10.5 12.83 11.1716 13.5 12 13.5C12.8284 13.5 13.5 12.83 13.5 12C13.5 11.17 12.8284 10.5 12 10.5Z"#,
        fill: true,
        even_odd: true,
        muted: false,
        miter: false,
    },
];

// chevron-up
const CHEVRON_UP: &[IconPart] = &[IconPart {
    d: r#"M6 15L12 9L18 15"#,
    fill: false,
    even_odd: false,
    muted: false,
    miter: false,
}];

// chevron-down
const CHEVRON_DOWN: &[IconPart] = &[IconPart {
    d: r#"M6 9L12 15L18 9"#,
    fill: false,
    even_odd: false,
    muted: false,
    miter: false,
}];

// chevron-left
const CHEVRON_LEFT: &[IconPart] = &[IconPart {
    d: r#"M15 6L9 12L15 18"#,
    fill: false,
    even_odd: false,
    muted: false,
    miter: false,
}];

// chevron-right
const CHEVRON_RIGHT: &[IconPart] = &[IconPart {
    d: r#"M9 6L15 12L9 18"#,
    fill: false,
    even_odd: false,
    muted: false,
    miter: false,
}];

// x
const CLOSE: &[IconPart] = &[IconPart {
    d: r#"M7 7L17 17M17 7L7 17"#,
    fill: false,
    even_odd: false,
    muted: false,
    miter: false,
}];

// clock
const CLOCK: &[IconPart] = &[
    IconPart {
        d: r#"M12 1C18.0751 1 23 5.9249 23 12C23 18.0751 18.0751 23 12 23C5.9249 23 1 18.0751 1 12C1 5.9249 5.9249 1 12 1Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M12 6L12 12L17 12"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// calendar
const CALENDAR: &[IconPart] = &[
    IconPart {
        d: r#"M6 4H18C20.2091 4 22 5.79086 22 8V18C22 20.2091 20.2091 22 18 22H6C3.79086 22 2 20.2091 2 18V8C2 5.79086 3.79086 4 6 4Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M7 11L17 11M8 3L8 7M16 3L16 7"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// download
const DOWNLOAD: &[IconPart] = &[
    IconPart {
        d: r#"M4 18L4 19C4 20.1046 4.8954 21 6 21L18 21C19.1046 21 20 20.1046 20 19L20 18"#,
        fill: false,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M12 3L12 14M8 10L12 14L16 10"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// play
const PLAY: &[IconPart] = &[IconPart {
    d: r#"M6 6C6 5.2291 6.4431 4.5268 7.1389 4.1949C7.8347 3.8629 8.6593 3.9605 9.2585 4.4456L17.6292 11.2228C17.8638 11.4127 18 11.6983 18 12C18 12.3017 17.8638 12.5873 17.6292 12.7772L9.2585 19.5544C8.6593 20.0395 7.8347 20.1371 7.1389 19.8051C6.4431 19.4732 6 18.7709 6 18Z"#,
    fill: false,
    even_odd: false,
    muted: false,
    miter: false,
}];

// volume
const VOLUME: &[IconPart] = &[
    IconPart {
        d: r#"M1 10C1 8.895431 1.895431 8 3 8L5.477658 8L8.3585 3.861189C9.477163 2.254043 12 3.045621 12 5.003765L12 18.996235C12 20.954379 9.477163 21.745957 8.3585 20.138811L5.477658 16L3 16C1.895431 16 1 15.104569 1 14Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M15.8044 6.9091C17.2058 8.2316 18 10.0732 18 12C18 13.9268 17.2058 15.7684 15.8044 17.0909M18.5498 4C20.7519 6.0782 22 8.9721 22 12C22 15.0279 20.7519 17.9218 18.5498 20"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// volume-x
const VOLUME_MUTE: &[IconPart] = &[
    IconPart {
        d: r#"M1 10C1 8.895431 1.895431 8 3 8L5.477658 8L8.3585 3.861189C9.477163 2.254043 12 3.045621 12 5.003765L12 18.996235C12 20.954379 9.477163 21.745957 8.3585 20.138811L5.477658 16L3 16C1.895431 16 1 15.104569 1 14Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M16 9L22 15M22 9L16 15"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// pen
const EDIT: &[IconPart] = &[
    IconPart {
        d: r#"M21.7308 8.3975L10.5639 19.5644C10.4681 19.6602 10.3539 19.7355 10.2281 19.7858L2.3714 22.9285C2.2533 22.9757 2.1272 23 2 23C1.4477 23 1 22.5523 1 22C1 21.8728 1.0243 21.7467 1.0715 21.6286L4.2142 13.7719C4.2645 13.6461 4.3398 13.5319 4.4356 13.4361L15.6025 2.2692C16.4152 1.4565 17.5174 1 18.6667 1C19.8159 1 20.9181 1.4565 21.7308 2.2692C22.5435 3.0819 23 4.1841 23 5.3333C23 6.4826 22.5435 7.5848 21.7308 8.3975Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M21.1921 8.9363L10.5639 19.5644C10.4681 19.6602 10.3539 19.7355 10.2281 19.7858L2.3714 22.9285C2.2533 22.9757 2.1272 23 2 23C1.4477 23 1 22.5523 1 22C1 21.8728 1.0243 21.7467 1.0715 21.6286L4.2142 13.7719C4.2645 13.6461 4.3398 13.5319 4.4356 13.4361L15.0638 2.808Z"#,
        fill: true,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// check
const CHECK: &[IconPart] = &[IconPart {
    d: r#"M5 12L9.66667 17L19 7"#,
    fill: false,
    even_odd: false,
    muted: false,
    miter: false,
}];

// flag
const FLAG: &[IconPart] = &[
    IconPart {
        d: r#"M3 13.3739C3 14.1691 3.4711 14.8888 4.2 15.2069C5.3986 15.73 6.6922 16 8 16C9.5593 16 11.0947 15.6162 12.4706 14.8824C13.5568 14.303 14.7689 14 16 14C16.805 14 17.6047 14.1296 18.3684 14.3838C18.5721 14.4516 18.7853 14.4861 19 14.4861C20.1046 14.4861 21 13.5907 21 12.4861L21 3.6261C21 2.8309 20.5289 2.1112 19.8 1.7931C18.6014 1.27 17.3078 1 16 1C14.4407 1 12.9053 1.3838 11.5294 2.1176C10.4432 2.697 9.2311 3 8 3C6.7689 3 5.5568 2.697 4.4706 2.1176C4.3258 2.0404 4.1641 2 4 2C3.4477 2 3 2.4477 3 3L3 13.3739Z"#,
        fill: true,
        even_odd: false,
        muted: false,
        miter: false,
    },
    IconPart {
        d: r#"M4 3L4 22"#,
        fill: false,
        even_odd: false,
        muted: true,
        miter: false,
    },
];

// inbox
const INBOX: &[IconPart] = &[
    IconPart {
        d: r#"M8.6794 3L15.3206 3C16.7118 3 18.0031 3.7229 18.7304 4.9089L22.4099 10.9089C22.7958 11.5381 23 12.2619 23 13L23 17C23 19.2091 21.2091 21 19 21L5 21C2.7909 21 1 19.2091 1 17L1 13C1 12.2619 1.2042 11.5381 1.5901 10.9089L5.2696 4.9089C5.9969 3.7229 7.2882 3 8.6794 3Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M2 13L8 13L10 16L14 16L16 13L22 13"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// sparkles
const SPARKLES: &[IconPart] = &[
    IconPart {
        d: r#"M16.3954 8.8125L17.6711 12.0472C17.722 12.176 17.824 12.278 17.9528 12.3289L21.1875 13.6046C21.7606 13.8306 22.1372 14.384 22.1372 15C22.1372 15.616 21.7606 16.1694 21.1875 16.3954L17.9528 17.6711C17.824 17.722 17.722 17.824 17.6711 17.9528L16.3954 21.1875C16.1694 21.7606 15.616 22.1372 15 22.1372C14.384 22.1372 13.8306 21.7606 13.6046 21.1875L12.3289 17.9528C12.278 17.824 12.176 17.722 12.0472 17.6711L8.8125 16.3954C8.2394 16.1694 7.8628 15.616 7.8628 15C7.8628 14.384 8.2394 13.8306 8.8125 13.6046L12.0472 12.3289C12.176 12.278 12.278 12.176 12.3289 12.0472L13.6046 8.8125C13.8306 8.2394 14.384 7.8628 15 7.8628C15.616 7.8628 16.1694 8.2394 16.3954 8.8125Z"#,
        fill: true,
        even_odd: false,
        muted: false,
        miter: false,
    },
    IconPart {
        d: r#"M6.7151 3.1794L7.2131 4.4419C7.3655 4.8285 7.6715 5.1345 8.0581 5.2869L9.3206 5.7849C9.5117 5.8602 9.6372 6.0447 9.6372 6.25C9.6372 6.4553 9.5117 6.6398 9.3206 6.7151L8.0581 7.2131C7.6715 7.3655 7.3655 7.6715 7.2131 8.0581L6.7151 9.3206C6.6398 9.5117 6.4553 9.6372 6.25 9.6372C6.0447 9.6372 5.8602 9.5117 5.7849 9.3206L5.2869 8.0581C5.1345 7.6715 4.8285 7.3655 4.4419 7.2131L3.1794 6.7151C2.9883 6.6398 2.8628 6.4553 2.8628 6.25C2.8628 6.0447 2.9883 5.8602 3.1794 5.7849L4.4419 5.2869C4.8285 5.1345 5.1345 4.8285 5.2869 4.4419L5.7849 3.1794C5.8602 2.9883 6.0447 2.8628 6.25 2.8628C6.4553 2.8628 6.6398 2.9883 6.7151 3.1794Z"#,
        fill: false,
        even_odd: false,
        muted: true,
        miter: false,
    },
];

// cloud
const CLOUD: &[IconPart] = &[IconPart {
    d: r#"M6 19L18 19C20.2091 19 22 17.2091 22 15C22 12.7909 20.2091 11 18 11C18 7.6863 15.3137 5 12 5C8.6863 5 6 7.6863 6 11C3.7909 11 2 12.7909 2 15C2 17.2091 3.7909 19 6 19Z"#,
    fill: false,
    even_odd: false,
    muted: false,
    miter: false,
}];

// refresh-cw
const SYNC: &[IconPart] = &[
    IconPart {
        d: r#"M3.2117 13.9407C3.071 13.3034 3 12.6527 3 12C3 7.0294 7.0294 3 12 3C14.4831 3 16.8559 4.0259 18.5568 5.8349M19.7143 3L19.2707 6.105C19.2317 6.3784 18.9784 6.5683 18.705 6.5293L15.6 6.0857"#,
        fill: false,
        even_odd: false,
        muted: true,
        miter: true,
    },
    IconPart {
        d: r#"M20.7883 10.0593C20.929 10.6966 21 11.3473 21 12C21 16.9706 16.9706 21 12 21C9.5169 21 7.1441 19.9741 5.4432 18.1651M4.2857 21L4.7293 17.895C4.7683 17.6216 5.0216 17.4317 5.295 17.4707L8.4 17.9143"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: true,
    },
];

// share
const SHARE: &[IconPart] = &[
    IconPart {
        d: r#"M9.4551 9.9845L14.5449 7.0155M9.4551 14.0155L14.5449 16.9845"#,
        fill: false,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M22 5C22 7.2092 20.2092 9 18 9C15.7908 9 14 7.2092 14 5C14 2.7908 15.7908 1 18 1C20.2092 1 22 2.7908 22 5ZM10 12C10 14.2092 8.2092 16 6 16C3.7908 16 2 14.2092 2 12C2 9.7908 3.7908 8 6 8C8.2092 8 10 9.7908 10 12ZM22 19C22 21.2092 20.2092 23 18 23C15.7908 23 14 21.2092 14 19C14 16.7908 15.7908 15 18 15C20.2092 15 22 16.7908 22 19Z"#,
        fill: true,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// monitor
const DEVICE: &[IconPart] = &[
    IconPart {
        d: r#"M12 16L12 20M8 20L16 20"#,
        fill: false,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M5 3H19C21.20914 3 23 4.79086 23 7V13C23 15.20914 21.20914 17 19 17H5C2.79086 17 1 15.20914 1 13V7C1 4.79086 2.79086 3 5 3Z"#,
        fill: true,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// list
const LIST_BULLET: &[IconPart] = &[
    IconPart {
        d: r#"M5 5C5 5.8284 4.3284 6.5 3.5 6.5C2.6716 6.5 2 5.8284 2 5C2 4.1716 2.6716 3.5 3.5 3.5C4.3284 3.5 5 4.1716 5 5ZM5 12C5 12.8284 4.3284 13.5 3.5 13.5C2.6716 13.5 2 12.8284 2 12C2 11.1716 2.6716 10.5 3.5 10.5C4.3284 10.5 5 11.1716 5 12ZM5 19C5 19.8284 4.3284 20.5 3.5 20.5C2.6716 20.5 2 19.8284 2 19C2 18.1716 2.6716 17.5 3.5 17.5C4.3284 17.5 5 18.1716 5 19Z"#,
        fill: true,
        even_odd: false,
        muted: false,
        miter: false,
    },
    IconPart {
        d: r#"M8 5L21 5M8 12L21 12M8 19L21 19"#,
        fill: false,
        even_odd: false,
        muted: true,
        miter: false,
    },
];

// list-ordered
const LIST_NUMBERED: &[IconPart] = &[
    IconPart {
        d: r#"M11 5H21M11 12H21M11 19H21"#,
        fill: false,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M3.5 4.5L5 3L5 8M3 8H7M3 16.3C3 15.5 3.84 15 4.89 15C6.05 15 7 15.7 7 16.7C7 18.6 3 19.9 3 21H7"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// quote
const QUOTE: &[IconPart] = &[
    IconPart {
        d: r#"M2 14.5C2 10.6868 3.9783 7.1467 7.2259 5.1483C7.3835 5.0513 7.565 5 7.75 5C8.3023 5 8.75 5.4477 8.75 6C8.75 6.2929 8.6216 6.571 8.3988 6.761C7.8725 7.2096 7.5694 7.8664 7.5694 8.5579C7.5694 9.4016 8.0194 10.1811 8.75 10.6029C10.1423 11.4067 11 12.8923 11 14.5C11 16.9853 8.9853 19 6.5 19C4.0147 19 2 16.9853 2 14.5Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M13 14.5C13 10.6868 14.9783 7.1467 18.2259 5.1483C18.3835 5.0513 18.565 5 18.75 5C19.3023 5 19.75 5.4477 19.75 6C19.75 6.2929 19.6216 6.571 19.3988 6.761C18.8725 7.2096 18.5694 7.8664 18.5694 8.5579C18.5694 9.4016 19.0194 10.1811 19.75 10.6029C21.1423 11.4067 22 12.8923 22 14.5C22 16.9853 19.9853 19 17.5 19C15.0147 19 13 16.9853 13 14.5Z"#,
        fill: true,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// keyboard
const KEYBOARD: &[IconPart] = &[
    IconPart {
        d: r#"M5 3L19 3C21.2091 3 23 4.7909 23 7L23 17C23 19.2091 21.2091 21 19 21L5 21C2.7909 21 1 19.2091 1 17L1 7C1 4.7909 2.7909 3 5 3Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M8 16L16 16"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
    IconPart {
        d: r#"M5.5 7L6.5 7C6.7761 7 7 7.2239 7 7.5L7 8.5C7 8.7761 6.7761 9 6.5 9L5.5 9C5.2239 9 5 8.7761 5 8.5L5 7.5C5 7.2239 5.2239 7 5.5 7ZM9.5 7L10.5 7C10.7761 7 11 7.2239 11 7.5L11 8.5C11 8.7761 10.7761 9 10.5 9L9.5 9C9.2239 9 9 8.7761 9 8.5L9 7.5C9 7.2239 9.2239 7 9.5 7ZM13.5 7L14.5 7C14.7761 7 15 7.2239 15 7.5L15 8.5C15 8.7761 14.7761 9 14.5 9L13.5 9C13.2239 9 13 8.7761 13 8.5L13 7.5C13 7.2239 13.2239 7 13.5 7ZM17.5 7L18.5 7C18.7761 7 19 7.2239 19 7.5L19 8.5C19 8.7761 18.7761 9 18.5 9L17.5 9C17.2239 9 17 8.7761 17 8.5L17 7.5C17 7.2239 17.2239 7 17.5 7ZM5.5 11L6.5 11C6.7761 11 7 11.2239 7 11.5L7 12.5C7 12.7761 6.7761 13 6.5 13L5.5 13C5.2239 13 5 12.7761 5 12.5L5 11.5C5 11.2239 5.2239 11 5.5 11ZM9.5 11L10.5 11C10.7761 11 11 11.2239 11 11.5L11 12.5C11 12.7761 10.7761 13 10.5 13L9.5 13C9.2239 13 9 12.7761 9 12.5L9 11.5C9 11.2239 9.2239 11 9.5 11ZM13.5 11L14.5 11C14.7761 11 15 11.2239 15 11.5L15 12.5C15 12.7761 14.7761 13 14.5 13L13.5 13C13.2239 13 13 12.7761 13 12.5L13 11.5C13 11.2239 13.2239 11 13.5 11ZM17.5 11L18.5 11C18.7761 11 19 11.2239 19 11.5L19 12.5C19 12.7761 18.7761 13 18.5 13L17.5 13C17.2239 13 17 12.7761 17 12.5L17 11.5C17 11.2239 17.2239 11 17.5 11Z"#,
        fill: true,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// history
const HISTORY: &[IconPart] = &[
    IconPart {
        d: r#"M3.2117 10.0593C3.071 10.6966 3 11.3473 3 12C3 16.9706 7.0294 21 12 21C16.9706 21 21 16.9706 21 12C21 7.0294 16.9706 3 12 3C9.5169 3 7.1441 4.0259 5.4432 5.8349M4.2857 3L4.7293 6.105C4.7683 6.3784 5.0216 6.5683 5.295 6.5293L8.4 6.0857"#,
        fill: false,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M12 8L12 12L16 12"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// message-square
const COMMENT: &[IconPart] = &[IconPart {
    d: r#"M6 3L18 3C19.6569 3 21 4.3431 21 6L21 14C21 15.6569 19.6569 17 18 17L7 17L3 21L3 6C3 4.3431 4.3431 3 6 3Z"#,
    fill: false,
    even_odd: false,
    muted: false,
    miter: false,
}];

// paperclip
const PAPERCLIP: &[IconPart] = &[IconPart {
    d: r#"M15.6716 6.8536L8.0126 14.5125C7.3292 15.1959 7.3292 16.304 8.0126 16.9874C8.696 17.6708 9.8041 17.6708 10.4875 16.9874L18.5 8.9749C19.8668 7.608 19.8668 5.392 18.5 4.0251C17.1332 2.6583 14.9171 2.6583 13.5503 4.0251L5.5377 12.0377C3.4875 14.0879 3.4874 17.4119 5.5377 19.4623C7.5881 21.5126 10.9121 21.5125 12.9623 19.4623L20 12.4246"#,
    fill: false,
    even_odd: false,
    muted: false,
    miter: false,
}];

// file
const FILE: &[IconPart] = &[
    IconPart {
        d: r#"M14 1C14.2652 1 14.5195 1.1054 14.707 1.293L20.707 7.293C20.8946 7.4805 21 7.7348 21 8V18C21 20.7614 18.7614 23 16 23H8C5.2386 23 3 20.7614 3 18V6C3 3.2386 5.2386 1 8 1H14Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M20 8L14 2M14 2L14 5C14 6.6569 15.3431 8 17 8L20 8"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

// image
const IMAGE: &[IconPart] = &[
    IconPart {
        d: r#"M6 2H18C20.2091 2 22 3.7909 22 6V18C22 20.2091 20.2091 22 18 22H6C3.7909 22 2 20.2091 2 18V6C2 3.7909 3.7909 2 6 2Z"#,
        fill: true,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M4 17L7.9393 13.0607C8.5251 12.4749 9.4749 12.4749 10.0607 13.0607L12.0801 15.0801C12.6079 15.6079 13.4436 15.6673 14.0408 15.2194L15.9592 13.7806C16.5564 13.3327 17.3921 13.3921 17.9199 13.9199L20 16V18C20 19.1046 19.1046 20 18 20H6C4.8954 20 4 19.1046 4 18ZM9.5 7.5C9.5 8.3284 8.8284 9 8 9C7.1716 9 6.5 8.3284 6.5 7.5C6.5 6.6716 7.1716 6 8 6C8.8284 6 9.5 6.6716 9.5 7.5Z"#,
        fill: true,
        even_odd: true,
        muted: false,
        miter: false,
    },
];

// upload
const UPLOAD: &[IconPart] = &[
    IconPart {
        d: r#"M4 18L4 19C4 20.1046 4.8954 21 6 21L18 21C19.1046 21 20 20.1046 20 19L20 18"#,
        fill: false,
        even_odd: false,
        muted: true,
        miter: false,
    },
    IconPart {
        d: r#"M12 14L12 3M8 7L12 3L16 7"#,
        fill: false,
        even_odd: false,
        muted: false,
        miter: false,
    },
];

/// Renders one Keyline duotone icon at `size` points in `color` (mirrors `currentColor`).
pub fn icon(kind: Icon, size: f32, color: Color) -> El {
    let stroke = (size * (2.0 / 24.0)).clamp(1.25, 2.5);
    let mut shape = Shape::new().view_box(24.0, 24.0);
    for part in kind.parts() {
        if part.fill {
            let fill = if part.muted { color.alpha(0.4) } else { color };
            let rule = if part.even_odd {
                FillRule::EvenOdd
            } else {
                FillRule::NonZero
            };
            shape = shape.fill_svg_with(part.d, rule, fill);
        } else {
            let style = StrokeStyle::new()
                .with_cap(LineCap::Round)
                .with_join(if part.miter {
                    LineJoin::Miter
                } else {
                    LineJoin::Round
                });
            let ink = if part.muted { color.alpha(0.4) } else { color };
            shape = shape.stroke_svg_styled(part.d, stroke, &style, ink);
        }
    }
    el().size(size, size).shape(shape)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &[Icon] = &[
        Icon::Note,
        Icon::Folder,
        Icon::FolderPlus,
        Icon::Checklist,
        Icon::Bell,
        Icon::Plus,
        Icon::Minus,
        Icon::Search,
        Icon::Trash,
        Icon::Pin,
        Icon::Sun,
        Icon::Moon,
        Icon::Settings,
        Icon::ChevronUp,
        Icon::ChevronDown,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::Close,
        Icon::Clock,
        Icon::Calendar,
        Icon::Download,
        Icon::Play,
        Icon::Volume,
        Icon::VolumeMute,
        Icon::Edit,
        Icon::Check,
        Icon::Flag,
        Icon::Inbox,
        Icon::Sparkles,
        Icon::Cloud,
        Icon::Sync,
        Icon::Share,
        Icon::Device,
        Icon::ListBullet,
        Icon::ListNumbered,
        Icon::Quote,
        Icon::Keyboard,
        Icon::History,
        Icon::Comment,
        Icon::Paperclip,
        Icon::File,
        Icon::Image,
        Icon::Upload,
    ];

    #[test]
    fn every_icon_has_keyline_layers_and_unique_names() {
        let mut names = std::collections::HashSet::new();
        for &icon in ALL {
            let parts = icon.parts();
            assert!(!parts.is_empty(), "{:?} has no layers", icon);
            assert!(names.insert(icon.keyline_name()), "duplicate {:?}", icon);
            for part in parts {
                assert!(part.d.starts_with('M') || part.d.starts_with('m'));
                assert!(!part.d.contains("currentColor"));
                assert!(!part.d.contains("\""));
                if part.fill {
                    assert!(!part.miter);
                }
            }
        }
        assert_eq!(ALL.len(), 43);
    }

    #[test]
    fn keyline_names_are_stable_and_duotone_layers_present() {
        assert_eq!(Icon::Note.keyline_name(), "file-text");
        assert_eq!(Icon::Clock.keyline_name(), "clock");
        assert_eq!(Icon::Close.keyline_name(), "x");
        assert!(Icon::Bell.parts().iter().any(|p| p.fill && p.muted));
        assert!(Icon::Bell.parts().iter().any(|p| !p.fill));
        assert!(Icon::Plus.parts().iter().all(|p| !p.fill));
        assert!(Icon::Image.parts().iter().any(|p| p.fill && p.even_odd));
    }
}
