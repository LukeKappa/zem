pub mod activity_rail;
pub mod command_palette;
pub mod compose;
pub mod email_list;
pub mod email_viewer;
pub mod rich_body;
pub mod settings;
pub mod sidebar;
pub mod status_bar;
pub mod theme;
pub mod title_bar;
pub mod workspace;

use gpui::prelude::*;
use gpui::*;

use crate::backend::BackendService;
use crate::config::Config;

use activity_rail::ActivityRail;
use command_palette::{CommandPalette, execute_palette_action, filtered_commands};
use compose::ComposeModal;
use email_list::EmailList;
use email_viewer::EmailViewer;
use settings::SettingsView;
use sidebar::Sidebar;
use status_bar::StatusBar;
use title_bar::TitleBar;
use workspace::{ActiveInput, ActiveRoute, Workspace};

#[inline(always)]
pub fn h_flex() -> Div {
    div().flex().flex_row()
}

#[inline(always)]
pub fn v_flex() -> Div {
    div().flex().flex_col()
}

/// Root GPUI view implementing the FluxDown-inspired desktop shell for Zem.
pub struct ZemApp {
    focus_handle: FocusHandle,
    workspace: Entity<Workspace>,
    title_bar: Entity<TitleBar>,
    activity_rail: Entity<ActivityRail>,
    sidebar: Entity<Sidebar>,
    email_list: Entity<EmailList>,
    email_viewer: Entity<EmailViewer>,
    settings_view: Entity<SettingsView>,
    status_bar: Entity<StatusBar>,
    compose_modal: Entity<ComposeModal>,
    command_palette: Entity<CommandPalette>,
}

impl ZemApp {
    pub fn new(config: Config, service: BackendService, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let event_rx = service.event_rx.clone();
        let workspace = cx.new(|_| Workspace::new(config, &service));

        // Continuously bridge BackendService events into GPUI Workspace state.
        let ws_for_events = workspace.clone();
        cx.spawn(async move |_, cx| {
            while let Ok(event) = event_rx.recv_async().await {
                let res = ws_for_events.update(cx, |ws, cx| {
                    ws.apply_backend_event(event, cx);
                });
                if res.is_err() {
                    break;
                }
            }
        })
        .detach();

        let title_bar = cx.new(|cx| TitleBar::new(workspace.clone(), cx));
        let activity_rail = cx.new(|cx| ActivityRail::new(workspace.clone(), cx));
        let sidebar = cx.new(|cx| Sidebar::new(workspace.clone(), cx));
        let email_list = cx.new(|cx| EmailList::new(workspace.clone(), cx));
        let email_viewer = cx.new(|cx| EmailViewer::new(workspace.clone(), cx));
        let settings_view = cx.new(|cx| SettingsView::new(workspace.clone(), cx));
        let status_bar = cx.new(|cx| StatusBar::new(workspace.clone(), cx));
        let compose_modal = cx.new(|cx| ComposeModal::new(workspace.clone(), cx));
        let command_palette = cx.new(|cx| CommandPalette::new(workspace.clone(), cx));

        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();

        Self {
            focus_handle,
            workspace,
            title_bar,
            activity_rail,
            sidebar,
            email_list,
            email_viewer,
            settings_view,
            status_bar,
            compose_modal,
            command_palette,
        }
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let cmd_or_ctrl = ks.modifiers.control || ks.modifiers.platform;
        let key = ks.key.as_str();

        // Global keyboard shortcuts
        if cmd_or_ctrl {
            match key {
                "k" => {
                    self.workspace
                        .update(cx, |ws, cx| ws.toggle_command_palette(cx));
                    return;
                }
                "n" => {
                    self.workspace.update(cx, |ws, cx| ws.open_compose(cx));
                    return;
                }
                "b" => {
                    self.workspace.update(cx, |ws, cx| ws.toggle_sidebar(cx));
                    return;
                }
                "f" => {
                    self.workspace.update(cx, |ws, cx| {
                        ws.active_input = ActiveInput::Search;
                        if ws.active_route == ActiveRoute::Settings {
                            ws.active_route = ActiveRoute::Mail;
                        }
                        cx.notify();
                    });
                    return;
                }
                "r" => {
                    self.workspace.update(cx, |ws, cx| ws.force_sync(cx));
                    return;
                }
                "," => {
                    self.workspace.update(cx, |ws, cx| {
                        let next = if ws.active_route == ActiveRoute::Settings {
                            ActiveRoute::Mail
                        } else {
                            ActiveRoute::Settings
                        };
                        ws.set_route(next, cx);
                    });
                    return;
                }
                _ => {}
            }
        }

        // Escape closes overlays or blurs search
        if key == "escape" {
            self.workspace.update(cx, |ws, cx| {
                if ws.command_palette_open {
                    ws.toggle_command_palette(cx);
                } else if ws.compose.open {
                    ws.close_compose(cx);
                } else if ws.active_input != ActiveInput::None {
                    ws.active_input = ActiveInput::None;
                    cx.notify();
                }
            });
            return;
        }

        // Command palette navigation
        let palette_open = self.workspace.read(cx).command_palette_open;
        if palette_open {
            match key {
                "up" => {
                    self.workspace.update(cx, |ws, cx| {
                        ws.command_palette_index = ws.command_palette_index.saturating_sub(1);
                        cx.notify();
                    });
                    return;
                }
                "down" => {
                    self.workspace.update(cx, |ws, cx| {
                        let count = filtered_commands(&ws.command_palette_query).len();
                        if count > 0 {
                            ws.command_palette_index = (ws.command_palette_index + 1).min(count - 1);
                        }
                        cx.notify();
                    });
                    return;
                }
                "enter" => {
                    self.workspace.update(cx, |ws, cx| {
                        let cmds = filtered_commands(&ws.command_palette_query);
                        if let Some(cmd) = cmds.get(ws.command_palette_index) {
                            execute_palette_action(cmd.action, ws, cx);
                        }
                    });
                    return;
                }
                _ => {}
            }
        }

        // Compose tabbing between fields
        let compose_open = self.workspace.read(cx).compose.open;
        if compose_open && key == "tab" {
            self.workspace.update(cx, |ws, cx| {
                ws.active_input = match ws.active_input {
                    ActiveInput::ComposeTo => ActiveInput::ComposeSubject,
                    ActiveInput::ComposeSubject => ActiveInput::ComposeBody,
                    _ => ActiveInput::ComposeTo,
                };
                cx.notify();
            });
            return;
        }

        // Text input handling for Search, CommandPalette, and Compose fields
        let active_input = self.workspace.read(cx).active_input;
        if active_input != ActiveInput::None {
            if key == "backspace" {
                self.workspace.update(cx, |ws, cx| ws.handle_backspace(cx));
                return;
            }
            if key == "enter" && active_input == ActiveInput::ComposeBody {
                self.workspace
                    .update(cx, |ws, cx| ws.handle_text_input("\n", cx));
                return;
            }
            if !cmd_or_ctrl && !ks.modifiers.alt {
                if let Some(ref ch) = ks.key_char {
                    if !ch.is_empty() && !ch.chars().all(|c| c.is_control()) {
                        let text = ch.clone();
                        self.workspace
                            .update(cx, |ws, cx| ws.handle_text_input(&text, cx));
                    }
                }
            }
        }
    }
}

