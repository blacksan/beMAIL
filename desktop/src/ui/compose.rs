//! The editor window: recipients as chips, formatting, attachments, the quoted original and
//! drafts that save themselves. One thread per window writes to the engine in order, so a
//! late save can never create a second draft or revive a sent one.

mod suggestions;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use bemail_engine::{Account, AccountId, Address, ComposeKind, Draft, DraftId, MessageId, Result};
use gpui_kit::component::input::{
    Input, InputEvent, InputState, TextDecoration, Textarea, TextareaState,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, App, Bounds, Context, Div, Entity, FocusHandle, FontStyle, FontWeight,
    HighlightStyle, KeyBinding, PathPromptOptions, Pixels, Role, ScrollHandle, SharedString,
    Stateful, Subscription, Task, TitlebarOptions, UnderlineStyle, Window, WindowBounds,
    WindowOptions, actions, anchored, deferred, div, point, px, size,
};

use suggestions::{CloseSuggestions, NextSuggestion, PreviousSuggestion, TakeSuggestion};

use super::widgets::{Kind, MEDIUM, SEMIBOLD, avatar, bar, button, card, disc, icon_button, pill};
use super::{Layout, Mail};
use crate::icons::icon;
use crate::mail::{self, Quote};
use crate::richtext::{BOLD, ITALIC, RichText, UNDERLINE};
use crate::service::Service;
use crate::suggest::Offer;
use crate::theme::Theme;

actions!(
    compose,
    [
        Send,
        Bold,
        Italic,
        Underline,
        BulletList,
        Attach,
        CloseWindow
    ]
);

pub fn bind_keys(cx: &mut App) {
    let m = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    // Bound once when the app starts, so the strings may live as long as it does.
    let key = |keys: &str| -> &'static str { keys.replace("mod", m).leak() };
    let context = Some("Compose");
    cx.bind_keys([
        KeyBinding::new(key("mod-enter"), Send, context),
        KeyBinding::new(key("mod-b"), Bold, context),
        KeyBinding::new(key("mod-i"), Italic, context),
        KeyBinding::new(key("mod-u"), Underline, context),
        KeyBinding::new(key("mod-shift-l"), BulletList, context),
        KeyBinding::new(key("mod-shift-a"), Attach, context),
        KeyBinding::new(key("mod-w"), CloseWindow, context),
        KeyBinding::new("escape", CloseWindow, context),
    ]);
    suggestions::bind_keys(cx);
}

/// What Undo brings back.
pub enum Restore {
    Quick { message: MessageId, text: String },
    Editor(Box<Draft>),
}

enum Job {
    Save(Box<Draft>),
    Delete,
    Send(Box<Draft>, u32),
    /// Answered once everything before it is done.
    Flush(async_channel::Sender<()>),
}

enum Done {
    Saved(Result<DraftId>),
    Sent(Result<DraftId>, Box<Draft>),
}

/// Applies the jobs one after another on its own thread.
fn writer(
    service: Service,
    mut id: Option<DraftId>,
) -> (async_channel::Sender<Job>, async_channel::Receiver<Done>) {
    let (jobs, work) = async_channel::unbounded::<Job>();
    let (done, results) = async_channel::unbounded();
    let spawned = std::thread::Builder::new()
        .name("bemail-drafts".into())
        .spawn(move || {
            while let Ok(job) = work.recv_blocking() {
                match job {
                    Job::Save(mut draft) => {
                        draft.id = id;
                        let saved = service.save_draft(*draft);
                        if let Ok(new) = &saved {
                            id = Some(*new);
                        }
                        let _ = done.send_blocking(Done::Saved(saved));
                    }
                    Job::Delete => {
                        if let Some(old) = id.take() {
                            let _ = service.delete_draft(old);
                        }
                    }
                    Job::Send(mut draft, delay) => {
                        draft.id = id;
                        let sent = service.send((*draft).clone(), delay);
                        let _ = done.send_blocking(Done::Sent(sent, draft));
                    }
                    Job::Flush(answer) => {
                        let _ = answer.send_blocking(());
                    }
                }
            }
        });
    if let Err(error) = spawned {
        eprintln!("cannot start the draft thread: {error}");
    }
    (jobs, results)
}

