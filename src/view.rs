use crate::{
    commit::{self, Progress},
    config::{Config, DEFAULT_PATTERN},
    release::{self, Release},
    window_options, Result,
};
use gpui::{
    actions, div, prelude::*, px, relative, Context, Entity, ExternalPaths, KeyBinding,
    PathPromptOptions, SharedString, Styled, Subscription, Window,
};
use gpui_component::{
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    ActiveTheme, Disableable, Root,
};
use std::path::{Path, PathBuf};

actions!(move_view, [CancelSettings]);

#[derive(Clone, Copy)]
enum Folder {
    Source,
    Target,
}

impl Folder {
    fn label(self) -> &'static str {
        match self {
            Self::Source => "Source folder",
            Self::Target => "Target folder",
        }
    }
}

enum MoveEvent {
    Progress(Progress),
    Done(Result<usize>),
}

pub struct MoveView {
    config: Config,
    pattern: Entity<InputState>,
    settings_open: bool,
    busy: bool,
    status: SharedString,
    error: bool,
    progress: Option<Progress>,
    release: Option<Release>,
    _pattern_subscription: Subscription,
}

impl MoveView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (config, status, error) = match Config::read() {
            Ok(config) => {
                let status = folder_status(&config).into();
                (config, status, false)
            }
            Err(err) => (
                Config::default(),
                format!("Could not load settings: {err}").into(),
                true,
            ),
        };
        let pattern = cx.new(|cx| InputState::new(window, cx));
        let subscription = cx.subscribe_in(&pattern, window, |this, _, event, window, cx| {
            if this.settings_open && matches!(event, InputEvent::PressEnter { .. }) {
                this.apply_settings(window, cx);
            }
        });

        cx.bind_keys([KeyBinding::new(
            "escape",
            CancelSettings,
            Some("MoveSettings"),
        )]);
        let update = cx.background_spawn(async { release::check() });
        cx.spawn(async move |view, cx| {
            if let Some(release) = update.await {
                let _ = view.update(cx, |this, cx| {
                    this.release = Some(release);
                    cx.notify();
                });
            }
        })
        .detach();

        Self {
            config,
            pattern,
            settings_open: false,
            busy: false,
            status,
            error,
            progress: None,
            release: None,
            _pattern_subscription: subscription,
        }
    }

    fn set_status(&mut self, status: impl Into<SharedString>, error: bool) {
        self.status = status.into();
        self.error = error;
    }

    fn save_config(&mut self) {
        if let Err(err) = self.config.save() {
            self.set_status(format!("Could not save settings: {err}"), true);
        }
    }

    fn set_folder(&mut self, folder: Folder, path: PathBuf, cx: &mut Context<Self>) {
        if !path.is_dir() {
            self.set_status("Choose a folder.", true);
        } else {
            match folder {
                Folder::Source => self.config.source = path,
                Folder::Target => self.config.target = path,
            }
            self.progress = None;
            self.set_status(folder_status(&self.config), false);
            self.save_config();
        }
        cx.notify();
    }

    fn pick_folder(&mut self, folder: Folder, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        cx.notify();
        let result = cx.prompt_for_paths(PathPromptOptions {
            directories: true,
            files: false,
            multiple: false,
            prompt: Some(folder.label().into()),
        });
        cx.spawn(async move |view, cx| {
            let result = result.await;
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            this.set_folder(folder, path, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(err)) => {
                        this.set_status(format!("Could not open folder picker: {err}"), true)
                    }
                    Err(_) => this.set_status("Could not open folder picker.", true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_move(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let source = self.config.source.clone();
        let target = self.config.target.clone();
        let pattern = self.config.pattern.clone();
        let (send, receive) = async_channel::bounded(1);

        self.busy = true;
        self.progress = None;
        self.set_status("Moving…", false);
        cx.notify();

        cx.background_spawn(async move {
            let result = commit::commit(&source, &target, &pattern, |progress| {
                let _ = send.force_send(MoveEvent::Progress(progress));
            });
            let _ = send.send(MoveEvent::Done(result)).await;
        })
        .detach();
        cx.spawn(async move |view, cx| {
            while let Ok(event) = receive.recv().await {
                let done = matches!(event, MoveEvent::Done(_));
                let updated = view.update(cx, |this, cx| {
                    match event {
                        MoveEvent::Progress(progress) => {
                            this.set_status(
                                format!("Moving… {} / {}", progress.complete, progress.total),
                                false,
                            );
                            this.progress = Some(progress);
                        }
                        MoveEvent::Done(result) => {
                            this.busy = false;
                            match result {
                                Ok(moved) => {
                                    this.set_status(format!("Done! ({moved} files moved)"), false)
                                }
                                Err(err) => this.set_status(format!("Error: {err}"), true),
                            }
                        }
                    }
                    cx.notify();
                });
                if done || updated.is_err() {
                    return;
                }
            }
            let _ = view.update(cx, |this, cx| {
                this.busy = false;
                this.set_status("The move stopped before completion.", true);
                cx.notify();
            });
        })
        .detach();
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = true;
        self.pattern.update(cx, |input, cx| {
            input.set_value(self.config.pattern.clone(), window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn apply_settings(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let value = self.pattern.read(cx).value();
        self.config.pattern = if value.is_empty() {
            DEFAULT_PATTERN.into()
        } else {
            value.to_string()
        };
        self.save_config();
        self.settings_open = false;
        cx.notify();
    }

    fn close_settings(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = false;
        cx.notify();
    }

    fn render_folder(&self, folder: Folder, path: &Path, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let busy = self.busy;
        let selected = !path.as_os_str().is_empty();
        let path: SharedString = if selected {
            path.display().to_string().into()
        } else {
            "Choose or drop a folder".into()
        };

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .when(!busy, |card| {
                card.drag_over::<ExternalPaths>(|style, _, _, cx| {
                    style.bg(cx.theme().accent).border_color(cx.theme().ring)
                })
                .on_drop(cx.listener(
                    move |this, paths: &ExternalPaths, _, cx| {
                        if !this.busy {
                            if let Some(path) = paths.paths().first() {
                                this.set_folder(folder, path.clone(), cx);
                            }
                        }
                    },
                ))
            })
            .child(
                Button::new(folder.label())
                    .ghost()
                    .size_full()
                    .min_w_0()
                    .disabled(busy)
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .px_2()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(folder.label()),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(path),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.pick_folder(folder, cx))),
            )
    }

    fn render_main(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let can_move = !self.busy && folders_selected(&self.config);

        div()
            .size_full()
            .flex()
            .flex_col()
            .p_4()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(self.render_folder(Folder::Source, &self.config.source, cx))
                    .child(
                        div()
                            .text_lg()
                            .text_color(theme.muted_foreground)
                            .child("→"),
                    )
                    .child(self.render_folder(Folder::Target, &self.config.target, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .text_color(if self.error {
                                theme.danger
                            } else {
                                theme.muted_foreground
                            })
                            .child(self.status.clone()),
                    )
                    .child(
                        Button::new("settings")
                            .label("Settings")
                            .disabled(self.busy)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_settings(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("move")
                            .primary()
                            .label("Move")
                            .disabled(!can_move)
                            .on_click(cx.listener(|this, _, _, cx| this.start_move(cx))),
                    ),
            )
            .when_some(self.progress.as_ref(), |page, progress| {
                page.child(
                    div()
                        .h(px(4.))
                        .w_full()
                        .rounded_full()
                        .overflow_hidden()
                        .bg(theme.secondary)
                        .child(
                            div()
                                .h_full()
                                .bg(theme.primary)
                                .w(relative(progress.complete as f32 / progress.total as f32)),
                        ),
                )
            })
            .when_some(self.release.as_ref(), |page, release| {
                let url = release.html_url.clone();
                page.child(
                    Button::new("release")
                        .link()
                        .label(format!("New version available: {}", release.tag_name))
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                )
            })
    }

    fn render_settings(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .id("settings-page")
            .key_context("MoveSettings")
            .on_action(
                cx.listener(|this, _: &CancelSettings, window, cx| this.close_settings(window, cx)),
            )
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .child(
                div()
                    .text_lg()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child("Settings"),
            )
            .child(div().text_sm().child("Destination pattern"))
            .child(Input::new(&self.pattern))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("Placeholders: {CREATED_YYYY}, {CREATED_MM}, {CREATED_DD}, {FILE_NAME}"),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(Button::new("cancel").label("Cancel").on_click(
                        cx.listener(|this, _, window, cx| this.close_settings(window, cx)),
                    ))
                    .child(Button::new("save").primary().label("Save").on_click(
                        cx.listener(|this, _, window, cx| this.apply_settings(window, cx)),
                    )),
            )
            .child(
                div()
                    .border_t_1()
                    .border_color(theme.border)
                    .pt_2()
                    .text_sm()
                    .child(format!("move {} by ssssota", env!("CARGO_PKG_VERSION"))),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("repository")
                            .label("Repository")
                            .on_click(|_, _, cx| cx.open_url(release::REPOSITORY)),
                    )
                    .child(
                        Button::new("licenses")
                            .label("Licenses")
                            .on_click(cx.listener(|this, _, window, cx| {
                                let options =
                                    window_options("Third-party licenses", 640., 480., cx);
                                if let Err(err) = cx.open_window(options, |window, cx| {
                                    let view = cx.new(|_| Licenses);
                                    cx.new(|cx| Root::new(view, window, cx))
                                }) {
                                    this.set_status(
                                        format!("Could not open licenses: {err}"),
                                        true,
                                    );
                                    this.close_settings(window, cx);
                                }
                            })),
                    ),
            )
    }
}

impl Render for MoveView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().map(|container| {
            if self.settings_open {
                container.child(self.render_settings(cx))
            } else {
                container.child(self.render_main(cx))
            }
        })
    }
}

fn folders_selected(config: &Config) -> bool {
    !config.source.as_os_str().is_empty() && !config.target.as_os_str().is_empty()
}

fn folder_status(config: &Config) -> &'static str {
    if folders_selected(config) {
        "Ready to move."
    } else {
        "Select source and target folders."
    }
}

struct Licenses;

impl Render for Licenses {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        const NOTICE: &str = include_str!(concat!(env!("OUT_DIR"), "/licenses.txt"));
        let text = if NOTICE.is_empty() {
            "Run cargo about generate -o assets/licenses.txt about.hbs and rebuild to include third-party licenses."
        } else {
            NOTICE
        };

        div()
            .id("license-text")
            .size_full()
            .overflow_y_scroll()
            .p_4()
            .text_sm()
            .children(
                text.split("\n\n")
                    .map(|paragraph| div().pb_3().child(paragraph)),
            )
    }
}
