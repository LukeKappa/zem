pub mod activity_rail;
pub mod command_palette;
pub mod compose;
pub mod email_list;
pub mod email_viewer;
pub mod icons;
pub mod keybinds;
pub mod rich_body;
pub mod settings;
pub mod sidebar;
pub mod status_bar;
pub mod theme;
pub mod title_bar;
pub mod tooltip;
pub mod workspace;

use gpui::prelude::*;
use gpui::*;

use crate::backend::BackendService;
use crate::config::Config;

use activity_rail::ActivityRail;
use command_palette::{CommandPalette, build_palette_entries, execute_palette_entry};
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

/// Root GPUI view implementing the desktop shell for Zem.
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

/// Initialize `gpui-component` global state and themes.
pub fn init_ui(cx: &mut App) {
    gpui_component::init(cx);
}

impl ZemApp {
    pub fn new(
        config: Config,
        service: BackendService,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let event_rx = service.event_rx.clone();
        let workspace = cx.new(|_| Workspace::new(config, &service));
        let initial_theme = workspace.read(cx).theme.clone();
        theme::sync_gpui_component_theme(&initial_theme, cx);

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

        let title_bar = cx.new(|cx| TitleBar::new(workspace.clone(), window, cx));
        let activity_rail = cx.new(|cx| ActivityRail::new(workspace.clone(), cx));
        let sidebar = cx.new(|cx| Sidebar::new(workspace.clone(), cx));
        let email_list = cx.new(|cx| EmailList::new(workspace.clone(), cx));
        let email_viewer = cx.new(|cx| EmailViewer::new(workspace.clone(), window, cx));
        let settings_view = cx.new(|cx| SettingsView::new(workspace.clone(), cx));
        let status_bar = cx.new(|cx| StatusBar::new(workspace.clone(), cx));
        let compose_modal = cx.new(|cx| ComposeModal::new(workspace.clone(), window, cx));
        let command_palette = cx.new(|cx| CommandPalette::new(workspace.clone(), window, cx));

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

    pub fn workspace(&self) -> &Entity<Workspace> {
        &self.workspace
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let key = ks.key.as_str();

        // Keybind recording mode in Settings
        if self.workspace.read(cx).recording_keybind.is_some() {
            if key == "escape" {
                self.workspace.update(cx, |ws, cx| {
                    ws.recording_keybind = None;
                    ws.settings_notice = Some("Keybind recording cancelled.".into());
                    cx.notify();
                });
                cx.stop_propagation();
                return;
            }
            if let Some(chord) = keybinds::KeyChord::from_keystroke(ks) {
                let spec = chord.to_spec();
                self.workspace
                    .update(cx, |ws, cx| ws.finish_recording_keybind(spec, cx));
            }
            cx.stop_propagation();
            return;
        }

        // Configurable global shortcuts
        let (matched_global, active_input, compose_open, palette_open, email_find_open, route) = {
            let ws = self.workspace.read(cx);
            let kb = &ws.keybinds;
            let global = if kb.matches(keybinds::KeybindAction::CommandPalette, ks) {
                Some(keybinds::KeybindAction::CommandPalette)
            } else if kb.matches(keybinds::KeybindAction::Compose, ks) {
                Some(keybinds::KeybindAction::Compose)
            } else if kb.matches(keybinds::KeybindAction::ToggleSidebar, ks) {
                Some(keybinds::KeybindAction::ToggleSidebar)
            } else if kb.matches(keybinds::KeybindAction::Find, ks) {
                Some(keybinds::KeybindAction::Find)
            } else if kb.matches(keybinds::KeybindAction::Sync, ks) {
                Some(keybinds::KeybindAction::Sync)
            } else if kb.matches(keybinds::KeybindAction::OpenSettings, ks) {
                Some(keybinds::KeybindAction::OpenSettings)
            } else if ws.compose.open && kb.matches(keybinds::KeybindAction::SendCompose, ks) {
                Some(keybinds::KeybindAction::SendCompose)
            } else {
                None
            };
            (
                global,
                ws.active_input,
                ws.compose.open,
                ws.command_palette_open,
                ws.email_find_open,
                ws.active_route,
            )
        };

        if let Some(action) = matched_global {
            self.workspace.update(cx, |ws, cx| match action {
                keybinds::KeybindAction::CommandPalette => ws.toggle_command_palette(cx),
                keybinds::KeybindAction::Compose => ws.open_compose(cx),
                keybinds::KeybindAction::ToggleSidebar => ws.toggle_sidebar(cx),
                keybinds::KeybindAction::Find => ws.open_context_find(cx),
                keybinds::KeybindAction::Sync => ws.force_sync(cx),
                keybinds::KeybindAction::OpenSettings => {
                    let next = if ws.active_route == ActiveRoute::Settings {
                        ActiveRoute::Mail
                    } else {
                        ActiveRoute::Settings
                    };
                    ws.set_route(next, cx);
                }
                keybinds::KeybindAction::SendCompose => ws.send_compose(cx),
                _ => {}
            });
            cx.stop_propagation();
            return;
        }

        // Escape closes overlays, in-email find, blurs search, or clears active search
        if key == "escape" {
            let mut should_refocus_workspace = false;
            self.workspace.update(cx, |ws, cx| {
                ws.input_selected_all = false;
                if ws.command_palette_open {
                    ws.toggle_command_palette(cx);
                    should_refocus_workspace = true;
                } else if ws.compose.open {
                    ws.close_compose(cx);
                    should_refocus_workspace = true;
                } else if ws.email_find_open {
                    ws.close_email_find(cx);
                    should_refocus_workspace = true;
                } else if ws.active_input != ActiveInput::None {
                    ws.active_input = ActiveInput::None;
                    should_refocus_workspace = true;
                    cx.notify();
                } else if !ws.search_query.is_empty() {
                    ws.clear_search(cx);
                }
            });
            if should_refocus_workspace {
                window.focus(&self.focus_handle);
            }
            cx.stop_propagation();
            return;
        }

        // Command palette list navigation
        if palette_open {
            match key {
                "up" => {
                    self.workspace.update(cx, |ws, cx| {
                        ws.input_selected_all = false;
                        ws.command_palette_index = ws.command_palette_index.saturating_sub(1);
                        cx.notify();
                    });
                    cx.stop_propagation();
                    return;
                }
                "down" => {
                    self.workspace.update(cx, |ws, cx| {
                        ws.input_selected_all = false;
                        let count = build_palette_entries(ws).len();
                        if count > 0 {
                            ws.command_palette_index = (ws.command_palette_index + 1).min(count - 1);
                        }
                        cx.notify();
                    });
                    cx.stop_propagation();
                    return;
                }
                "enter" => {
                    self.workspace.update(cx, |ws, cx| {
                        let entries = build_palette_entries(ws);
                        if let Some(entry) = entries.get(ws.command_palette_index).cloned() {
                            execute_palette_entry(entry, ws, cx);
                        }
                    });
                    cx.stop_propagation();
                    return;
                }
                _ => {}
            }
        }

        // Intercept Enter on single-line inputs so gpui-component never inserts `\n`
        if key == "enter" {
            match active_input {
                ActiveInput::Search => {
                    self.workspace.update(cx, |ws, cx| ws.submit_search(cx));
                    cx.stop_propagation();
                    return;
                }
                ActiveInput::FindInEmail | ActiveInput::ComposeTo | ActiveInput::ComposeSubject => {
                    cx.stop_propagation();
                    return;
                }
                _ => {}
            }
        }

        // If an InputState is active, let gpui-component & Root handle all text editing & Tab natively
        if active_input != ActiveInput::None || compose_open {
            return;
        }

        // Single-key mail triage & navigation shortcuts when no input/overlay is active
        if !palette_open && !compose_open && !email_find_open && route != ActiveRoute::Settings {
            let kb_action = {
                let ws = self.workspace.read(cx);
                let kb = &ws.keybinds;
                if kb.matches(keybinds::KeybindAction::SearchAll, ks) {
                    Some(keybinds::KeybindAction::SearchAll)
                } else if kb.matches(keybinds::KeybindAction::NextMessage, ks) || key == "down" {
                    Some(keybinds::KeybindAction::NextMessage)
                } else if kb.matches(keybinds::KeybindAction::PrevMessage, ks) || key == "up" {
                    Some(keybinds::KeybindAction::PrevMessage)
                } else if kb.matches(keybinds::KeybindAction::ReplyAll, ks) {
                    Some(keybinds::KeybindAction::ReplyAll)
                } else if kb.matches(keybinds::KeybindAction::Reply, ks) {
                    Some(keybinds::KeybindAction::Reply)
                } else if kb.matches(keybinds::KeybindAction::Forward, ks) {
                    Some(keybinds::KeybindAction::Forward)
                } else if kb.matches(keybinds::KeybindAction::Archive, ks) {
                    Some(keybinds::KeybindAction::Archive)
                } else if kb.matches(keybinds::KeybindAction::Delete, ks)
                    || ks.key_char.as_deref() == Some("#")
                {
                    Some(keybinds::KeybindAction::Delete)
                } else if kb.matches(keybinds::KeybindAction::ToggleRead, ks) {
                    Some(keybinds::KeybindAction::ToggleRead)
                } else if kb.matches(keybinds::KeybindAction::ToggleStar, ks) {
                    Some(keybinds::KeybindAction::ToggleStar)
                } else {
                    None
                }
            };

            if let Some(action) = kb_action {
                self.workspace.update(cx, |ws, cx| match action {
                    keybinds::KeybindAction::SearchAll => ws.open_global_search(cx),
                    keybinds::KeybindAction::NextMessage => ws.select_next_email(cx),
                    keybinds::KeybindAction::PrevMessage => ws.select_prev_email(cx),
                    keybinds::KeybindAction::Reply => ws.open_reply(false, cx),
                    keybinds::KeybindAction::ReplyAll => ws.open_reply(true, cx),
                    keybinds::KeybindAction::Forward => ws.open_forward(cx),
                    keybinds::KeybindAction::Archive => ws.archive_selected(cx),
                    keybinds::KeybindAction::Delete => ws.delete_selected(cx),
                    keybinds::KeybindAction::ToggleRead => ws.toggle_read_selected(cx),
                    keybinds::KeybindAction::ToggleStar => {
                        if let Some(uid) = ws.selected_email_uid.clone() {
                            ws.toggle_star(&uid, cx);
                        }
                    }
                    _ => {}
                });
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
        let ws = self.workspace.read(cx);
        let no_input_active = ws.active_input == ActiveInput::None
            && !ws.command_palette_open
            && !ws.compose.open
            && !ws.email_find_open;
        if no_input_active && !self.focus_handle.is_focused(window) && window.focused(cx).is_none()
        {
            window.focus(&self.focus_handle);
        }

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
            .capture_key_down(cx.listener(Self::handle_key_down))
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.text_primary)
            .child(
                v_flex()
                    .size_full()
                    .child(self.title_bar.clone())
                    // Keep `track_focus` below `title_bar` so GPUI's focus-transfer
                    // `MouseDownEvent` listener does not call `prevent_default()` on
                    // Windows non-client title bar hits (`WM_NCLBUTTONDOWN` drag/min/max/close).
                    .child(
                        v_flex()
                            .id("zem-workspace-body")
                            .track_focus(&self.focus_handle)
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
        .with_assets(icons::ZemAssets)
        .with_http_client(http_client)
        .run(move |cx: &mut App| {
        init_ui(cx);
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

        cx.open_window(options, |window, cx| {
            let app = cx.new(|cx| ZemApp::new(config, service, window, cx));
            cx.new(|cx| gpui_component::Root::new(app, window, cx))
        })
        .expect("failed to open Zem window");

        cx.activate(true);
    });
}
