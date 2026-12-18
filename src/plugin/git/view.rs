use super::{Entry, Failure, MAX_PATCH, Review, Snapshot, stage};
use crate::plugin::protocol::{CommandAction, GitList};
use crate::{
    i18n::{I18n, Message},
    theme::AppTheme,
    ui::{
        button::{ButtonVariant, button},
        list::{ellipsis_text, list_row},
        shell::{divider, page_root, vertical_divider},
    },
};
use gpui_kit::{
    component::input::{Input, InputEvent, InputState, Textarea, TextareaState},
    prelude::*,
    *,
};
use std::{path::PathBuf, rc::Rc};

pub struct Workspace {
    window: AnyWindowHandle,
    root: PathBuf,
    i18n: I18n,
    snapshot: Snapshot,
    history: bool,
    more: bool,
    loaded: bool,
    search: Entity<InputState>,
    message: Entity<TextareaState>,
    _subscription: Subscription,
    selected: usize,
    scroll: UniformListScrollHandle,
    patch: String,
    preview: Option<Task<()>>,
    busy: bool,
    notice: String,
    review: Option<Review>,
    _keys: Subscription,
    discard_prompt: bool,
    browser: Option<super::browser::Browser>,
    list_task: Option<Task<()>>,
    list_input: Entity<InputState>,
    list_scroll: ScrollHandle,
    list_index: usize,
    _list_subscription: Subscription,
}

enum Operation {
    Refresh,
    Stage(Entry),
    Review(String),
    Commit(Review),
}

