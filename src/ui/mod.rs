use gpui::prelude::*;
pub mod test_model;
use gpui::prelude::*;
pub mod workspace;
pub mod theme;
pub mod title_bar;
pub mod sidebar;
pub mod tab_bar;
pub mod email_list;
pub mod email_viewer;
pub mod status_bar;
pub mod command_palette;

pub use state::{AppState, ZemApp};

#[inline(always)]
pub fn h_flex() -> gpui::Div {
    gpui::div().flex().flex_row()
}

#[inline(always)]
pub fn v_flex() -> gpui::Div {
    gpui::div().flex().flex_col()
}

mod state {
    use gpui::prelude::*;
    use gpui::*;

    use crate::backend::BackendService;
    use crate::config::Config;
    use super::theme::Theme;
    use super::title_bar::TitleBar;
    use super::sidebar::Sidebar;
    use super::tab_bar::TabBar;
    use super::email_list::EmailList;
    use super::email_viewer::EmailViewer;
    use super::status_bar::StatusBar;
    use super::command_palette::CommandPalette;
    use super::{h_flex, v_flex};
    use super::workspace::Workspace;

    /// Application state shared across all UI components.
    pub struct AppState {
        #[allow(dead_code)]
        pub service: BackendService,
        #[allow(dead_code)]
        pub config: Config,
        pub theme: Theme,
    }

    impl AppState {
        pub fn new(service: BackendService, config: Config) -> Self {
            Self {
                service,
                config,
                theme: Theme::default(),
            }
        }
    }

    /// Root application view — Zed-like workspace layout.
    pub struct ZemApp {
        title_bar: Entity<TitleBar>,
        sidebar: Entity<Sidebar>,
        tab_bar: Entity<TabBar>,
        email_list: Entity<EmailList>,
        email_viewer: Entity<EmailViewer>,
        status_bar: Entity<StatusBar>,
        command_palette: Entity<CommandPalette>,
        workspace: Model<Workspace>,
        theme: Theme,
    }

    impl ZemApp {
        pub fn new(state: AppState, cx: &mut Context<Self>) -> Self {
            let theme = state.theme.clone();
            let workspace = cx.new_model(|cx| Workspace::new(cx));

            let title_bar = cx.new(|_cx| TitleBar::new(workspace.clone(), theme.clone()));
            let sidebar = cx.new(|_cx| Sidebar::new(workspace.clone(), theme.clone()));
            let tab_bar = cx.new(|_cx| TabBar::new(workspace.clone(), theme.clone()));
            let email_list = cx.new(|_cx| EmailList::new(workspace.clone(), theme.clone()));
            let email_viewer = cx.new(|_cx| EmailViewer::new(workspace.clone(), theme.clone()));
            let status_bar = cx.new(|_cx| StatusBar::new(workspace.clone(), theme.clone()));
            let command_palette = cx.new(|_cx| CommandPalette::new(workspace.clone(), theme.clone()));

            cx.observe(&workspace, |_, _, cx| cx.notify()).detach();

            Self {
                title_bar,
                sidebar,
                tab_bar,
                email_list,
                email_viewer,
                status_bar,
                command_palette,
                workspace,
                theme,
            }
        }
    }

    impl Render for ZemApp {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("zem-root")
                .relative()
                .size_full()
                .bg(self.theme.bg_primary)
                .text_color(self.theme.fg_primary)
                .child(
                    v_flex()
                        .size_full()
                        .child(self.title_bar.clone())
                        .child(self.tab_bar.clone())
                        .child(
                            h_flex()
                                .flex_1()
                                .overflow_hidden()
                                .child(self.sidebar.clone())
                                .child(self.email_list.clone())
                                .child(self.email_viewer.clone()),
                        )
                        .child(self.status_bar.clone()),
                )
                .child(self.command_palette.clone())
        }
    }
}



