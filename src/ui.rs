//! The app's small design system: colours from theme tokens, vector icons,
//! and the few styled primitives every screen uses.

use nsh_base::theme;
use nsh_base::ButtonElement;
use nsh_core::element::input;
use nsh_core::prelude::*;
use nsh_icon::{icon as vector_icon, Icon};

/// A semantic colour from the app's theme.
pub fn tok(name: &str) -> AdaptiveColor {
    theme().color(name).unwrap_or_else(|| theme().foreground)
}

pub fn page() -> AdaptiveColor {
    theme().background
}
pub fn card() -> AdaptiveColor {
    theme().card
}
pub fn line() -> AdaptiveColor {
    theme().border
}
pub fn ink() -> AdaptiveColor {
    theme().foreground
}
pub fn muted() -> AdaptiveColor {
    theme().muted_foreground
}
pub fn primary() -> AdaptiveColor {
    theme().primary
}

/// A text size at the person's chosen text scale.
pub fn font(size: f32) -> f32 {
    crate::theme::font(size)
}

/// A corner radius in the person's chosen interface style.
pub fn round(base: f32) -> f32 {
    crate::theme::round(base)
}

/// The app's monospaced family (code, URLs, JSON).
pub fn mono() -> SharedString {
    theme()
        .font_mono
        .clone()
        .unwrap_or_else(|| SharedString::from("Menlo"))
}

/// A themed vector icon.
pub fn icon(name: Icon, size: f32, color: AdaptiveColor) -> Svg {
    vector_icon(name).size(px(size)).text_color(color)
}

pub fn icon_sized(name: Icon, size: f32) -> Svg {
    vector_icon(name).size(px(size))
}

/// A plain pressable row with hover and press feedback.
pub fn pressable() -> View {
    view()
        .rounded(px(round(6.0)))
        .hover(|s| s.bg(tok("accent")))
        .active(|s| s.opacity(0.65))
}

/// The main action button: blue fill, white label.
pub fn primary_button(
    label: impl Into<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    nsh_base::button()
        .px(px(15.0))
        .py(px(7.0))
        .rounded(px(round(7.0)))
        .bg(tok("primary"))
        .hover(|s| s.bg(tok("primary").opacity(0.9)))
        .active(|s| s.opacity(0.75))
        .focus_visible(|s| s.border(px(2.0)).border_color(tok("ring")))
        .on_press(on_press)
        .child(
            text(label.into())
                .text_size(px(font(13.0)))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tok("primary-foreground")),
        )
}

/// A bordered secondary button.
pub fn outline_button(
    label: impl Into<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    nsh_base::button()
        .px(px(13.0))
        .py(px(6.0))
        .rounded(px(round(7.0)))
        .border(px(1.0))
        .border_color(tok("border"))
        .bg(tok("card"))
        .hover(|s| s.bg(tok("muted")))
        .active(|s| s.opacity(0.7))
        .on_press(on_press)
        .child(
            text(label.into())
                .text_size(px(font(13.0)))
                .text_color(tok("foreground")),
        )
}

/// A bordered secondary button with a small leading icon, used for the
/// About page's 检查更新 action.
pub fn outline_button_icon(
    name: Icon,
    label: impl Into<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    nsh_base::button()
        .px(px(11.0))
        .py(px(5.0))
        .rounded(px(round(7.0)))
        .border(px(1.0))
        .border_color(tok("border"))
        .bg(tok("card"))
        .hover(|s| s.bg(tok("muted")))
        .active(|s| s.opacity(0.7))
        .on_press(on_press)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .child(icon(name, 12.0, tok("primary")))
                .child(
                    text(label.into())
                        .text_size(px(font(12.5)))
                        .text_color(tok("foreground")),
                ),
        )
}

/// A quiet icon button.
pub fn icon_button(
    name: Icon,
    label: &'static str,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    nsh_base::button()
        .w(px(28.0))
        .h(px(28.0))
        .items_center()
        .justify_center()
        .rounded(px(round(6.0)))
        .hover(|s| s.bg(tok("muted")))
        .active(|s| s.opacity(0.6))
        .accessibility_label(label)
        .on_press(on_press)
        .child(icon(name, 15.0, tok("muted-foreground")))
}

