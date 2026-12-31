//! Native GPUI building blocks shared by the desktop pages.
use super::theme::Palette;
use gpui::{
    Div, ElementId, FontWeight, Stateful, div, linear_color_stop, linear_gradient, prelude::*, px,
    rgb,
};

pub(super) fn row() -> Div {
    div().flex().items_center().gap_2()
}

pub(super) fn column() -> Div {
    div().flex().flex_col().min_w_0()
}

pub(super) fn icon(symbol: &'static str, size: f32) -> Div {
    div()
        .font_family("Segoe MDL2 Assets")
        .text_size(px(size))
        .line_height(px(size + 2.))
        .flex_shrink_0()
        .child(symbol)
}

pub(super) fn app_icon(size: f32) -> Div {
    row()
        .justify_center()
        .size(px(size))
        .flex_shrink_0()
        .rounded(px(size * 0.245))
        .bg(linear_gradient(
            145.,
            linear_color_stop(rgb(0x53baff), 0.),
            linear_color_stop(rgb(0x0562e6), 1.),
        ))
        .shadow_sm()
        .text_size(px(size * 0.56))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(0xffffff))
        .child("拼")
}

pub(super) fn title(label: &'static str) -> Div {
    div()
        .text_size(px(24.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}

impl Palette {
    pub fn group(self) -> Div {
        column()
            .bg(rgb(self.surface))
            .border_1()
            .border_color(rgb(self.line))
            .rounded(px(14.))
            .overflow_hidden()
    }

    pub fn detail(self, text: impl Into<gpui::SharedString>) -> Div {
        div()
            .text_size(px(13.))
            .text_color(rgb(self.secondary))
            .line_height(px(21.))
            .child(text.into())
    }

    pub fn button(
        self,
        id: impl Into<ElementId>,
        label: impl Into<gpui::SharedString>,
    ) -> Stateful<Div> {
        self.button_base(id, label.into())
            .hover(|el| el.bg(rgb(self.hover)))
    }

    fn button_base(self, id: impl Into<ElementId>, label: gpui::SharedString) -> Stateful<Div> {
        row()
            .id(id)
            .justify_center()
            .px_3()
            .h(px(30.))
            .flex_shrink_0()
            .bg(rgb(self.inset))
            .rounded(px(7.))
            .text_size(px(13.))
            .text_color(rgb(self.ink))
            .cursor_pointer()
            .active(|el| el.opacity(0.65))
            .child(label)
    }

    pub fn primary(self, id: &'static str, label: &'static str) -> Stateful<Div> {
        self.button_base(id, label.into())
            .bg(rgb(self.selected))
            .text_color(rgb(0xffffff))
            .hover(|el| el.bg(rgb(0x005ec5)))
    }
}