#[derive(Clone, Copy, PartialEq)]
enum Line {
    To,
    Cc,
    Bcc,
}

struct Recipients {
    line: Line,
    chips: Vec<Address>,
    input: Entity<InputState>,
    /// The row as last laid out.
    place: Bounds<Pixels>,
}

pub struct Compose {
    main: Entity<Mail>,
    service: Service,
    theme: Theme,
    layout: Layout,
    accounts: Vec<Account>,
    account: AccountId,
    kind: ComposeKind,
    source: Option<MessageId>,
    to: Recipients,
    cc: Recipients,
    bcc: Recipients,
    show_cc: bool,
    subject: Entity<InputState>,
    body: Entity<TextareaState>,
    rich: RichText,
    quote: Option<Quote>,
    attachments: Vec<(PathBuf, u64)>,
    /// The line under the title.
    pub status: SharedString,
    error: Option<SharedString>,
    from_open: bool,
    /// The people offered under a field, and the question behind them.
    offered: Option<(Line, Offer)>,
    lookup: Option<(Line, Task<()>)>,
    offered_scroll: ScrollHandle,
    /// Everyone the accounts' servers have named, to have them at once while typing goes on.
    named: HashMap<AccountId, Vec<Address>>,
    confirm_discard: bool,
    /// Changed since it was opened.
    touched: bool,
    /// Sent or discarded: nothing more to save.
    finished: bool,
    sending: bool,
    existed: bool,
    jobs: async_channel::Sender<Job>,
    autosave: Option<Task<()>>,
    focus: FocusHandle,
    window: AnyWindowHandle,
    _subscriptions: Vec<Subscription>,
}

fn title(kind: ComposeKind) -> &'static str {
    match kind {
        ComposeKind::New => "New message",
        ComposeKind::Reply => "Reply",
        ComposeKind::ReplyAll => "Reply to all",
        ComposeKind::Forward => "Forward",
    }
}

pub fn open(draft: Draft, main: Entity<Mail>, cx: &mut App) {
    let layout = main.read(cx).layout;
    let attach = main.update(cx, |main, _| std::mem::take(&mut main.attach_on_open));
    // A draft that came back from the outbox says why.
    let failed = draft
        .id
        .and_then(|id| main.read(cx).draft_errors.get(&id).cloned());
    let mac = layout == Layout::Mac;
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(700.), px(748.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(format!("beMAIL: {}", title(draft.kind)).into()),
            appears_transparent: mac && Layout::native() == Layout::Mac,
            traffic_light_position: Some(point(px(20.), px(26.))),
        }),
        window_min_size: Some(size(px(520.), px(520.))),
        app_id: Some("bemail".into()),
        ..Default::default()
    };
    let owner = main.clone();
    let task = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| Compose::new(draft, owner, window, cx))
    });
    cx.spawn(async move |cx| match task.await {
        Ok((window, compose)) => {
            cx.update(|cx| {
                main.update(cx, |main, _| {
                    main.composers.retain(|c| c.upgrade().is_some());
                    main.composers.push(compose.downgrade());
                });
                window
                    .update(cx, |_, window, cx| {
                        if let Some(failed) = failed {
                            compose.update(cx, |c, _| {
                                c.error = Some(format!("Not sent: {failed}").into());
                            });
                        }
                        window.activate_window();
                        if attach {
                            compose.update(cx, |c, cx| c.attach(window, cx));
                        }
                    })
                    .ok();
            });
        }
        Err(error) => eprintln!("could not open the editor: {error:#}"),
    })
    .detach();
}

