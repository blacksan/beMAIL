//! The title bar (Windows and Linux), the sidebar (macOS and Linux) and the icon rail
//! with its folder pane (Windows).

use bemail_engine::{Account, AccountKind, Folder, FolderRole, MessageId};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Decorations, Div, MouseButton, Role, SharedString, Stateful, Window,
    WindowControlArea, div, img, px, rgb,
};

use super::ops::Target;
use super::widgets::{Kind, MEDIUM, SEMIBOLD, bar, button, card, pill, round, tag};
use super::{Layout, Mail, Screen, View};
use crate::icons::{icon, mark};
use crate::theme::Theme;

pub const TITLE_HEIGHT: f32 = 60.;

/// Messages being dragged onto a folder.
#[derive(Clone)]
pub struct Dragged(pub Vec<MessageId>);

/// What follows the pointer during that drag.
pub struct DragLabel {
    pub text: SharedString,
    pub theme: Theme,
}

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(14.))
            .h(px(36.))
            .flex()
            .items_center()
            .rounded_full()
            .bg(self.theme.pri)
            .text_color(self.theme.onpri)
            .font_family(crate::FONT)
            .font_weight(SEMIBOLD)
            .text_size(px(13.))
            .child(self.text.clone())
    }
}

pub fn folder_icon(role: FolderRole) -> &'static str {
    match role {
        FolderRole::Inbox => "mail",
        FolderRole::Sent => "send",
        FolderRole::Drafts => "draft",
        FolderRole::Archive => "archive",
        FolderRole::Spam => "spam",
        FolderRole::Trash => "trash",
        FolderRole::Custom => "folder",
    }
}

impl Mail {
    pub(super) fn demo_tag(&self) -> Option<Div> {
        self.demo.then(|| tag("Demo mail", self.theme.acc))
    }

