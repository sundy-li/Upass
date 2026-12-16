use crate::model::Kind;
pub use crate::{
    i18n::tr,
    preferences::{
        Tone,
        Tone::{
            Accent as GREEN, Alert as ALERT, Card as CARD, Ink as INK, Line as LINE,
            Muted as MUTED, OnAccent as ON_GREEN, Paper as PAPER, Rail as RAIL,
            RailHighlight as BRASS, RailSecondary as MINT, RailText as CREAM, Wash as WASH,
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
pub fn action(t: impl UiText, primary: bool, run: impl Fn() + 'static) -> nsh_base::ButtonElement {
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
        .text_size(px(15.))
        .border_1()
        .border_color(LINE)
        .rounded(px(8.))
        .focus(|st| st.border_color(GREEN))
}
/// A single native input keeps its text when toggling visibility. Never persist reveal state.
pub fn master_field(
    hint: &'static str,
    value: Signal<String>,
    focus: bool,
    submit: impl Fn() + 'static,
) -> View {
    let visible = signal(false);
    effect(move || {
        if lifecycle() == nsh_core::platform::Lifecycle::Background {
            visible.set(false);
        }
    });
    row()
        .child(
            field(hint, value, true)
                .masked(move || !visible.get())
                .auto_focus(focus)
                .flex_1()
                .on_submit(move |text: &str| {
                    value.set(text.to_owned());
                    submit();
                }),
        )
        .child(dynamic(move || {
            let open = visible.get();
            icon_action(
                if open {
                    "隐藏主密码"
                } else {
                    "显示主密码"
                },
                if open { "eye-off" } else { "eye" },
                false,
                false,
                move || visible.set(!open),
            )
        }))
}
pub fn named(t: &'static str, child: impl IntoElement) -> View {
    view()
        .gap_1()
        .child(label(t, 13., MUTED).font_weight(FontWeight::SEMIBOLD))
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
        "more" => "M5 11v2 M12 11v2 M19 11v2",
        "exchange" => "M3 7h16m-5-5 5 5-5 5 M21 17H5m5-5-5 5 5 5",
        "previous" => "m14 5-7 7 7 7",
        "next" => "m10 5 7 7-7 7",
        "back" => "M20 12H4m7-7-7 7 7 7",
        "close" => "m6 6 12 12 M18 6 6 18",
        "plus" => "M12 5v14 M5 12h14",
        "edit" => "m4 16 12-12 4 4L8 20l-5 1z M14 6l4 4",
        "search" => "M16 10a6 6 0 1 1-12 0 6 6 0 0 1 12 0z M15 15l6 6",
        "copy" => "M8 8h12v13H8z M5 16H3V3h12v2",
        "external" => "M14 3h7v7 M21 3 11 13 M10 5H4v15h15v-6",
        "eye" => {
            "M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7-10-7-10-7z M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z"
        }
        "eye-off" => "M3 3l18 18 M10 5c7-1 12 7 12 7s-1 2-3 4 M6 7c-2 2-4 5-4 5s5 9 15 6",
        "all" => "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z",
        "star" | "star-on" => "m12 2 3 6.6 7 1-5 5 1.2 7L12 18l-6.2 3.6 1.2-7-5-5 7-1z",
        "login" => "M14 5a5 5 0 1 1-1.6 8L6 19H3v-3l6.5-6.4A5 5 0 0 1 14 5z M16 8h.01",
        "card" => "M3 5h18v14H3z M3 10h18 M6 15h4",
        "note" => "M5 3h10l4 4v14H5z M14 3v5h5 M8 12h8 M8 16h6",
        "recent" => "M4 8a9 9 0 1 1 0 8 M4 3v5h5 M12 7v5l4 2",
        "terminal" => "M3 4h18v16H3z M7 9l3 3-3 3 M13 15h4",
        "audit" => "M12 2 3 6v6c0 5 5 8 9 10 4-2 9-5 9-10V6z M8 12l3 3 5-6",
        "trash" => "M3 6h18 M8 6V3h8v3 M6 6l1 15h10l1-15 M10 10v7 M14 10v7",
        "tag" => "M3 3h8l10 10-8 8L3 11z M7.5 7.5h.01",
        "mail" => "M3 5h18v14H3z M3 5l9 8 9-8",
        "bank" => "M2 8l10-6 10 6H2z M5 10v8 M10 10v8 M15 10v8 M20 10v8 M2 21h20",
        "identity" => {
            "M2 5h20v14H2z M5 15c1-3 6-3 7 0 M10 10a2 2 0 1 1-4 0 2 2 0 0 1 4 0z M15 10h4 M15 14h4"
        }
        "wifi" => "M2 8c5-6 15-6 20 0 M5 12c4-4 10-4 14 0 M9 16c2-2 4-2 6 0 M12 20h.01",
        "server" => "M3 3h18v8H3z M3 13h18v8H3z M6 7h2 M6 17h2",
        "license" => "M4 3h16v18l-4-2-4 2-4-2-4 2z M8 8h8 M8 12h5",
        "archive" => "M3 4h18v5H3z M5 9v11h14V9 M9 12h6",
        "lock" => "M5 10h14v11H5z M8 10V7a4 4 0 0 1 8 0v3 M12 14v3",
        "settings" => "M4 6h16 M4 12h16 M4 18h16 M8 3v6 M16 9v6 M10 15v6",
        _ => "M4 12h16 M12 4v16",
    };
    let filled = name == "star-on";
    svg(move || {let stroke=color(if rail{MUTED}else{GREEN}).to_hex();let fill=if filled{stroke.as_str()}else{"none"};ImageSrc::svg_markup(&format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{d}" fill="{fill}" stroke="{stroke}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>"#))}).w(px(size)).h(px(size)).flex_none()
}
/// Compact desktop target with a real button role, translated name and pointer hint.
pub fn icon_action(
    name: &'static str,
    icon: &'static str,
    rail: bool,
    disabled: bool,
    run: impl Fn() + 'static,
) -> impl IntoElement {
    named_icon_action(tr(name).to_owned(), icon, rail, disabled, run)
}
pub fn named_icon_action(
    name: String,
    icon: &'static str,
    rail: bool,
    disabled: bool,
    run: impl Fn() + 'static,
) -> impl IntoElement {
    let hint = view()
        .rounded(px(6.))
        .border_1()
        .border_color(LINE)
        .bg(CARD)
        .px_2()
        .py_1()
        .child(label(name.clone(), 12., INK));
    // A visible hover hint owns Escape in NSH. While drafting, Escape belongs to the editor.
    let inspector = use_context::<Signal<crate::state::Inspector>>();
    let hint = nsh_base::tooltip()
        .disabled(Prop::bind(move || {
            inspector.is_some_and(|s| s.get() != crate::state::Inspector::Detail)
        }))
        .child(hint);
    view().flex_none().tooltip(hint).child(
        button()
            .accessibility_label(name)
            .disabled(disabled)
            .on_press(run)
            .w(px(if rail { 26. } else { 36. }))
            .h(px(if rail { 24. } else { 32. }))
            .when(cfg!(target_os = "android"), |v| v.w(px(48.)).h(px(48.)))
            .items_center()
            .justify_center()
            .rounded(px(7.))
            .bg(if rail {
                sidebar_tint(0.25)
            } else {
                CARD.into()
            })
            .border_1()
            .border_color(if rail {
                sidebar_tint(0.25)
            } else {
                LINE.into()
            })
            .hover(|s| s.bg(WASH))
            .active(|s| s.opacity(0.68))
            .disabled_style(|s| s.opacity(0.38))
            .focus_visible(move |s| s.outline(px(2.)).outline_color(GREEN))
            .child(glyph(icon, 17., rail)),
    )
}
pub fn kind_icon(k: Kind) -> &'static str {
    match k {
        Kind::Login => "login",
        Kind::Card => "card",
        Kind::Note => "note",
        Kind::Email => "mail",
        Kind::Bank => "bank",
        Kind::Identity => "identity",
        Kind::License => "license",
        Kind::Wireless => "wifi",
        Kind::Server => "server",
        Kind::SshKey => "key",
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
/// Blend existing theme surfaces rather than reuse the dark welcome-screen rail.
pub fn sidebar_tint(weight: f32) -> AdaptiveColor {
    let base = AdaptiveColor::from(PAPER);
    let line = AdaptiveColor::from(LINE);
    AdaptiveColor::new(
        line.light.mix(base.light, weight),
        line.dark.mix(base.dark, weight),
    )
}
pub fn sidebar_heading(name: &'static str) -> View {
    row()
        .justify_between()
        .h(px(24.))
        .mt(px(8.))
        .pl(px(10.))
        .pr(px(6.))
        .child(label(name, 11.5, MUTED).font_weight(FontWeight::SEMIBOLD))
}
pub fn nav(
    t: &str,
    icon: &'static str,
    tag: bool,
    count: impl Fn() -> Option<usize> + 'static,
    selected: impl Fn() -> bool + Copy + 'static,
    run: impl Fn() + 'static,
) -> AnyElement {
    let t = if tag { t } else { tr(t) };
    let name = if tag {
        if english() {
            format!("Tag: {t}")
        } else {
            format!("标签：{t}")
        }
    } else {
        t.to_owned()
    };
    let count = computed(count);
    button()
        .selected(Prop::bind(selected))
        .on_press(run)
        .accessibility_label(name)
        .flex_row()
        .gap(px(7.))
        .items_center()
        .h(px(if cfg!(target_os = "android") {
            48.
        } else {
            26.
        }))
        .pl(px(21.))
        .pr(px(12.))
        .bg(move || sidebar_tint(if selected() { 0.87 } else { 0.25 }))
        .hover(|s| s.bg(sidebar_tint(0.58)))
        .active(|s| s.opacity(0.7))
        .focus_visible(|s| s.outline(px(1.)).outline_color(GREEN))
        .child(glyph(icon, 15., true))
        .child(label(t.to_owned(), 13., INK).flex_1().number_of_lines(1))
        .child(when(
            move || count.get().is_some(),
            move || {
                view()
                    .px(px(6.))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(LINE)
                    .child(label(
                        move || count.get().unwrap_or_default().to_string(),
                        11.5,
                        MUTED,
                    ))
            },
        ))
        .into_element()
}
pub fn item_button(
    selected: impl Fn() -> bool + Copy + 'static,
    run: impl Fn() + 'static,
    body: impl IntoElement,
) -> impl IntoElement {
    button()
        .on_press(run)
        .w_full()
        .px_3()
        .h(px(if cfg!(target_os = "macos") { 50. } else { 64. }))
        .selected(Prop::bind(selected))
        .justify_center()
        .rounded(px(if cfg!(target_os = "macos") { 4. } else { 9. }))
        .when(cfg!(target_os = "macos"), |v| {
            v.border_l(px(3.))
                .border_color(move || if selected() { GREEN } else { CARD })
        })
        .bg(move || if selected() { WASH } else { CARD })
        .hover(|s| s.bg(WASH))
        .active(|s| s.opacity(0.76))
        .focus_visible(|s| s.outline(px(1.)).outline_color(GREEN))
        .child(body)
}