/// The rounded, coloured method tag.
pub fn method_tag(method: &str) -> View {
    let key = match method.to_ascii_uppercase().as_str() {
        "GET" => "method-get",
        "POST" => "method-post",
        "PUT" => "method-put",
        "PATCH" => "method-patch",
        "DELETE" => "method-delete",
        _ => "method-other",
    };
    let color = tok(key);
    let label = method.to_ascii_uppercase();
    view()
        .px(px(7.0))
        .py(px(2.0))
        .rounded(px(round(5.0)))
        .bg(color.opacity(0.12))
        .child(
            text(label)
                .text_size(px(font(10.5)))
                .font_weight(FontWeight::BOLD)
                .text_color(color),
        )
}

/// A tiny neutral badge ("JSON", "200", "NEW").
pub fn badge(label: impl Into<SharedString>, color: AdaptiveColor) -> View {
    view()
        .px(px(6.0))
        .py(px(1.0))
        .rounded(px(round(4.0)))
        .bg(color.opacity(0.12))
        .child(
            text(label.into())
                .text_size(px(font(10.0)))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color),
        )
}

/// A styled single-line input with an optional leading icon.
pub fn text_input(placeholder: &'static str) -> Input {
    input()
        .h(px(30.0))
        .px(px(9.0))
        .rounded(px(round(6.0)))
        .bg(tok("card"))
        .border(px(1.0))
        .border_color(tok("input"))
        .text_size(px(font(13.0)))
        .text_color(tok("foreground"))
        .placeholder(placeholder)
        .placeholder_color(tok("muted-foreground").light)
}

/// A monospaced code input or block.
pub fn code_input(placeholder: &'static str) -> Input {
    input()
        .multiline(true)
        .px(px(10.0))
        .py(px(8.0))
        .rounded(px(round(7.0)))
        .bg(tok("card"))
        .border(px(1.0))
        .border_color(tok("input"))
        .text_size(px(font(12.5)))
        .text_color(tok("foreground"))
        .placeholder(placeholder)
        .placeholder_color(tok("muted-foreground").light)
}

/// A horizontal hairline.
pub fn divider() -> View {
    view().h(px(1.0)).w_full().bg(line())
}

/// A section caption in small caps.
pub fn caption(label: impl Into<SharedString>) -> Text {
    text(label.into())
        .text_size(px(font(11.0)))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tok("muted-foreground"))
}

/// Body text.
pub fn body(label: impl Into<SharedString>) -> Text {
    text(label.into())
        .text_size(px(font(13.0)))
        .text_color(tok("foreground"))
}

/// Secondary text.
pub fn hint(label: impl Into<SharedString>) -> Text {
    text(label.into())
        .text_size(px(font(11.5)))
        .text_color(tok("muted-foreground"))
}

/// A round coloured dot.
pub fn dot(color: AdaptiveColor) -> View {
    view()
        .w(px(6.0))
        .h(px(6.0))
        .rounded(px(round(3.0)))
        .bg(color)
}

#[allow(non_upper_case_globals)]
pub mod icons {
    use nsh_icon::Icon;

    macro_rules! icon {
        ($name:ident, $id:literal, $svg:literal) => {
            pub const $name: Icon = Icon::new($id, concat!("data:image/svg+xml,", $svg));
        };
    }

