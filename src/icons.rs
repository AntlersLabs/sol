//! Inline vector icons drawn with Rune shapes. Every path lives on a 20 × 20 grid and is
//! stroked with round caps, so icons stay crisp at any display scale and need no image assets.

use rune::{Color, El, LineCap, Shape, el};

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

impl Icon {
    /// SVG path data on a 20 × 20 viewBox.
    pub fn path(self) -> &'static str {
        match self {
            Icon::Note => {
                "M5 2.5 H11.5 L15.5 6.5 V17.5 H5 Z M11.5 2.5 V6.5 H15.5 M7.5 10.5 H13 M7.5 13.5 H11.5"
            }
            Icon::Folder => "M3.5 5.5 H8 L10 7.5 H16.5 V15.5 H3.5 Z",
            Icon::FolderPlus => {
                "M3.5 5.5 H8 L10 7.5 H16.5 V15.5 H3.5 Z M10 9.5 V13.2 M8.15 11.35 H11.85"
            }
            Icon::Checklist => {
                "M3.5 5.5 L5.2 7.2 L8 4 M3.5 10.5 L5.2 12.2 L8 9 M3.5 15.5 L5.2 17.2 L8 14 M10 5.5 H16.5 M10 10.5 H16.5 M10 15.5 H16.5"
            }
            Icon::Bell => {
                "M10 2.8 C7.1 2.8 5.5 5 5.5 7.8 V11.3 L4 13.6 H16 L14.5 11.3 V7.8 C14.5 5 12.9 2.8 10 2.8 Z M8.2 16.2 C8.7 17.2 9.3 17.5 10 17.5 C10.7 17.5 11.3 17.2 11.8 16.2"
            }
            Icon::Plus => "M10 4.2 V15.8 M4.2 10 H15.8",
            Icon::Minus => "M4.2 10 H15.8",
            Icon::Search => {
                "M8.8 3.4 A5.4 5.4 0 1 0 8.8 14.2 A5.4 5.4 0 1 0 8.8 3.4 M12.8 12.8 L16.8 16.8"
            }
            Icon::Trash => {
                "M3.5 6 H16.5 M7.8 6 V4 H12.2 V6 M5.3 6 L6.2 16.5 H13.8 L14.7 6 M8.3 8.8 V13.6 M11.7 8.8 V13.6"
            }
            Icon::Pin => "M5.5 3 H14.5 V17 L10 14 L5.5 17 Z",
            Icon::Sun => {
                "M10 6.4 A3.6 3.6 0 1 0 10 13.6 A3.6 3.6 0 1 0 10 6.4 M10 1.8 V3.6 M10 16.4 V18.2 M1.8 10 H3.6 M16.4 10 H18.2 M4.2 4.2 L5.5 5.5 M14.5 14.5 L15.8 15.8 M15.8 4.2 L14.5 5.5 M5.5 14.5 L4.2 15.8"
            }
            Icon::Moon => "M10 2.5 A5 5 0 0 0 17.5 10 A7.5 7.5 0 1 1 10 2.5 Z",
            Icon::Settings => {
                "M3 5.5 H8 M11 5.5 H17 M3 10 H5 M8 10 H17 M3 14.5 H10.5 M13.5 14.5 H17 M9.5 4 A1.5 1.5 0 1 0 9.5 7 A1.5 1.5 0 1 0 9.5 4 M6.5 8.5 A1.5 1.5 0 1 0 6.5 11.5 A1.5 1.5 0 1 0 6.5 8.5 M12 13 A1.5 1.5 0 1 0 12 16 A1.5 1.5 0 1 0 12 13"
            }
            Icon::ChevronUp => "M5 12.5 L10 7.5 L15 12.5",
            Icon::ChevronDown => "M5 7.5 L10 12.5 L15 7.5",
            Icon::ChevronLeft => "M12.5 5 L7.5 10 L12.5 15",
            Icon::ChevronRight => "M7.5 5 L12.5 10 L7.5 15",
            Icon::Close => "M5 5 L15 15 M15 5 L5 15",
            Icon::Clock => {
                "M10 3.2 A6.8 6.8 0 1 0 10 16.8 A6.8 6.8 0 1 0 10 3.2 M10 6.5 V10.3 L12.8 12"
            }
            Icon::Calendar => {
                "M3.5 5 H16.5 V17 H3.5 Z M3.5 8.6 H16.5 M7 2.8 V6 M13 2.8 V6 M7 12 H8.2 M11.8 12 H13 M7 14.6 H8.2"
            }
            Icon::Download => "M10 3 V12.6 M6.2 8.9 L10 12.7 L13.8 8.9 M4 16 H16",
            Icon::Play => "M7 4.8 L15 10 L7 15.2 Z",
            Icon::Volume => {
                "M3 7.8 H6 L10 4.5 V15.5 L6 12.2 H3 Z M12.5 7.5 C14.2 9 14.2 11 12.5 12.5 M14.6 5.4 C17.4 8 17.4 12 14.6 14.6"
            }
            Icon::VolumeMute => "M3 7.8 H6 L10 4.5 V15.5 L6 12.2 H3 Z M13 8 L17 12 M17 8 L13 12",
            Icon::Edit => "M4 16 L4.6 12.4 L12.8 4.2 L15.8 7.2 L7.6 15.4 Z M11.4 5.6 L14.4 8.6",
            Icon::Check => "M4.5 10.5 L8.2 14.1 L15.5 6.2",
            Icon::Flag => "M5 17 V3.5 M5 4.2 H15 L12.4 7.6 L15 11 H5",
            Icon::Inbox => "M3.5 4.5 H16.5 V15.5 H3.5 Z M3.5 11 H7.2 L8.6 13 H11.4 L12.8 11 H16.5",
            Icon::Sparkles => {
                "M10 2.8 L11.5 7.2 L16 8.8 L11.5 10.4 L10 14.8 L8.5 10.4 L4 8.8 L8.5 7.2 Z M15.5 13.5 L16.2 15.3 L18 16 L16.2 16.7 L15.5 18.5 L14.8 16.7 L13 16 L14.8 15.3 Z"
            }
            Icon::Cloud => {
                "M5.4 15.2 H15.1 A3.1 3.1 0 0 0 15.8 9.1 A5.2 5.2 0 0 0 5.9 7.8 A3.8 3.8 0 0 0 5.4 15.2 Z"
            }
            Icon::Sync => {
                "M16 7.2 A6.4 6.4 0 0 0 4.8 6.2 L3.6 7.8 M3.6 4.6 V7.8 H6.8 M4 12.8 A6.4 6.4 0 0 0 15.2 13.8 L16.4 12.2 M16.4 15.4 V12.2 H13.2"
            }
            Icon::Share => "M10 12.8 V3.2 M6.4 6.8 L10 3.2 L13.6 6.8 M4.5 11.2 V16.6 H15.5 V11.2",
            Icon::Device => "M3.5 4.5 H16.5 V13.5 H3.5 Z M8 16.5 H12 M10 13.5 V16.5",
            Icon::ListBullet => {
                "M4 5.4 A0.8 0.8 0 1 0 4 7 A0.8 0.8 0 1 0 4 5.4 M8 6.2 H16 M4 9.2 A0.8 0.8 0 1 0 4 10.8 A0.8 0.8 0 1 0 4 9.2 M8 10 H16 M4 13 A0.8 0.8 0 1 0 4 14.6 A0.8 0.8 0 1 0 4 13 M8 13.8 H16"
            }
            Icon::ListNumbered => {
                "M3.2 4.7 H4.1 V7.6 M3.1 7.6 H4.9 M3.2 10.1 C3.2 9.5 3.9 9.2 4.5 9.4 C5.1 9.7 5.1 10.4 4.5 11 L3.2 12.5 H5 M3.1 14.3 C4.2 13.9 5 14.3 5 15 C5 15.8 4.2 16.1 3.1 15.7 M8 6.2 H16 M8 10 H16 M8 15 H16"
            }
            Icon::Quote => {
                "M5.2 7.4 C4 8.1 3.4 9 3.4 10.3 V13 H6.6 V10 H4.9 C4.9 9.2 5.3 8.6 6.1 8.2 Z M12.2 7.4 C11 8.1 10.4 9 10.4 10.3 V13 H13.6 V10 H11.9 C11.9 9.2 12.3 8.6 13.1 8.2 Z"
            }
            Icon::Keyboard => {
                "M2.8 5.8 H17.2 V14.2 H2.8 Z M5.2 8.4 H6.2 M8.2 8.4 H9.2 M11.2 8.4 H12.2 M14.2 8.4 H15.2 M5.6 11.3 H14.4"
            }
            Icon::History => "M4 6.5 A7 7 0 1 1 3.6 12.4 M3.2 3.8 V7 H6.4 M10 6.2 V10.2 L12.8 11.8",
            Icon::Comment => {
                "M3.5 4.5 H16.5 V13.5 H9 L5.2 16.5 V13.5 H3.5 Z M6.5 8 H13.5 M6.5 10.5 H11.5"
            }
            Icon::Paperclip => {
                "M14.8 9.2 L8.7 15.3 A3 3 0 0 1 4.5 11.1 L11.8 3.8 A2.1 2.1 0 0 1 14.8 6.8 L8.4 13.2 A1.2 1.2 0 0 1 6.7 11.5 L12.5 5.7"
            }
            Icon::File => "M5 2.5 H11.5 L15.5 6.5 V17.5 H5 Z M11.5 2.5 V6.5 H15.5",
            Icon::Image => {
                "M3.5 4.5 H16.5 V15.5 H3.5 Z M3.8 13.2 L7.6 9.4 L10.6 12.4 L12.8 10.2 L16.2 13.6 M12.6 7.6 A1 1 0 1 0 14.6 7.6 A1 1 0 1 0 12.6 7.6"
            }
            Icon::Upload => "M10 13 V3.4 M6.2 7.2 L10 3.4 L13.8 7.2 M4 16 H16",
        }
    }
}

/// An icon element at `size` points. Purely decorative: the surrounding control owns the label.
pub fn icon(kind: Icon, size: f32, color: Color) -> El {
    let stroke = (size * 0.085).clamp(1.3, 2.4);
    let shape =
        Shape::new()
            .view_box(20.0, 20.0)
            .stroke_svg(kind.path(), stroke, LineCap::Round, color);
    el().size(size, size).shape(shape)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_a_non_empty_path() {
        let all = [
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
        for kind in all {
            let path = kind.path();
            assert!(
                path.starts_with('M'),
                "{kind:?} path should start with a move"
            );
            assert!(path.len() > 12, "{kind:?} path looks too short");
            let _ = icon(kind, 18.0, Color::WHITE);
        }
    }
}