impl Focusable for ZemApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ZemApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focus_handle.is_focused(window) {
            window.focus(&self.focus_handle);
        }

        let ws = self.workspace.read(cx);
        let theme = ws.theme.clone();
        let route = ws.active_route;

        let main_content: AnyElement = if route == ActiveRoute::Settings {
            self.settings_view.clone().into_any_element()
        } else {
            h_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .child(self.sidebar.clone())
                .child(self.email_list.clone())
                .child(self.email_viewer.clone())
                .into_any_element()
        };

        div()
            .id("zem-root")
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.text_primary)
            .child(
                v_flex()
                    .size_full()
                    .child(self.title_bar.clone())
                    .child(
                        v_flex()
                            .id("zem-workspace-body")
                            .track_focus(&self.focus_handle)
                            .on_key_down(cx.listener(Self::handle_key_down))
                            .flex_1()
                            .min_h_0()
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_hidden()
                                    .child(self.activity_rail.clone())
                                    .child(main_content),
                            )
                            .child(self.status_bar.clone()),
                    ),
            )
            .child(self.compose_modal.clone())
            .child(self.command_palette.clone())
    }
}

/// Lightweight `reqwest`-backed GPUI `HttpClient` so `gpui::img(url)` can fetch
/// remote `https://` images in HTML emails.
struct ZemHttpClient {
    client: reqwest::Client,
    runtime: tokio::runtime::Runtime,
    user_agent: gpui::http_client::http::HeaderValue,
}

impl ZemHttpClient {
    fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("http client tokio runtime");
        let user_agent = gpui::http_client::http::HeaderValue::from_static("Zem/0.1");
        Self {
            client,
            runtime,
            user_agent,
        }
    }
}

impl gpui::http_client::HttpClient for ZemHttpClient {
    fn send(
        &self,
        req: gpui::http_client::Request<gpui::http_client::AsyncBody>,
    ) -> futures::future::BoxFuture<
        'static,
        anyhow::Result<gpui::http_client::Response<gpui::http_client::AsyncBody>>,
    > {
        let client = self.client.clone();
        let handle = self.runtime.handle().clone();
        Box::pin(async move {
            let url = req.uri().to_string();
            let method = reqwest::Method::from_bytes(req.method().as_str().as_bytes())
                .unwrap_or(reqwest::Method::GET);

            let (status, headers, bytes) = handle
                .spawn(async move {
                    let resp = client.request(method, &url).send().await?;
                    let status = resp.status();
                    let headers = resp.headers().clone();
                    let bytes = resp.bytes().await?;
                    Ok::<_, reqwest::Error>((status, headers, bytes))
                })
                .await??;

            let mut builder = gpui::http_client::Response::builder().status(status.as_u16());
            for (k, v) in headers.iter() {
                builder = builder.header(k.as_str(), v.as_bytes());
            }
            let body = gpui::http_client::AsyncBody::from(bytes.to_vec());
            Ok(builder.body(body)?)
        })
    }

    fn user_agent(&self) -> Option<&gpui::http_client::http::HeaderValue> {
        Some(&self.user_agent)
    }

    fn proxy(&self) -> Option<&gpui::http_client::Url> {
        None
    }

    fn type_name(&self) -> &'static str {
        "ZemHttpClient"
    }
}

/// Launch the GPUI desktop window for Zem.
pub fn run_app(config: Config, service: BackendService) {
    let http_client = std::sync::Arc::new(ZemHttpClient::new());
    Application::new()
        .with_http_client(http_client)
        .run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Zem".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(12.), px(12.))),
            }),
            ..Default::default()
        };

        cx.open_window(options, |_, cx| {
            cx.new(|cx| ZemApp::new(config, service, cx))
        })
        .expect("failed to open Zem window");

        cx.activate(true);
    });
}
