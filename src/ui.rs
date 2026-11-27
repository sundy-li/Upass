use crate::model::Kind;
pub use crate::{
    i18n::tr,
    preferences::{
        Tone,
        Tone::{
            Accent as GREEN, Alert as ALERT, Card as CARD, Ink as INK, Line as LINE,
            Muted as MUTED, OnAccent as ON_GREEN, Paper as PAPER, Rail as RAIL,
            RailHighlight as BRASS, RailSecondary as MINT, RailSelection as RAIL_SEL,
            RailText as CREAM, Wash as WASH,
        },
        english,
    },
};
use nsh_base::{button, input};
use nsh_core::{element::ImageSrc, prelude::*};
/// Static labels are UI copy; owned strings (including user data) and dynamic values are verbatim.
pub trait UiText {
    fn rendered(self) -> Reactive<SharedString>;
}
impl UiText for &'static str {
    fn rendered(self) -> Reactive<SharedString> {
        tr(self).into_reactive()
    }
}
impl UiText for String {
    fn rendered(self) -> Reactive<SharedString> {
        self.into_reactive()
    }
}
impl<F: Fn() -> T + 'static, T: Into<SharedString>> UiText for F {
    fn rendered(self) -> Reactive<SharedString> {
        self.into_reactive()
    }
}
pub fn label(t: impl UiText, size: f32, tone: Tone) -> Text {
    text(t.rendered()).text_size(px(size)).text_color(tone)
}
pub fn title(t: impl UiText, size: f32) -> Text {
    label(t, size, INK).font_weight(FontWeight::BOLD)
}
pub fn over(t: &'static str) -> Text {
    label(t, 11., GREEN)
        .font_weight(FontWeight::SEMIBOLD)
        .letter_spacing(px(1.4))
}
pub fn row() -> View {
    view().flex_row().items_center().gap_2()
}
pub fn card() -> View {
    view()
        .bg(CARD)
        .rounded(px(12.))
        .border_1()
        .border_color(LINE)
        .p_4()
        .gap_2()
}
pub fn action(t: impl UiText, primary: bool, run: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(run)
        .px_3()
        .h(px(34.))
        .justify_center()
        .items_center()
        .rounded(px(8.))
        .bg(if primary { GREEN } else { WASH })
        .hover(|s| s.opacity(0.86))
        .active(|s| s.opacity(0.68))
        .focus_visible(|s| s.outline(px(2.)).outline_color(GREEN))
        .child(
            label(t, 13., if primary { ON_GREEN } else { GREEN }).font_weight(FontWeight::SEMIBOLD),
        )
}
pub fn field(hint: &'static str, s: Signal<String>, secure: bool) -> Input {
    bound_field(hint, secure, move || s.get(), move |v| s.set(v.into()))
}
pub fn bound_field(
    hint: &'static str,
    secure: bool,
    get: impl Fn() -> String + 'static,
    put: impl Fn(&str) + 'static,
) -> Input {
    input()
        .value(get)
        .on_change(move |v: &str| put(v))
        .placeholder(tr(hint))
        .label(tr(hint))
        .placeholder_color(|| color(MUTED))
        .masked(secure)
        .auto_correct(false)
        .auto_capitalize(AutoCapitalize::None)
        .h(px(39.))
        .px_3()
        .bg(CARD)
        .text_color(INK)
        .text_size(px(14.))
        .border_1()
        .border_color(LINE)
        .rounded(px(8.))
        .focus(|st| st.border_color(GREEN))
}
pub fn named(t: &'static str, child: impl IntoElement) -> View {
    view()
        .gap_1()
        .child(label(t, 12., MUTED).font_weight(FontWeight::SEMIBOLD))
        .child(child)
}
pub fn illustration(src: &str, w: f32, h: f32) -> impl IntoElement + use<> {
    svg(ImageSrc::svg_markup(src)).w(px(w)).h(px(h)).flex_none()
}
pub fn mark(size: f32) -> impl IntoElement {
    illustration(include_str!("../assets/mark.svg"), size, size)
}
pub fn glyph(name: &str, size: f32, rail: bool) -> impl IntoElement {
    let d = match name {
        "all" => "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z",
        "star" => "m12 2 3 6.6 7 1-5 5 1.2 7L12 18l-6.2 3.6 1.2-7-5-5 7-1z",
        "login" => "M14 5a5 5 0 1 1-1.6 8L6 19H3v-3l6.5-6.4A5 5 0 0 1 14 5z M16 8h.01",
        "card" => "M3 5h18v14H3z M3 10h18 M6 15h4",
        "note" => "M5 3h10l4 4v14H5z M14 3v5h5 M8 12h8 M8 16h6",
        "audit" => "M12 2 3 6v6c0 5 5 8 9 10 4-2 9-5 9-10V6z M8 12l3 3 5-6",
        "trash" => "M3 6h18 M8 6V3h8v3 M6 6l1 15h10l1-15 M10 10v7 M14 10v7",
        "tag" => "M3 3h8l10 10-8 8L3 11z M7.5 7.5h.01",
        "lock" => "M5 10h14v11H5z M8 10V7a4 4 0 0 1 8 0v3 M12 14v3",
        "settings" => "M4 6h16 M4 12h16 M4 18h16 M8 3v6 M16 9v6 M10 15v6",
        _ => "M4 12h16 M12 4v16",
    };
    svg(move || {let stroke=color(if rail{MINT}else{GREEN}).to_hex();ImageSrc::svg_markup(&format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{d}" fill="none" stroke="{stroke}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>"#))}).w(px(size)).h(px(size)).flex_none()
}
pub fn kind_icon(k: Kind) -> &'static str {
    match k {
        Kind::Login => "login",
        Kind::Card => "card",
        Kind::Note => "note",
    }
}
pub fn badge(k: Kind, size: f32) -> View {
    view()
        .w(px(size))
        .h(px(size))
        .flex_none()
        .rounded(px(10.))
        .bg(WASH)
        .items_center()
        .justify_center()
        .child(glyph(kind_icon(k), size * 0.56, false))
}
/// Bind only while the page owning the back/cancel button is mounted.
pub fn escape_action(run: impl Fn() + Copy + 'static) -> impl Fn() + Copy {
    on_key_with(
        "escape",
        nsh_core::element::KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        },
        move |_| run(),
    );
    run
}
pub fn nav(
    t: &str,
    icon: &'static str,
    count: Option<usize>,
    selected: impl Fn() -> bool + 'static,
    run: impl Fn() + 'static,
) -> AnyElement {
    let t = if count.is_some() { t } else { tr(t) };
    let name = if count.is_some() {
        if english() {
            format!("Tag: {t}")
        } else {
            format!("标签：{t}")
        }
    } else {
        t.to_owned()
    };
    let b = button()
        .on_press(run)
        .accessibility_label(name)
        .flex_row()
        .gap_3()
        .items_center()
        .h(px(36.))
        .px_3()
        .rounded(px(8.))
        .bg(move || if selected() { RAIL_SEL } else { RAIL })
        .hover(|s| s.bg(RAIL_SEL))
        .active(|s| s.opacity(0.7))
        .focus_visible(|s| s.outline(px(1.)).outline_color(MINT))
        .child(glyph(icon, 17., true))
        .child(label(t.to_owned(), 13., CREAM).flex_1().number_of_lines(1));
    if let Some(n) = count {
        b.child(label(n.to_string(), 12., MINT)).into_element()
    } else {
        b.into_element()
    }
}
pub fn item_button(
    selected: impl Fn() -> bool + 'static,
    run: impl Fn() + 'static,
    body: impl IntoElement,
) -> impl IntoElement {
    button()
        .on_press(run)
        .w_full()
        .px_3()
        .h(px(64.))
        .justify_center()
        .rounded(px(9.))
        .bg(move || if selected() { WASH } else { CARD })
        .hover(|s| s.bg(WASH))
        .active(|s| s.opacity(0.76))
        .focus_visible(|s| s.outline(px(1.)).outline_color(GREEN))
        .child(body)
}