    icon!(
        Folder,
        "folder",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z'/%3E%3C/svg%3E"
    );
    icon!(
        File,
        "file",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z'/%3E%3Cpath d='M14 2v6h6'/%3E%3C/svg%3E"
    );
    icon!(
        Play,
        "play",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m7 4 13 8-13 8z'/%3E%3C/svg%3E"
    );
    icon!(
        History,
        "history",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M3 12a9 9 0 1 0 3-6.7L3 8'/%3E%3Cpath d='M3 3v5h5'/%3E%3Cpath d='M12 7v5l3 2'/%3E%3C/svg%3E"
    );
    icon!(
        Layers,
        "layers",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m12 2 9 5-9 5-9-5z'/%3E%3Cpath d='m3 12 9 5 9-5'/%3E%3Cpath d='m3 17 9 5 9-5'/%3E%3C/svg%3E"
    );
    icon!(
        Users,
        "users",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2'/%3E%3Ccircle cx='9' cy='7' r='4'/%3E%3Cpath d='M22 21v-2a4 4 0 0 0-3-3.9'/%3E%3Cpath d='M16 3.1a4 4 0 0 1 0 7.8'/%3E%3C/svg%3E"
    );
    icon!(
        Globe,
        "globe",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Ccircle cx='12' cy='12' r='9'/%3E%3Cpath d='M3 12h18'/%3E%3Cpath d='M12 3a15 15 0 0 1 0 18a15 15 0 0 1 0-18z'/%3E%3C/svg%3E"
    );
    icon!(
        Search,
        "search",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Ccircle cx='11' cy='11' r='7'/%3E%3Cpath d='m21 21-4.3-4.3'/%3E%3C/svg%3E"
    );
    icon!(
        Plus,
        "plus",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M12 5v14M5 12h14'/%3E%3C/svg%3E"
    );
    icon!(
        ChevronDown,
        "chevron-down",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m6 9 6 6 6-6'/%3E%3C/svg%3E"
    );
    icon!(
        ChevronUp,
        "chevron-up",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m18 15-6-6-6 6'/%3E%3C/svg%3E"
    );
    icon!(
        ChevronRight,
        "chevron-right",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m9 18 6-6-6-6'/%3E%3C/svg%3E"
    );
    icon!(
        Close,
        "close",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M18 6 6 18M6 6l12 12'/%3E%3C/svg%3E"
    );
    icon!(
        Send,
        "send",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m22 2-7 20-4-9-9-4z'/%3E%3Cpath d='M22 2 11 13'/%3E%3C/svg%3E"
    );
    icon!(
        Check,
        "check",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2.2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M20 6 9 17l-5-5'/%3E%3C/svg%3E"
    );
    icon!(
        Clock,
        "clock",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Ccircle cx='12' cy='12' r='9'/%3E%3Cpath d='M12 7v5l3 2'/%3E%3C/svg%3E"
    );
    icon!(
        Trash,
        "trash",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M3 6h18'/%3E%3Cpath d='M8 6V4h8v2'/%3E%3Cpath d='M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6'/%3E%3Cpath d='M10 11v6M14 11v6'/%3E%3C/svg%3E"
    );
    icon!(
        Copy,
        "copy",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Crect x='9' y='9' width='12' height='12' rx='2'/%3E%3Cpath d='M5 15V5a2 2 0 0 1 2-2h10'/%3E%3C/svg%3E"
    );
    icon!(
        Terminal,
        "terminal",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m4 17 6-6-6-6'/%3E%3Cpath d='M12 19h8'/%3E%3C/svg%3E"
    );
    icon!(
        Database,
        "database",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cellipse cx='12' cy='5' rx='8' ry='3'/%3E%3Cpath d='M4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5'/%3E%3Cpath d='M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3'/%3E%3C/svg%3E"
    );
    icon!(
        Code,
        "code",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m16 18 6-6-6-6'/%3E%3Cpath d='m8 6-6 6 6 6'/%3E%3C/svg%3E"
    );
    icon!(
        Braces,
        "braces",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5a2 2 0 0 0 2 2h1'/%3E%3Cpath d='M16 21h1a2 2 0 0 0 2-2v-5a2 2 0 0 1 2-2 2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1'/%3E%3C/svg%3E"
    );
    icon!(
        Sliders,
        "sliders",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M4 6h10M18 6h2M4 12h2M10 12h10M4 18h6M14 18h6'/%3E%3Ccircle cx='16' cy='6' r='2'/%3E%3Ccircle cx='8' cy='12' r='2'/%3E%3Ccircle cx='12' cy='18' r='2'/%3E%3C/svg%3E"
    );
    icon!(
        Save,
        "save",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z'/%3E%3Cpath d='M17 21v-8H7v8'/%3E%3Cpath d='M7 3v5h8'/%3E%3C/svg%3E"
    );
    icon!(
        Refresh,
        "refresh",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M21 12a9 9 0 1 1-3-6.7L21 8'/%3E%3Cpath d='M21 3v5h-5'/%3E%3C/svg%3E"
    );
    icon!(
        Edit,
        "edit",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M12 20h9'/%3E%3Cpath d='M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z'/%3E%3C/svg%3E"
    );
    icon!(
        More,
        "more",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='currentColor'%3E%3Ccircle cx='5' cy='12' r='1.6'/%3E%3Ccircle cx='12' cy='12' r='1.6'/%3E%3Ccircle cx='19' cy='12' r='1.6'/%3E%3C/svg%3E"
    );
    icon!(
        Import,
        "import",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M12 3v12'/%3E%3Cpath d='m7 10 5 5 5-5'/%3E%3Cpath d='M5 21h14'/%3E%3C/svg%3E"
    );
    icon!(
        Download,
        "download",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M12 4v11'/%3E%3Cpath d='m7 10 5 5 5-5'/%3E%3Cpath d='M5 20h14'/%3E%3C/svg%3E"
    );
    icon!(
        ArrowLeft,
        "arrow-left",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M19 12H5'/%3E%3Cpath d='m12 19-7-7 7-7'/%3E%3C/svg%3E"
    );
    icon!(
        Menu,
        "menu",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round'%3E%3Cpath d='M4 6h16M4 12h16M4 18h16'/%3E%3C/svg%3E"
    );
    icon!(
        Zap,
        "zap",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M13 2 3 14h9l-1 8 10-12h-9z'/%3E%3C/svg%3E"
    );
    icon!(
        Pin,
        "pin",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M12 17v5'/%3E%3Cpath d='M9 10.8V4h6v6.8l2 3.2H7z'/%3E%3C/svg%3E"
    );
    icon!(
        Bold,
        "bold",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M6 4h7a4 4 0 0 1 0 8H6z'/%3E%3Cpath d='M6 12h8a4 4 0 0 1 0 8H6z'/%3E%3C/svg%3E"
    );
    icon!(
        Monitor,
        "monitor",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Crect x='2' y='3' width='20' height='14' rx='2'/%3E%3Cpath d='M8 21h8M12 17v4'/%3E%3C/svg%3E"
    );
    icon!(
        Sun,
        "sun",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Ccircle cx='12' cy='12' r='4'/%3E%3Cpath d='M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4'/%3E%3C/svg%3E"
    );
    icon!(
        Moon,
        "moon",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z'/%3E%3C/svg%3E"
    );
    icon!(
        Palette,
        "palette",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M12 3a9 9 0 1 0 0 18h1.6a2.4 2.4 0 0 0 0-4.8H13a2 2 0 0 1 0-4h3.8A4.2 4.2 0 0 0 21 8.5 9 9 0 0 0 12 3z'/%3E%3Ccircle cx='7.5' cy='11' r='1' fill='currentColor'/%3E%3Ccircle cx='9.5' cy='7' r='1' fill='currentColor'/%3E%3Ccircle cx='14' cy='6.5' r='1' fill='currentColor'/%3E%3C/svg%3E"
    );
    icon!(
        Type,
        "type",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M4 7V5h16v2M12 5v14M8 19h8'/%3E%3C/svg%3E"
    );
    icon!(
        Sparkles,
        "sparkles",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z'/%3E%3Cpath d='M19 15l.8 2.2L22 18l-2.2.8L19 21l-.8-2.2L16 18l2.2-.8z'/%3E%3C/svg%3E"
    );
    icon!(
        Bell,
        "bell",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M18 8a6 6 0 1 0-12 0c0 7-3 7-3 9h18c0-2-3-2-3-9'/%3E%3Cpath d='M10 21h4'/%3E%3C/svg%3E"
    );
    icon!(
        Keyboard,
        "keyboard",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Crect x='2' y='6' width='20' height='12' rx='2'/%3E%3Cpath d='M6 10h.01M10 10h.01M14 10h.01M18 10h.01M6 14h.01M18 14h.01M9 14h6'/%3E%3C/svg%3E"
    );
    icon!(
        User,
        "user",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Ccircle cx='12' cy='8' r='4'/%3E%3Cpath d='M4 21a8 8 0 0 1 16 0'/%3E%3C/svg%3E"
    );
    icon!(
        Info,
        "info",
        "%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'%3E%3Ccircle cx='12' cy='12' r='9'/%3E%3Cpath d='M12 16v-4M12 8h.01'/%3E%3C/svg%3E"
    );
}