impl Compose {
    pub fn new(
        draft: Draft,
        main: Entity<Mail>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (theme, layout, accounts, service) = {
            let main = main.read(cx);
            (
                main.theme,
                main.layout,
                main.accounts.clone(),
                main.service.clone(),
            )
        };
        let (rich, quote) = mail::incoming(&draft.text, draft.html.as_deref());
        let existed = draft.id.is_some();
        // Text carried over from the quick reply bar is worth keeping.
        let touched = !rich.text().trim().is_empty();
        let mut recipients = |line, chips: Vec<Address>| Recipients {
            line,
            chips,
            input: cx.new(|cx| InputState::new(window, cx)),
            place: Bounds::default(),
        };
        let to = recipients(Line::To, draft.to);
        let cc = recipients(Line::Cc, draft.cc);
        let bcc = recipients(Line::Bcc, draft.bcc);
        let subject = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(draft.subject)
                .placeholder("Subject")
        });
        let text = rich.text().to_string();
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Write your message")
                .default_value(text)
        });

        let mut subscriptions = Vec::new();
        for recipients in [&to, &cc, &bcc] {
            let line = recipients.line;
            subscriptions.push(cx.subscribe_in(
                &recipients.input,
                window,
                move |this, input, event, window, cx| match event {
                    InputEvent::Change => {
                        let value = input.read(cx).value().to_string();
                        if value.ends_with([',', ';']) {
                            this.commit(line, window, cx);
                        } else {
                            this.suggest(line, cx);
                        }
                        this.changed(cx);
                    }
                    InputEvent::PressEnter { secondary, .. } => {
                        this.commit(line, window, cx);
                        if *secondary {
                            this.send(window, cx);
                        }
                    }
                    InputEvent::Blur => this.commit(line, window, cx),
                    // Something may have been left there, and the sender changed since.
                    InputEvent::Focus => this.suggest(line, cx),
                },
            ));
        }
        subscriptions.push(
            cx.subscribe_in(&subject, window, |this, _, event, window, cx| match event {
                InputEvent::Change => this.changed(cx),
                InputEvent::PressEnter {
                    secondary: true, ..
                } => this.send(window, cx),
                _ => {}
            }),
        );
        subscriptions.push(
            cx.subscribe_in(&body, window, |this, body, event, window, cx| match event {
                InputEvent::Change => {
                    let (text, caret) = {
                        let body = body.read(cx);
                        (body.value().to_string(), body.cursor())
                    };
                    if text != this.rich.text() {
                        this.rich.edit(&text, caret);
                        this.decorate(cx);
                        this.changed(cx);
                    }
                }
                InputEvent::PressEnter {
                    secondary: true, ..
                } => this.send(window, cx),
                _ => cx.notify(),
            }),
        );
        // The toolbar lights up with the selection.
        subscriptions.push(cx.observe(&body, |_, _, cx| cx.notify()));

        let (jobs, results) = writer(service.clone(), draft.id);
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(done) = results.recv().await {
                if this
                    .update_in(cx, |this, window, cx| this.done(done, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            weak.update(cx, |this, cx| this.keep(cx)).ok();
            true
        });
        // Quitting must not lose the last words.
        subscriptions.push(cx.on_app_quit(|this, cx| {
            let done = this.flush(cx);
            async move {
                let _ = done.recv().await;
            }
        }));

        let focus = cx.focus_handle();
        if to.chips.is_empty() {
            to.input.update(cx, |input, cx| input.focus(window, cx));
        } else {
            body.update(cx, |body, cx| {
                // Carry on where the quick reply or the saved draft left off.
                let end = body.value().len();
                body.set_selected_range(end..end, cx);
                body.focus(window, cx);
            });
        }
        let show_cc = !cc.chips.is_empty() || !bcc.chips.is_empty();
        let mut this = Self {
            main,
            service,
            theme,
            layout,
            account: draft.account,
            accounts,
            kind: draft.kind,
            source: draft.source,
            to,
            cc,
            bcc,
            show_cc,
            subject,
            body,
            rich,
            quote,
            attachments: Vec::new(),
            status: if existed { "Draft saved" } else { "" }.into(),
            error: None,
            from_open: false,
            offered: None,
            lookup: None,
            offered_scroll: ScrollHandle::new(),
            named: HashMap::new(),
            confirm_discard: false,
            touched: false,
            finished: false,
            sending: false,
            existed,
            jobs,
            autosave: None,
            focus,
            window: window.window_handle(),
            _subscriptions: subscriptions,
        };
        this.decorate(cx);
        this.add_files(draft.attachments, cx);
        if touched && !existed {
            this.changed(cx);
        }
        this
    }

    pub fn window(&self) -> AnyWindowHandle {
        self.window
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn set_accounts(&mut self, accounts: Vec<Account>, cx: &mut Context<Self>) {
        if !accounts.iter().any(|a| a.id == self.account)
            && let Some(first) = accounts.first()
        {
            self.account = first.id;
            self.sender_changed(cx);
        }
        self.accounts = accounts;
        cx.notify();
    }

    fn line(&mut self, line: Line) -> &mut Recipients {
        match line {
            Line::To => &mut self.to,
            Line::Cc => &mut self.cc,
            Line::Bcc => &mut self.bcc,
        }
    }

    /// Turns typed addresses into chips. What cannot be read stays in the field.
    fn commit(&mut self, line: Line, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_suggesting(line, cx);
        let input = self.line(line).input.clone();
        let typed = input.read(cx).value().to_string();
        if typed.trim().is_empty() {
            return;
        }
        let (good, bad) = mail::parse_addresses(&typed);
        let rest = bad.join(", ");
        self.error = (!bad.is_empty()).then(|| format!("Not an email address: {rest}").into());
        self.line(line).chips.extend(good);
        if rest != typed {
            input.update(cx, |input, cx| input.set_value(rest, window, cx));
        }
        self.changed(cx);
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.touched = true;
        self.confirm_discard = false;
        let timer = cx.background_executor().timer(Duration::from_millis(1200));
        self.autosave = Some(cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |this, cx| this.save_now(cx)).ok();
        }));
        cx.notify();
    }

    /// The draft as it stands, attachments and unfinished addresses included.
    pub fn draft(&self, cx: &App) -> Draft {
        let line = |recipients: &Recipients| {
            let mut all = recipients.chips.clone();
            all.extend(mail::parse_addresses(&recipients.input.read(cx).value()).0);
            all
        };
        let (text, html) = mail::outgoing(&self.rich, self.quote.as_ref());
        Draft {
            id: None,
            account: self.account,
            kind: self.kind,
            source: self.source,
            to: line(&self.to),
            cc: line(&self.cc),
            bcc: line(&self.bcc),
            subject: self.subject.read(cx).value().trim().to_string(),
            text,
            html,
            attachments: self.attachments.iter().map(|(p, _)| p.clone()).collect(),
        }
    }

    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        self.autosave = None;
        if self.finished || self.sending || !self.touched {
            return;
        }
        let draft = self.draft(cx);
        if !mail::is_blank(&draft) {
            let _ = self.jobs.try_send(Job::Save(Box::new(draft)));
        }
    }

    /// Keeps what was written and answers once it is on disk.
    pub fn flush(&mut self, cx: &mut Context<Self>) -> async_channel::Receiver<()> {
        self.keep(cx);
        let (answer, done) = async_channel::bounded(1);
        let _ = self.jobs.try_send(Job::Flush(answer));
        done
    }

    /// The window is closing: keep what was written.
    fn keep(&mut self, cx: &mut Context<Self>) {
        if self.finished || self.sending {
            return;
        }
        if self.touched && mail::is_blank(&self.draft(cx)) {
            let _ = self.jobs.try_send(Job::Delete);
        } else {
            self.save_now(cx);
        }
    }

    fn done(&mut self, done: Done, window: &mut Window, cx: &mut Context<Self>) {
        match done {
            Done::Saved(Ok(_)) => {
                self.existed = true;
                self.status = "Draft saved".into();
            }
            Done::Saved(Err(error)) => {
                self.status = "Not saved".into();
                self.error = Some(error.to_string().into());
            }
            Done::Sent(Ok(id), draft) => {
                self.finished = true;
                self.main
                    .update(cx, |main, cx| main.queued(id, Restore::Editor(draft), cx));
                window.remove_window();
            }
            Done::Sent(Err(error), _) => {
                self.sending = false;
                self.status = "Not sent".into();
                self.error = Some(error.to_string().into());
            }
        }
        cx.notify();
    }

    pub fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sending || self.finished {
            return;
        }
        for line in [Line::To, Line::Cc, Line::Bcc] {
            self.commit(line, window, cx);
        }
        let leftover = [&self.to, &self.cc, &self.bcc]
            .iter()
            .any(|r| !r.input.read(cx).value().trim().is_empty());
        if leftover {
            cx.notify();
            return;
        }
        let draft = self.draft(cx);
        if draft.to.is_empty() && draft.cc.is_empty() && draft.bcc.is_empty() {
            self.error = Some("Add at least one recipient".into());
            cx.notify();
            return;
        }
        self.sending = true;
        self.autosave = None;
        self.error = None;
        self.status = "Sending\u{2026}".into();
        let delay = self.main.read(cx).settings.undo_send_seconds;
        let _ = self.jobs.try_send(Job::Send(Box::new(draft), delay));
        cx.notify();
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let nothing = !self.existed && !self.touched;
        if !nothing && !self.confirm_discard {
            // A second press does it.
            self.confirm_discard = true;
            self.error = Some("Press Discard again to delete this draft".into());
            cx.notify();
            return;
        }
        self.finished = true;
        self.autosave = None;
        let _ = self.jobs.try_send(Job::Delete);
        window.remove_window();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.from_open {
            self.from_open = false;
            cx.notify();
            return;
        }
        self.keep(cx);
        window.remove_window();
    }

    fn add_files(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        let sized = cx.background_executor().spawn(async move {
            paths
                .into_iter()
                .filter_map(|path| {
                    let meta = std::fs::metadata(&path).ok()?;
                    meta.is_file().then_some((path, meta.len()))
                })
                .collect::<Vec<_>>()
        });
        let was_touched = self.touched;
        let opening = self.attachments.is_empty() && !was_touched;
        cx.spawn(async move |this, cx| {
            let files = sized.await;
            this.update(cx, |this, cx| {
                this.attachments.extend(files);
                if !opening {
                    this.changed(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let chosen = chosen.await;
            this.update(cx, |this, cx| match chosen {
                Ok(Ok(Some(paths))) => {
                    this.touched = true;
                    this.add_files(paths, cx);
                }
                Ok(Err(error)) => {
                    this.error = Some(format!("Could not open the file dialog: {error}").into());
                    cx.notify();
                }
                _ => {}
            })
            .ok();
        })
        .detach();
    }

    fn decorate(&mut self, cx: &mut Context<Self>) {
        let decorations: Vec<TextDecoration> = self
            .rich
            .runs()
            .into_iter()
            .map(|(range, style)| {
                TextDecoration::new(
                    range,
                    HighlightStyle {
                        font_weight: (style & BOLD != 0).then_some(FontWeight::BOLD),
                        font_style: (style & ITALIC != 0).then_some(FontStyle::Italic),
                        underline: (style & UNDERLINE != 0).then(|| UnderlineStyle {
                            thickness: px(1.),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                )
            })
            .collect();
        self.body
            .update(cx, |body, cx| body.set_decorations(decorations, cx));
    }

    pub fn format(&mut self, flag: u8, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.body.read(cx).selected_range();
        self.rich.toggle(&selection, flag);
        self.decorate(cx);
        self.body.update(cx, |body, cx| body.focus(window, cx));
        if !selection.is_empty() {
            self.changed(cx);
        }
        cx.notify();
    }

    pub fn toggle_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.body.read(cx).selected_range();
        let selection = self.rich.toggle_list(&selection);
        let text = self.rich.text().to_string();
        self.body.update(cx, |body, cx| {
            body.set_value(text, window, cx);
            body.set_selected_range(selection, cx);
            body.focus(window, cx);
        });
        self.decorate(cx);
        self.changed(cx);
    }

    fn recipient_row(
        &self,
        recipients: &Recipients,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme;
        let line = recipients.line;
        let label = match line {
            Line::To => "To",
            Line::Cc => "Cc",
            Line::Bcc => "Bcc",
        };
        let chips = recipients.chips.iter().enumerate().map(|(ix, address)| {
            div()
                .h(px(34.))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.))
                .pl(px(4.))
                .pr(px(6.))
                .rounded_full()
                .bg(t.tonal)
                .text_size(px(14.))
                .font_weight(MEDIUM)
                .child(avatar(address, 26.))
                .child(crate::format::name(address).to_string())
                .child(
                    button(
                        &t,
                        (label, ix),
                        format!("Remove {}", mail::display(address)),
                    )
                    .size(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .child(icon("line-x", 12., t.mut_))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let chips = &mut this.line(line).chips;
                        if ix < chips.len() {
                            chips.remove(ix);
                        }
                        this.changed(cx);
                    })),
                )
        });
        self.field_row(label)
            .relative()
            .flex_wrap()
            .py(px(8.))
            // Its keys are bound only while the list is there.
            .when(self.offered_for(line).is_some(), |d| {
                d.key_context("Suggesting")
                    .on_action(cx.listener(|this, _: &PreviousSuggestion, _, cx| {
                        this.step_suggestion(false, cx)
                    }))
                    .on_action(
                        cx.listener(|this, _: &NextSuggestion, _, cx| {
                            this.step_suggestion(true, cx)
                        }),
                    )
                    .on_action(cx.listener(|this, _: &TakeSuggestion, window, cx| {
                        this.take_current(window, cx)
                    }))
                    .on_action(cx.listener(move |this, _: &CloseSuggestions, _, cx| {
                        this.stop_suggesting(line, cx)
                    }))
            })
            .child(self.measure(line, cx))
            .children(chips)
            .child(
                div().flex_1().min_w(px(160.)).child(
                    Input::new(&recipients.input)
                        .appearance(false)
                        .aria_label(label),
                ),
            )
            .children(self.suggestion_list(line, recipients.place, window, cx))
    }

    fn field_row(&self, label: &'static str) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .min_h(px(52.))
            .px(px(18.))
            .child(
                div()
                    .w(px(56.))
                    .flex_none()
                    .text_size(px(13.))
                    .text_color(self.theme.mut_)
                    .child(label),
            )
    }

    fn sender_row(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let email = self
            .accounts
            .iter()
            .find(|a| a.id == self.account)
            .map(|a| a.settings.email.clone())
            .unwrap_or_default();
        let menu = self.from_open.then(|| {
            let choices = self.accounts.iter().map(|account| {
                let id = account.id;
                let text = format!("{} <{}>", account.settings.name, account.settings.email);
                button(&t, ("from", id as u64), text.clone())
                    .role(Role::MenuItem)
                    .h(px(38.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(px(12.))
                    .rounded(px(12.))
                    .hover(|s| s.bg(t.tonal))
                    .when(id == self.account, |d| d.bg(t.tonal))
                    .child(text)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.account = id;
                        this.from_open = false;
                        this.sender_changed(cx);
                        this.changed(cx);
                    }))
            });
            deferred(
                anchored().snap_to_window().child(
                    card(&t)
                        .id("from-menu")
                        .role(Role::Menu)
                        .occlude()
                        .p(px(6.))
                        .min_w(px(320.))
                        .flex()
                        .flex_col()
                        .shadow(t.lift())
                        .text_size(px(14.))
                        .text_color(t.ink)
                        .children(choices)
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.from_open = false;
                            cx.notify();
                        })),
                ),
            )
        });
        self.field_row("From").child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    button(&t, "from", format!("From {email}. Choose account"))
                        .aria_expanded(self.from_open)
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(px(10.))
                        .child(div().flex_1().min_w_0().truncate().child(email))
                        .child(icon("line-down", 18., t.mut_))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.from_open = !this.from_open;
                            cx.notify();
                        })),
                )
                .children(menu),
        )
    }

    fn attachment_rows(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        div()
            .id("compose-attachments")
            .flex_none()
            .max_h(px(150.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(
                self.attachments
                    .iter()
                    .enumerate()
                    .map(|(ix, (path, bytes))| {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(disc("options", t.pri, 40.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(14.))
                                            .font_weight(SEMIBOLD)
                                            .child(name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(t.mut_)
                                            .child(crate::format::size(*bytes)),
                                    ),
                            )
                            .child(
                                button(&t, ("detach", ix), format!("Remove {name}"))
                                    .size(px(36.))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(t.tonal)
                                    .child(icon("line-x", 16., t.mut_))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if ix < this.attachments.len() {
                                            this.attachments.remove(ix);
                                        }
                                        this.changed(cx);
                                    })),
                            )
                    }),
            )
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let selection = self.body.read(cx).selected_range();
        let letter = |id: &'static str, label: &'static str, text: &'static str, flag: u8| {
            let on = self.rich.has(&selection, flag);
            button(&t, id, label)
                .aria_toggled(on.into())
                .size(px(48.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .text_size(px(19.))
                .when(on, |d| d.bg(t.tonal))
                .map(|d| match flag {
                    BOLD => d.font_weight(FontWeight::BOLD),
                    ITALIC => d.italic().font_weight(MEDIUM),
                    _ => d.underline().font_weight(SEMIBOLD),
                })
                .child(text)
        };
        bar(&t)
            .h(px(60.))
            .p(px(6.))
            .gap(px(6.))
            .child(
                icon_button(&t, "attach", "Attach a file", "clip", 48., t.bg, t.ink)
                    .on_click(cx.listener(|this, _, window, cx| this.attach(window, cx))),
            )
            .child(
                letter("bold", "Bold", "B", BOLD)
                    .on_click(cx.listener(|this, _, w, cx| this.format(BOLD, w, cx))),
            )
            .child(
                letter("italic", "Italic", "I", ITALIC)
                    .on_click(cx.listener(|this, _, w, cx| this.format(ITALIC, w, cx))),
            )
            .child(
                letter("underline", "Underline", "U", UNDERLINE)
                    .on_click(cx.listener(|this, _, w, cx| this.format(UNDERLINE, w, cx))),
            )
            .child(
                icon_button(&t, "list", "Bulleted list", "line-list", 48., t.bar, t.ink)
                    .on_click(cx.listener(|this, _, w, cx| this.toggle_list(w, cx))),
            )
            .child(
                icon_button(&t, "discard", "Discard draft", "trash", 48., t.bar, t.err)
                    .on_click(cx.listener(|this, _, w, cx| this.discard(w, cx))),
            )
    }
}