    /// The search pill. Its place depends on the layout.
    pub(super) fn search_field(&self) -> Div {
        let t = self.theme;
        div()
            .h(px(44.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(16.))
            .rounded_full()
            .bg(t.s1)
            .border_1()
            .border_color(t.out)
            .text_size(px(14.))
            .child(icon("line-search", 20., t.mut_))
            .child(
                div().flex_1().child(
                    Input::new(&self.search)
                        .appearance(false)
                        .aria_label("Search all mail"),
                ),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(SEMIBOLD)
                    .text_color(t.mut_)
                    .child(self.layout.key("K")),
            )
    }

    fn caption_buttons(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        // Where the desktop draws its own decorations, a second set would be wrong. A layout
        // tried out on another system draws them anyway.
        let own = self.layout != Layout::native()
            || cfg!(windows)
            || matches!(window.window_decorations(), Decorations::Client { .. });
        if !own {
            return None;
        }
        let windows = self.layout == Layout::Windows;
        let make = |id: &'static str, label: &'static str, name: &str, area| {
            let button = button(&t, id, label)
                .occlude()
                .window_control_area(area)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .flex()
                .items_center()
                .justify_center();
            if windows {
                button
                    .w(px(46.))
                    .h(px(40.))
                    .hover(|s| s.bg(t.tonal))
                    .child(icon(name, 16., t.ink))
            } else {
                button
                    .size(px(28.))
                    .rounded_full()
                    .bg(t.tonal)
                    .hover(|s| s.opacity(0.8))
                    .child(icon(name, 14., t.ink))
            }
        };
        let (min, max, close) = if windows {
            ("caption-min", "caption-max", "caption-close")
        } else {
            ("win-min", "win-max", "win-close")
        };
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(if windows { 0. } else { 16. }))
                .child(
                    make("win-min", "Minimise", min, WindowControlArea::Min)
                        .on_click(|_, window, _| window.minimize_window()),
                )
                .child(
                    make("win-max", "Maximise", max, WindowControlArea::Max)
                        .on_click(|_, window, _| window.zoom_window()),
                )
                .child(
                    make("win-close", "Close", close, WindowControlArea::Close)
                        .on_click(cx.listener(|this, _, window, cx| this.close_window(window, cx))),
                ),
        )
    }

    pub(super) fn title_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let drag = |area: Div| {
            area.window_control_area(WindowControlArea::Drag)
                .on_mouse_down(MouseButton::Left, |event, window, _| {
                    if cfg!(target_os = "linux") {
                        if event.click_count == 2 {
                            window.zoom_window();
                        } else {
                            window.start_window_move();
                        }
                    }
                })
        };
        let t = self.theme;
        let name = drag(div().flex_1().h_full().flex().items_center().gap(px(12.)))
            .pl(px(20.))
            .text_size(px(15.))
            .font_weight(SEMIBOLD)
            .child(img(mark()).size(px(30.)))
            .child("beMAIL")
            .children(self.demo_tag());
        let right = drag(div().flex_1().h_full().flex().items_center().justify_end())
            .pr(px(if self.layout == Layout::Windows {
                4.
            } else {
                20.
            }))
            .children(self.caption_buttons(window, cx));
        div()
            .h(px(TITLE_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .child(name)
            .child(self.search_field().w(px(460.)).when(t.dark, |d| d.bg(t.s1)))
            .child(right)
    }

    pub(super) fn navigation(&mut self, cx: &mut Context<Self>) -> AnyElement {
        match self.layout {
            Layout::Windows => {
                let pane = self.folder_pane.then(|| self.folder_pane_view(cx));
                div()
                    .flex_none()
                    .flex()
                    .gap(px(16.))
                    .min_h_0()
                    .child(self.rail(cx))
                    .children(pane)
                    .into_any_element()
            }
            _ => self.sidebar(cx).into_any_element(),
        }
    }

    fn rail(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let item = |id: &'static str, name: &'static str, icon_name: &str, on: bool| {
            let color = if on { t.onsel } else { t.mut_ };
            button(&t, id, name)
                .aria_selected(on)
                .w(px(72.))
                .h(px(64.))
                .flex_none()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(3.))
                .rounded(px(26.))
                .text_size(px(12.))
                .font_weight(SEMIBOLD)
                .text_color(color)
                .map(|d| {
                    if on {
                        d.bg(t.sel)
                    } else {
                        d.hover(|s| s.bg(t.tonal))
                    }
                })
                .child(icon(icon_name, 26., color))
                .child(name)
        };
        let mail = self.screen == Screen::Mail && !self.folder_pane;
        bar(&t)
            .id("rail")
            .w(px(88.))
            .p(px(8.))
            .gap(px(4.))
            .flex_col()
            .rounded(px(34.))
            .overflow_y_scroll()
            .child(
                round(&t, "new-message", "New message", 72., t.fab)
                    .rounded(px(26.))
                    .child(icon("compose", 28., t.onfab))
                    .on_click(cx.listener(|this, _, _, cx| this.new_message(cx))),
            )
            .child(div().h(px(8.)).flex_none())
            .child(
                item(
                    "rail-inbox",
                    "Inbox",
                    "inbox",
                    mail && self.view == View::AllInboxes,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.folder_pane = false;
                    this.set_view(View::AllInboxes, cx);
                })),
            )
            .child(
                item(
                    "rail-starred",
                    "Starred",
                    "star",
                    mail && self.view == View::Starred,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.folder_pane = false;
                    this.set_view(View::Starred, cx);
                })),
            )
            .child(
                item("rail-folders", "Folders", "folder", self.folder_pane).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.folder_pane = !this.folder_pane;
                        this.screen = Screen::Mail;
                        cx.notify();
                    },
                )),
            )
            .child(
                item(
                    "rail-calendar",
                    "Calendar",
                    "calendar",
                    self.screen == Screen::Calendar,
                )
                .on_click(cx.listener(|this, _, window, cx| this.show_calendar(window, cx))),
            )
            .child(
                item(
                    "rail-accounts",
                    "Accounts",
                    "accounts",
                    self.screen == Screen::Accounts,
                )
                .on_click(cx.listener(|this, _, window, cx| this.show_accounts(window, cx))),
            )
            .child(div().flex_1())
            .child(
                item("rail-sync", "Sync", "sync", false)
                    .aria_label(format!("Check mail now. {}", self.sync_status()))
                    .on_click(cx.listener(|this, _, _, cx| this.check_mail(cx))),
            )
            .child(
                item(
                    "rail-settings",
                    "Settings",
                    "settings",
                    self.screen == Screen::Settings,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.screen = Screen::Settings;
                    this.folder_pane = false;
                    cx.notify();
                })),
            )
    }

    fn folder_pane_view(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        card(&t)
            .id("folder-pane")
            .w(px(232.))
            .flex_none()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.))
            .p(px(12.))
            .children(self.folder_items(false, cx))
    }

    /// One row of the sidebar.
    fn side_button(
        &self,
        id: impl Into<gpui_kit::ElementId>,
        icon_name: &str,
        label: SharedString,
        count: u32,
        on: bool,
    ) -> Stateful<Div> {
        let t = self.theme;
        let color = if on { t.onsel } else { t.mut_ };
        let name: SharedString = if count > 0 {
            format!("{label}, {count}").into()
        } else {
            label.clone()
        };
        button(&t, id, name)
            .role(Role::Tab)
            .aria_selected(on)
            .h(px(40.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(11.))
            .pl(px(12.))
            .pr(px(14.))
            .rounded_full()
            .text_size(px(14.))
            .font_weight(if on { SEMIBOLD } else { MEDIUM })
            .map(|d| {
                if on {
                    d.bg(t.sel).text_color(t.onsel)
                } else {
                    d.hover(|s| s.bg(t.tonal))
                }
            })
            .child(icon(icon_name, 21., color))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .when(count > 0, |d| {
                d.child(
                    div()
                        .text_size(px(12.))
                        .font_weight(SEMIBOLD)
                        .text_color(color)
                        .child(count.to_string()),
                )
            })
    }

    /// A row of the sidebar that shows some mail.
    fn side_item(
        &self,
        id: impl Into<gpui_kit::ElementId>,
        icon_name: &str,
        label: SharedString,
        count: u32,
        view: View,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let on = self.view == view && self.screen == Screen::Mail;
        self.side_button(id, icon_name, label, count, on)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.folder_pane = false;
                this.set_view(view, cx);
            }))
    }

    fn folder_row(
        &self,
        account: &Account,
        folder: &Folder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let pop = account.settings.kind == AccountKind::Pop3 && folder.role == FolderRole::Inbox;
        let (icon_name, label): (&str, SharedString) = if pop {
            let here = if self.layout == Layout::Mac {
                "On this Mac"
            } else {
                "On this computer"
            };
            ("device", here.into())
        } else {
            (folder_icon(folder.role), folder.name.clone().into())
        };
        let count = if matches!(folder.role, FolderRole::Inbox | FolderRole::Custom) {
            folder.unread
        } else {
            0
        };
        let id = folder.id;
        self.side_item(
            ("folder", id as u64),
            icon_name,
            label,
            count,
            View::Folder(id),
            cx,
        )
        .drag_over::<Dragged>(move |style, _, _, _| style.bg(t.tonal))
        .on_drop(cx.listener(move |this, dragged: &Dragged, window, cx| {
            this.move_messages(dragged.0.clone(), Target::Folder(id), window, cx);
        }))
    }

    fn folder_items(&mut self, inboxes: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = self.theme;
        let c = self.counts;
        let mut items: Vec<AnyElement> = Vec::new();
        if inboxes {
            items.push(
                self.side_item(
                    "view-all",
                    "inbox",
                    "All inboxes".into(),
                    c.all_inboxes_unread,
                    View::AllInboxes,
                    cx,
                )
                .into_any_element(),
            );
            items.push(
                self.side_item(
                    "view-starred",
                    "star",
                    "Starred".into(),
                    c.starred,
                    View::Starred,
                    cx,
                )
                .into_any_element(),
            );
        }
        items.push(
            self.side_item(
                "view-drafts",
                "draft",
                "Drafts".into(),
                c.drafts,
                View::Drafts,
                cx,
            )
            .into_any_element(),
        );
        items.push(
            self.side_item(
                "view-outbox",
                "outbox",
                "Outbox".into(),
                c.outbox,
                View::Outbox,
                cx,
            )
            .into_any_element(),
        );
        if inboxes {
            let on = self.screen == Screen::Calendar;
            items.push(
                self.side_button("view-calendar", "calendar", "Calendar".into(), 0, on)
                    .on_click(cx.listener(|this, _, window, cx| this.show_calendar(window, cx)))
                    .into_any_element(),
            );
        }
        let accounts = self.accounts.clone();
        for account in &accounts {
            let id = account.id;
            let kind = account.settings.kind;
            let more = self.expanded.contains(&id);
            let mut folders: Vec<Folder> = self
                .folders
                .iter()
                .filter(|f| f.account == id && f.role != FolderRole::Drafts)
                .cloned()
                .collect();
            folders.sort_by_key(|f| match f.role {
                FolderRole::Inbox => 0,
                FolderRole::Archive => 1,
                FolderRole::Custom => 2,
                FolderRole::Sent => 3,
                FolderRole::Spam => 4,
                FolderRole::Trash => 5,
                FolderRole::Drafts => 6,
            });
            // Sent, Spam and Trash stay folded away until asked for.
            let shown = |f: &Folder| {
                more || self.view == View::Folder(f.id)
                    || matches!(
                        f.role,
                        FolderRole::Inbox | FolderRole::Archive | FolderRole::Custom
                    )
            };
            let foldable = folders.iter().any(|f| !shown(f)) || more;
            items.push(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.))
                    .pl(px(12.))
                    .pr(px(8.))
                    .pt(px(10.))
                    .pb(px(2.))
                    .text_size(px(13.))
                    .font_weight(SEMIBOLD)
                    .text_color(t.mut_)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(account.settings.name.clone()),
                    )
                    .when(foldable, |d| {
                        d.child(
                            button(&t, ("more", id as u64), "Show all folders")
                                .aria_expanded(more)
                                .size(px(24.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .child(icon(
                                    if more { "line-down" } else { "line-chevron" },
                                    16.,
                                    t.mut_,
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.expanded.remove(&id) {
                                        this.expanded.insert(id);
                                    }
                                    cx.notify();
                                })),
                        )
                    })
                    .child(tag(
                        kind.label(),
                        if kind == AccountKind::Pop3 {
                            t.acc
                        } else {
                            t.pri
                        },
                    ))
                    .into_any_element(),
            );
            for folder in folders.iter().filter(|f| shown(f)) {
                items.push(self.folder_row(account, folder, cx).into_any_element());
            }
        }
        items
    }

    fn traffic_lights(&self, cx: &mut Context<Self>) -> Div {
        let native = Layout::native() == Layout::Mac;
        let strip = div()
            .flex_none()
            .h(px(30.))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(7.))
            .mb(px(4.))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move());
        let strip = if native {
            // AppKit draws the lights here.
            strip.child(div().w(px(58.)))
        } else {
            let light = |id: &'static str, label: &'static str, color: u32| {
                button(&self.theme, id, label)
                    .size(px(12.))
                    .rounded_full()
                    .bg(rgb(color))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            };
            strip
                .child(
                    light("light-close", "Close", 0xFF5F57)
                        .on_click(cx.listener(|this, _, window, cx| this.close_window(window, cx))),
                )
                .child(
                    light("light-min", "Minimise", 0xFEBC2E)
                        .on_click(|_, window, _| window.minimize_window()),
                )
                .child(
                    light("light-max", "Maximise", 0x28C840)
                        .on_click(|_, window, _| window.zoom_window()),
                )
        };
        strip.child(div().flex_1()).children(self.demo_tag())
    }

    fn sidebar(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let items = self.folder_items(true, cx);
        let status = self.sync_status();
        card(&t)
            .w(px(248.))
            .flex_none()
            .min_h_0()
            .flex()
            .flex_col()
            .p(px(14.))
            .gap(px(10.))
            .overflow_hidden()
            .when(self.layout == Layout::Mac, |d| {
                d.child(self.traffic_lights(cx))
            })
            .child(
                pill(
                    &t,
                    "new-message",
                    "New message",
                    Some("compose"),
                    Kind::Primary,
                )
                .on_click(cx.listener(|this, _, _, cx| this.new_message(cx))),
            )
            .child(
                div()
                    .id("folders")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .children(items),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(13.))
                    .text_color(t.mut_)
                    .child(
                        round(&t, "sync", "Check mail now", 36., t.s1)
                            .child(icon("sync", 20., t.good))
                            .on_click(cx.listener(|this, _, _, cx| this.check_mail(cx))),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(status))
                    .child(
                        round(&t, "accounts", "Accounts", 40., t.tonal)
                            .child(icon("accounts", 20., t.ink))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.show_accounts(window, cx)),
                            ),
                    )
                    .child(
                        round(&t, "settings", "Settings", 40., t.tonal)
                            .child(icon("settings", 20., t.ink))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.screen = Screen::Settings;
                                cx.notify();
                            })),
                    ),
            )
    }
}