impl Workspace {
    pub fn new(
        root: PathBuf,
        list: Option<GitList>,
        i18n: I18n,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.text(Message::GitFilter)));
        let message = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(i18n.text(Message::GitNeedMessage))
                .auto_grow(2, 4)
        });
        let subscription = cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.select(0, cx);
            }
        });
        let list_input = cx.new(|cx| InputState::new(window, cx));
        let list_subscription = cx.subscribe(&list_input, |page, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                page.list_index = 0;
                page.list_scroll.scroll_to_item(0);
                if let Some(browser) = &mut page.browser {
                    browser.copied = false;
                }
                cx.notify();
            }
        });
        let handle = window.window_handle();
        let view = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != handle {
                return;
            }
            if view
                .update(cx, |page, cx| page.key(&event.keystroke, window, cx))
                .unwrap_or(false)
            {
                cx.stop_propagation();
            }
        });
        let view = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            view.update(cx, |page, cx| page.allow_close(cx))
                .unwrap_or(true)
        });
        let mut this = Self {
            window: window.window_handle(),
            root,
            i18n,
            search,
            message,
            _subscription: subscription,
            snapshot: Snapshot::default(),
            history: false,
            more: false,
            loaded: false,
            selected: 0,
            scroll: UniformListScrollHandle::new(),
            patch: String::new(),
            preview: None,
            busy: false,
            notice: String::new(),
            review: None,
            _keys: keys,
            discard_prompt: false,
            browser: None,
            list_task: None,
            list_input,
            list_scroll: ScrollHandle::new(),
            list_index: 0,
            _list_subscription: list_subscription,
        };
        if let Some(list) = list {
            this.browse(list, window, cx);
        } else {
            this.focus(window, cx);
        }
        this.perform(Operation::Refresh, cx);
        this
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.search.focus_handle(cx), cx);
    }
    pub fn browse(&mut self, list: GitList, window: &mut Window, cx: &mut Context<Self>) {
        if self.review.is_some() || self.discard_prompt || self.busy {
            return;
        }
        self.browser = Some(super::browser::Browser {
            list,
            items: Err(Message::GitLoading),
            copied: false,
        });
        self.list_index = 0;
        self.list_scroll.scroll_to_item(0);
        self.list_input.update(cx, |input, cx| {
            input.set_placeholder(self.i18n.git_list(list), window, cx);
            input.set_value("", window, cx);
        });
        window.focus(&self.list_input.focus_handle(cx), cx);
        let root = self.root.clone();
        let task = cx
            .background_executor()
            .spawn(async move { super::browser::load(&root, list) });
        self.list_task = Some(cx.spawn(async move |this, cx| {
            let items = task.await;
            let _ = this.update(cx, |page, cx| {
                if let Some(browser) = &mut page.browser
                    && browser.list == list
                {
                    browser.items = items;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn leave_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.browser = None;
        self.list_task = None;
        self.focus(window, cx);
        cx.notify();
    }

    fn run_list_action(
        &mut self,
        action: CommandAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            CommandAction::CopyText(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                if let Some(browser) = &mut self.browser {
                    browser.copied = true;
                }
            }
            CommandAction::RevealPath(path) => {
                if let Err(error) = crate::platform::reveal_in_file_manager(&path) {
                    self.notice = self.i18n.open_error(&error);
                    self.leave_list(window, cx);
                }
            }
            CommandAction::Project(path) => {
                if path.canonicalize().ok() == self.root.canonicalize().ok() {
                    self.leave_list(window, cx);
                } else if let Err(error) = super::open(path, None, self.i18n.clone(), window, cx) {
                    self.notice = self.i18n.open_error(&error);
                    self.leave_list(window, cx);
                }
            }
            _ => return,
        }
        cx.notify();
    }
    fn allow_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.busy {
            return false;
        }
        if self.message.read(cx).value().trim().is_empty() && self.review.is_none() {
            return true;
        }
        self.discard_prompt = true;
        cx.notify();
        false
    }

    pub fn key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.discard_prompt {
            if key.key == "escape" {
                self.discard_prompt = false;
                cx.notify();
            }
            return true;
        }
        if key.key == "w" && (key.modifiers.platform || key.modifiers.control) {
            if self.allow_close(cx) {
                window.remove_window();
            }
            return true;
        }
        if let Some(browser) = &mut self.browser {
            if key.key == "escape" {
                self.leave_list(window, cx);
                return true;
            }
            if key.key == "r" && (key.modifiers.platform || key.modifiers.control) {
                let list = browser.list;
                self.browse(list, window, cx);
                return true;
            }
            let rows = browser.rows(&self.list_input.read(cx).value().trim().to_lowercase());
            match key.key.as_str() {
                "up" | "down" => {
                    browser.copied = false;
                    self.list_index = self
                        .list_index
                        .saturating_add_signed(if key.key == "up" { -1 } else { 1 })
                        .min(rows.len().saturating_sub(1));
                    self.list_scroll.scroll_to_item(self.list_index);
                    cx.notify();
                }
                "enter" => {
                    if let Some(row) = rows.into_iter().nth(self.list_index) {
                        self.run_list_action(row.action, window, cx);
                    }
                }
                _ => return false,
            }
            return true;
        }
        if key.key == "escape" {
            if self.busy {
                return true;
            }
            if self.review.take().is_some() {
                window.focus(&self.message.focus_handle(cx), cx);
                cx.notify();
                return true;
            }
            if self.search.focus_handle(cx).is_focused(window) {
                self.search
                    .update(cx, |input, cx| input.set_value("", window, cx));
            } else {
                self.focus(window, cx);
            }
            return true;
        }
        if self.review.is_some() {
            return true;
        }
        if (key.modifiers.platform || key.modifiers.control) && key.key == "r" {
            self.perform(Operation::Refresh, cx);
            return true;
        }
        if (key.modifiers.platform || key.modifiers.control)
            && key.key == "enter"
            && !self.history
            && !self.snapshot.blocked
        {
            let message = self.message.read(cx).value().to_string();
            self.perform(Operation::Review(message), cx);
            return true;
        }
        if self.search.focus_handle(cx).is_focused(window)
            && matches!(key.key.as_str(), "up" | "down")
        {
            let next = self
                .selected
                .saturating_add_signed(if key.key == "up" { -1 } else { 1 });
            self.select(next, cx);
            return true;
        }
        false
    }

    fn filtered(&self, cx: &App) -> Vec<&Entry> {
        let q = self.search.read(cx).value().trim().to_lowercase();
        let entries = if self.history {
            &self.snapshot.commits
        } else {
            &self.snapshot.files
        };
        entries
            .iter()
            .filter(|entry| {
                q.is_empty()
                    || match entry {
                        Entry::File { name, .. } => name.to_lowercase().contains(&q),
                        Entry::Commit {
                            hash,
                            title,
                            detail,
                        } => {
                            hash.contains(&q)
                                || title.to_lowercase().contains(&q)
                                || detail.to_lowercase().contains(&q)
                        }
                    }
            })
            .collect()
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        let rows = self.filtered(cx);
        let index = index.min(rows.len().saturating_sub(1));
        let item = rows.get(index).copied().cloned();
        self.selected = index;
        self.preview = None;
        self.patch.clear();
        cx.notify();
        let Some(item) = item else { return };
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        let root = self.root.clone();
        let executor = cx.background_executor().clone();
        self.patch = self.i18n.text(Message::GitLoading).into();
        self.preview = Some(cx.spawn(async move |this, cx| {
            executor.timer(std::time::Duration::from_millis(90)).await;
            let patch = executor.spawn(async move { item.preview(&root) }).await;
            let _ = this.update(cx, |page, cx| {
                page.patch = patch.unwrap_or_else(|error| error.display(&page.i18n));
                cx.notify();
            });
        }));
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(Entry::Commit { hash, .. }) = self.snapshot.commits.first() else {
            return;
        };
        let hash = hash.clone();
        let root = self.root.clone();
        let offset = self.snapshot.commits.len();
        self.busy = true;
        self.notice = self.i18n.text(Message::GitLoading).into();
        let task = cx
            .background_executor()
            .spawn(async move { Snapshot::older(&root, &hash, offset) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |page, cx| {
                page.busy = false;
                match result {
                    Ok(entries) => {
                        page.more = entries.len() == 50;
                        page.snapshot.commits.extend(entries);
                        page.notice.clear();
                        page.select(page.selected, cx);
                    }
                    Err(e) => page.notice = e.display(&page.i18n),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn perform(&mut self, op: Operation, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.notice = self.i18n.text(Message::GitLoading).into();
        let root = self.root.clone();
        let task = cx.background_executor().spawn(async move {
            let mut committed = None;
            match op {
                Operation::Refresh => {}
                Operation::Stage(file) => stage(&root, &file)?,
                Operation::Review(message) => {
                    return Review::prepare(&root, &message)
                        .map(|review| (None, Some(review), None));
                }
                Operation::Commit(review) => committed = Some(review.commit(&root)?),
            }
            Ok::<_, Failure>((Some(Snapshot::read(&root)), None, committed))
        });
        let window = self.window;
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = window.update(cx, |_, window, cx| {
                this.update(cx, |page, cx| {
                    page.busy = false;
                    page.notice.clear();
                    match result {
                        Err(error) => page.notice = error.display(&page.i18n),
                        Ok((snapshot, review, hash)) => {
                            page.review = review;
                            if let Some(hash) = hash {
                                page.notice =
                                    format!("{} · {hash}", page.i18n.text(Message::GitCommitted));
                                page.history = true;
                                page.message
                                    .update(cx, |input, cx| input.set_value("", window, cx));
                                page.search
                                    .update(cx, |input, cx| input.set_value("", window, cx));
                                page.focus(window, cx);
                                page.selected = 0;
                            }
                            if let Some(snapshot) = snapshot {
                                match snapshot {
                                    Ok(state) => {
                                        page.loaded = true;
                                        page.more = state.commits.len() == 50;
                                        page.snapshot = state;
                                        page.select(page.selected, cx);
                                    }
                                    Err(error) => {
                                        page.loaded = false;
                                        page.more = false;
                                        page.notice.push_str(&error.display(&page.i18n));
                                        page.snapshot = Snapshot::default();
                                        page.select(0, cx);
                                    }
                                }
                            }
                        }
                    }
                    cx.notify();
                })
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use ButtonVariant::*;
        use Message::*;
        let theme = AppTheme::resolve(cx);
        let sp = theme.semantic.spacing;
        let colors = theme.semantic.colors;
        let fonts = &theme.semantic.typography;
        let label = |id| self.i18n.text(id);
        let row = || {
            div()
                .flex()
                .items_center()
                .gap(sp.sm)
                .px(sp.md)
                .py(sp.sm)
                .flex_shrink_0()
        };
        let owner = cx.entity();
        let mut page = page_root(&theme).text_size(fonts.sm.size);
        #[cfg(target_os = "windows")]
        {
            page = page.child(gpui_kit::component::TitleBar::new());
        }
        if self.discard_prompt {
            let keep = owner.clone();
            return page
                .justify_center()
                .items_center()
                .gap(sp.md)
                .child(label(GitDiscardPrompt))
                .child(
                    row()
                        .child(button(
                            "git-keep",
                            label(GitCancel),
                            None,
                            Primary,
                            false,
                            &theme,
                            move |_, cx| {
                                keep.update(cx, |page, cx| {
                                    page.discard_prompt = false;
                                    cx.notify();
                                })
                            },
                        ))
                        .child(button(
                            "git-discard",
                            label(GitDiscard),
                            None,
                            DangerGhost,
                            false,
                            &theme,
                            move |window, _| window.remove_window(),
                        )),
                )
                .into_any_element();
        }
        if let Some(review) = &self.review {
            let cancel = owner.clone();
            let confirm = owner.clone();
            return page
                .child(
                    row()
                        .child(label(GitConfirmTitle))
                        .child(review.branch.clone()),
                )
                .child(divider(&theme))
                .child(
                    div()
                        .id("review-files")
                        .flex_1()
                        .min_h_0()
                        .overflow_scroll()
                        .p(sp.md)
                        .child(self.root.display().to_string())
                        .child(
                            div()
                                .py(sp.md)
                                .font_weight(FontWeight::MEDIUM)
                                .child(review.message.clone()),
                        )
                        .child(label(GitAllStaged))
                        .child(
                            div()
                                .py(sp.sm)
                                .font_family(fonts.mono.clone())
                                .child(review.summary.clone()),
                        )
                        .child(divider(&theme))
                        .child(patch_lines(div(), &review.patch, &theme, &self.i18n)),
                )
                .child(
                    row()
                        .justify_end()
                        .child(button(
                            "cancel-review",
                            label(GitCancel),
                            None,
                            Secondary,
                            false,
                            &theme,
                            move |window, cx| {
                                cancel.update(cx, |page, cx| {
                                    page.review = None;
                                    window.focus(&page.message.focus_handle(cx), cx);
                                    cx.notify();
                                })
                            },
                        ))
                        .child(button(
                            "confirm-review",
                            label(GitConfirm),
                            None,
                            Primary,
                            false,
                            &theme,
                            move |_, cx| {
                                confirm.update(cx, |page, cx| {
                                    if let Some(review) = page.review.take() {
                                        page.perform(Operation::Commit(review), cx);
                                    }
                                })
                            },
                        )),
                )
                .into_any_element();
        }
        if let Some(browser) = &self.browser {
            let target = owner.clone();
            let back = owner.clone();
            let rows = browser.rows(&self.list_input.read(cx).value().trim().to_lowercase());
            let activate: crate::plugin::launcher::view::ActivateHandler =
                Rc::new(move |action, window, cx| {
                    target.update(cx, |page, cx| page.run_list_action(action, window, cx))
                });
            let list = crate::plugin::launcher::view::action_menu(
                &self.list_input,
                &self.list_scroll,
                rows,
                self.list_index,
                Some(browser),
                &self.i18n,
                &theme,
                activate,
            );
            return page
                .child(
                    row()
                        .child(button(
                            "git-list-back",
                            label(GitWorkspace),
                            None,
                            Secondary,
                            false,
                            &theme,
                            move |window, cx| {
                                back.update(cx, |page, cx| page.leave_list(window, cx))
                            },
                        ))
                        .child(self.i18n.git_list(browser.list)),
                )
                .child(div().flex().flex_1().min_h_0().flex_col().child(list))
                .into_any_element();
        }
        let header = row().child(div().flex_1().min_w_0().child(ellipsis_text(format!(
            "{}   ⎇ {}",
            self.root.file_name().unwrap_or_default().to_string_lossy(),
            self.snapshot.branch
        ))));
        let header = [(false, GitFiles), (true, GitHistory)].into_iter().fold(
            header,
            |header, (history, key)| {
                let owner = owner.clone();
                header.child(button(
                    format!("git-tab-{history}"),
                    label(key),
                    None,
                    if history == self.history {
                        Active
                    } else {
                        Ghost
                    },
                    self.busy,
                    &theme,
                    move |window, cx| {
                        owner.update(cx, |page, cx| {
                            page.history = history;
                            page.search
                                .update(cx, |input, cx| input.set_value("", window, cx));
                            page.focus(window, cx);
                            page.select(0, cx);
                        })
                    },
                ))
            },
        );
        let header = [GitList::Branches, GitList::Worktrees, GitList::Stashes]
            .into_iter()
            .fold(header, |header, list| {
                let target = owner.clone();
                header.child(button(
                    format!("git-{list:?}"),
                    self.i18n.git_list_short(list),
                    None,
                    Ghost,
                    self.busy,
                    &theme,
                    move |window, cx| target.update(cx, |page, cx| page.browse(list, window, cx)),
                ))
            });
        let refresh = owner.clone();
        page = page
            .child(header.child(button(
                "git-refresh",
                label(GitRefresh),
                None,
                Secondary,
                self.busy,
                &theme,
                move |_, cx| refresh.update(cx, |page, cx| page.perform(Operation::Refresh, cx)),
            )))
            .child(divider(&theme));
        let items = self.filtered(cx);
        let selected = self.selected;
        let active = items.get(selected).copied().cloned();
        let count = items.len();
        let titles = items
            .into_iter()
            .map(|item| match item {
                Entry::File {
                    name,
                    staged,
                    status,
                } => (
                    name.clone(),
                    format!(
                        "{status} · {}",
                        label(if *staged { GitStaged } else { GitUnstaged })
                    ),
                ),
                Entry::Commit { title, detail, .. } => (title.clone(), detail.clone()),
            })
            .collect::<Vec<_>>();
        let list_owner = owner.clone();
        let list = uniform_list("git-entries", count, move |range, _, cx| {
            let theme = AppTheme::resolve(cx);
            range
                .map(|i| {
                    let target = list_owner.clone();
                    list_row(format!("git-item-{i}"), i == selected, &theme)
                        .on_click(move |_, _, cx| target.update(cx, |page, cx| page.select(i, cx)))
                        .child(
                            div()
                                .flex_col()
                                .flex()
                                .min_w_0()
                                .flex_1()
                                .child(ellipsis_text(titles[i].0.clone()))
                                .child(
                                    div()
                                        .text_size(theme.semantic.typography.xs.size)
                                        .child(ellipsis_text(titles[i].1.clone())),
                                ),
                        )
                })
                .collect::<Vec<_>>()
        })
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0();
        let left = div()
            .w(relative(0.37))
            .flex()
            .flex_col()
            .min_h_0()
            .child(div().p(sp.sm).child(Input::new(&self.search).w_full()))
            .child(list)
            .when(self.history && self.more, |pane| {
                let target = owner.clone();
                pane.child(button(
                    "git-older",
                    label(GitOlder),
                    None,
                    Ghost,
                    self.busy,
                    &theme,
                    move |_, cx| target.update(cx, |page, cx| page.load_more(cx)),
                ))
            });
        let mut right = div().flex_1().min_w_0().flex().flex_col();
        if let Some(entry) = active {
            let mut bar = row().justify_between();
            match entry {
                Entry::File {
                    ref name, staged, ..
                } => {
                    let handler = owner.clone();
                    bar = bar
                        .child(div().flex_1().min_w_0().child(ellipsis_text(name.clone())))
                        .child(button(
                            "git-stage",
                            label(if staged { GitUnstage } else { GitStage }),
                            None,
                            Secondary,
                            self.busy || self.snapshot.blocked,
                            &theme,
                            move |_, cx| {
                                handler.update(cx, |page, cx| {
                                    page.perform(Operation::Stage(entry.clone()), cx)
                                })
                            },
                        ));
                }
                Entry::Commit { hash, .. } => {
                    let handler = owner.clone();
                    bar = bar
                        .child(ellipsis_text(hash.chars().take(12).collect::<String>()))
                        .child(button(
                            "copy-commit",
                            label(GitCopyHash),
                            None,
                            Secondary,
                            false,
                            &theme,
                            move |_, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(hash.clone()));
                                handler.update(cx, |page, cx| {
                                    page.notice = page.i18n.text(ClipboardCopied).into();
                                    cx.notify();
                                });
                            },
                        ));
                }
            }
            right = right.child(bar).child(divider(&theme));
        }
        let mut patch = div()
            .id(format!("patch-{}-{selected}", self.history))
            .flex_1()
            .min_h_0()
            .overflow_scroll()
            .p(sp.sm)
            .font_family(fonts.mono.clone())
            .text_size(fonts.xs.size)
            .line_height(fonts.sm.line_height);
        if count == 0 {
            patch = patch.child(label(if self.busy {
                GitLoading
            } else if !self.loaded {
                GitFailed
            } else if !self.search.read(cx).value().is_empty() {
                EmptyResults
            } else if self.history {
                GitEmpty
            } else {
                GitClean
            }));
        }
        patch = patch.child(patch_lines(div(), &self.patch, &theme, &self.i18n));
        page = page
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(left)
                    .child(vertical_divider(&theme))
                    .child(right.child(patch)),
            )
            .child(divider(&theme));
        if !self.history {
            let review = owner.clone();
            let staged = self.snapshot.staged();
            page = page.child(
                row()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Textarea::new(&self.message).disabled(self.busy).w_full()),
                    )
                    .child(button(
                        "git-review",
                        format!("{} ({staged})", label(GitReview)),
                        None,
                        Primary,
                        self.busy || self.snapshot.blocked || staged == 0,
                        &theme,
                        move |_, cx| {
                            review.update(cx, |page, cx| {
                                let message = page.message.read(cx).value().to_string();
                                page.perform(Operation::Review(message), cx);
                            })
                        },
                    )),
            );
        }
        let status = if !self.notice.is_empty() {
            self.notice.clone()
        } else if self.snapshot.blocked {
            label(GitBlocked).into()
        } else {
            self.root.display().to_string()
        };
        page.child(
            row()
                .text_size(fonts.xs.size)
                .text_color(colors.muted_foreground)
                .child(ellipsis_text(status)),
        )
        .into_any_element()
    }
}

fn patch_lines(mut body: Div, patch: &str, theme: &AppTheme, i18n: &I18n) -> Div {
    let colors = theme.semantic.colors;
    let fonts = &theme.semantic.typography;
    body = body
        .font_family(fonts.mono.clone())
        .text_size(fonts.xs.size)
        .line_height(fonts.sm.line_height);
    if patch.len() > MAX_PATCH || patch.lines().nth(1500).is_some() {
        body = body.child(
            div()
                .text_color(colors.destructive)
                .child(i18n.text(Message::GitTruncated)),
        );
    }
    for line in patch.lines().take(1500) {
        let tone = match line.as_bytes().first() {
            Some(b'+') => theme.materials.status_ok,
            Some(b'-') => colors.destructive,
            Some(b'@') => colors.accent,
            _ => colors.foreground,
        };
        body = body.child(
            div()
                .whitespace_nowrap()
                .text_color(tone)
                .child(if line.is_empty() {
                    " ".into()
                } else {
                    line.to_owned()
                }),
        );
    }
    body
}