impl Render for Compose {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let mac = self.layout == Layout::Mac;
        window.set_window_title(&format!("beMAIL: {}", title(self.kind)));
        let shortcut = if cfg!(target_os = "macos") {
            "⌘↩"
        } else {
            "Ctrl+Enter"
        };
        let header = div()
            .flex_none()
            .flex()
            .items_center()
            // Room for the traffic lights, and the same on the right keeps the title central.
            .pl(px(if mac && Layout::native() == Layout::Mac {
                76.
            } else {
                4.
            }))
            .child(
                div()
                    .flex_1()
                    .child(
                        div()
                            .text_size(px(18.))
                            .font_weight(SEMIBOLD)
                            .child(title(self.kind)),
                    )
                    .child(
                        div()
                            .h(px(16.))
                            .text_size(px(12.))
                            .text_color(t.mut_)
                            .child(self.status.clone()),
                    ),
            )
            .child(
                pill(&t, "compose-send", "Send", Some("send"), Kind::Primary)
                    .child(div().text_size(px(12.)).opacity(0.85).child(shortcut))
                    .on_click(cx.listener(|this, _, window, cx| this.send(window, cx))),
            );
        let line = || div().h(px(1.)).mx(px(18.)).bg(t.out);
        let mut fields = card(&t)
            .flex_none()
            .py(px(2.))
            .child(self.sender_row(cx))
            .child(line())
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(self.recipient_row(&self.to, window, cx).flex_1())
                    .when(!self.show_cc, |d| {
                        d.child(
                            button(&t, "show-cc", "Add Cc or Bcc")
                                .mr(px(16.))
                                .px(px(6.))
                                .rounded(px(8.))
                                .text_size(px(13.))
                                .font_weight(SEMIBOLD)
                                .text_color(t.pri)
                                .child("Cc Bcc")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.show_cc = true;
                                    this.cc
                                        .input
                                        .update(cx, |input, cx| input.focus(window, cx));
                                    cx.notify();
                                })),
                        )
                    }),
            );
        if self.show_cc {
            fields = fields
                .child(line())
                .child(self.recipient_row(&self.cc, window, cx))
                .child(line())
                .child(self.recipient_row(&self.bcc, window, cx));
        }
        let fields = fields.child(line()).child(
            self.field_row("Subject").child(
                div().flex_1().font_weight(SEMIBOLD).child(
                    Input::new(&self.subject)
                        .appearance(false)
                        .aria_label("Subject"),
                ),
            ),
        );

        let quote = self.quote.as_ref().map(|quote| {
            let preview: String = quote
                .text
                .split_whitespace()
                .take(30)
                .collect::<Vec<_>>()
                .join(" ");
            let header = quote
                .header
                .lines()
                .find(|l| !l.starts_with("---"))
                .unwrap_or_default()
                .to_string();
            div()
                .flex_none()
                .rounded(px(16.))
                .bg(t.tonal)
                .px(px(14.))
                .py(px(10.))
                .flex()
                .items_start()
                .gap(px(10.))
                .text_size(px(13.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().font_weight(SEMIBOLD).child(header))
                        .child(div().truncate().text_color(t.mut_).child(preview)),
                )
                .child(
                    button(&t, "drop-quote", "Remove the quoted message")
                        .size(px(24.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .child(icon("line-x", 14., t.mut_))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.quote = None;
                            this.changed(cx);
                        })),
                )
        });
        let writing = card(&t)
            .flex_1()
            .min_h_0()
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div().flex_1().min_h_0().text_size(px(16.)).child(
                    Textarea::new(&self.body)
                        .h_full()
                        .appearance(false)
                        .aria_label("Message"),
                ),
            )
            .children(quote)
            .when(!self.attachments.is_empty(), |d| {
                d.child(self.attachment_rows(cx))
            });

        div()
            .key_context("Compose")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Send, window, cx| this.send(window, cx)))
            .on_action(cx.listener(|this, _: &Bold, w, cx| this.format(BOLD, w, cx)))
            .on_action(cx.listener(|this, _: &Italic, w, cx| this.format(ITALIC, w, cx)))
            .on_action(cx.listener(|this, _: &Underline, w, cx| this.format(UNDERLINE, w, cx)))
            .on_action(cx.listener(|this, _: &BulletList, w, cx| this.toggle_list(w, cx)))
            .on_action(cx.listener(|this, _: &Attach, window, cx| this.attach(window, cx)))
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| this.close(window, cx)))
            .size_full()
            .flex()
            .flex_col()
            .gap(px(14.))
            .p(px(16.))
            .bg(t.bg)
            .text_color(t.ink)
            .text_size(px(15.))
            .font_family(crate::FONT)
            .child(header)
            .child(fields)
            .children(self.error.clone().map(|error| {
                div()
                    .id("compose-error")
                    .role(Role::Status)
                    .aria_label(error.clone())
                    .flex_none()
                    .px(px(6.))
                    .text_size(px(13.))
                    .text_color(t.err)
                    .child(error)
            }))
            .child(writing)
            .child(self.toolbar(cx))
    }
}
