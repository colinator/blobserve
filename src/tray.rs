#[cfg(target_os = "macos")]
pub mod macos_tray {
    use arboard::Clipboard;
    use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use std::sync::Arc;
    use tray_icon::{TrayIcon, TrayIconBuilder, TrayIconEvent};
    use winit::{
        application::ApplicationHandler,
        event::WindowEvent,
        event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
        platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS},
        window::WindowId,
    };

    use crate::config::Config;

    #[derive(Debug)]
    pub enum UserEvent {
        Tray(TrayIconEvent),
        Menu(MenuEvent),
    }

    pub struct TrayApp {
        config: Arc<Config>,
        shutdown_tx: Option<tokio::sync::oneshot::Sender<()>>,
        tray_icon: Option<TrayIcon>,
        status_item: Option<MenuItem>,
        count_item: Option<MenuItem>,
        guide_id: muda::MenuId,
        settings_id: muda::MenuId,
        copy_prompt_id: muda::MenuId,
        copy_url_id: muda::MenuId,
        show_folder_id: muda::MenuId,
        change_folder_id: muda::MenuId,
        quit_id: muda::MenuId,
        last_count: usize,
        last_port: u16,
    }

    impl TrayApp {
        #[allow(clippy::too_many_arguments)] // Native menu IDs are supplied by the tray builder.
        pub fn new(
            config: Arc<Config>,
            shutdown_tx: tokio::sync::oneshot::Sender<()>,
            guide_id: muda::MenuId,
            settings_id: muda::MenuId,
            copy_prompt_id: muda::MenuId,
            copy_url_id: muda::MenuId,
            show_folder_id: muda::MenuId,
            change_folder_id: muda::MenuId,
            quit_id: muda::MenuId,
        ) -> Self {
            let initial_count = config.count_artifacts();
            let initial_port = config.port();
            Self {
                config,
                shutdown_tx: Some(shutdown_tx),
                tray_icon: None,
                status_item: None,
                count_item: None,
                guide_id,
                settings_id,
                copy_prompt_id,
                copy_url_id,
                show_folder_id,
                change_folder_id,
                quit_id,
                last_count: initial_count,
                last_port: initial_port,
            }
        }
    }

    impl ApplicationHandler<UserEvent> for TrayApp {
        fn resumed(&mut self, _event_loop: &ActiveEventLoop) {
            if self.tray_icon.is_none() {
                let menu = Menu::new();

                let status_item = MenuItem::new(
                    format!("🟢 Blobserve (0.0.0.0:{})", self.last_port),
                    false,
                    None,
                );

                let file_label = if self.last_count == 1 {
                    "file"
                } else {
                    "files"
                };
                let count_item = MenuItem::new(
                    format!("📦 {} {} stored", self.last_count, file_label),
                    false,
                    None,
                );

                let guide_item = MenuItem::with_id(
                    self.guide_id.clone(),
                    "💡 How Blobserve Works (Guide)...",
                    true,
                    None,
                );
                let settings_item = MenuItem::with_id(
                    self.settings_id.clone(),
                    "⚙️ Server & Network Settings...",
                    true,
                    None,
                );
                let copy_prompt_item = MenuItem::with_id(
                    self.copy_prompt_id.clone(),
                    "📝 Copy Agent System Instructions",
                    true,
                    None,
                );
                let copy_url_item =
                    MenuItem::with_id(self.copy_url_id.clone(), "📋 Copy Server URL", true, None);
                let show_folder_item = MenuItem::with_id(
                    self.show_folder_id.clone(),
                    "📁 Show Save Folder",
                    true,
                    None,
                );
                let change_folder_item = MenuItem::with_id(
                    self.change_folder_id.clone(),
                    "📂 Change Save Folder...",
                    true,
                    None,
                );
                let quit_item =
                    MenuItem::with_id(self.quit_id.clone(), "🚪 Quit Blobserve", true, None);

                let _ = menu.append(&status_item);
                let _ = menu.append(&count_item);
                let _ = menu.append(&PredefinedMenuItem::separator());
                let _ = menu.append(&guide_item);
                let _ = menu.append(&settings_item);
                let _ = menu.append(&copy_prompt_item);
                let _ = menu.append(&PredefinedMenuItem::separator());
                let _ = menu.append(&copy_url_item);
                let _ = menu.append(&show_folder_item);
                let _ = menu.append(&change_folder_item);
                let _ = menu.append(&PredefinedMenuItem::separator());
                let _ = menu.append(&quit_item);

                let tray = TrayIconBuilder::new()
                    .with_menu(Box::new(menu))
                    .with_title("📦 Blobserve")
                    .with_tooltip("Blobserve Artifact Server")
                    .build()
                    .expect("Failed to build tray icon");

                self.tray_icon = Some(tray);
                self.status_item = Some(status_item);
                self.count_item = Some(count_item);

                tracing::info!(
                    "macOS Menu Bar active. '📦 Blobserve' is now visible in your top menu bar."
                );
            }
        }

        fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
            if let UserEvent::Menu(menu_event) = event {
                let local_url = self.config.public_base_url();
                let lan_url = self.config.lan_base_url();
                let agent_prompt_template = format!(
                        "Blobserve Out-of-Band Binary Artifact Protocol:\n\
                        Server URL: {} (or {})\n\n\
                        1. Producer tools: Stream raw binary bytes via POST {}/v1/artifacts.\n\
                        2. LLM text context: Receives only lightweight JSON handles:\n\
                           {{\"artifact_id\": \"sha256:<hash>\", \"url\": \"{}/v1/artifacts/sha256/<hash>\", \"mime_type\": \"...\", \"size\": 123456}}\n\
                        3. Consumer tools: Retrieve raw bytes via GET {}/v1/artifacts/sha256/<hash>.\n\n\
                        Rule: Binary data / base64 strings must NEVER be placed in text prompts or tool calls.",
                        lan_url, local_url, lan_url, lan_url, lan_url
                    );

                if menu_event.id == self.guide_id {
                    let _ = open::that(&local_url);
                } else if menu_event.id == self.settings_id {
                    let settings_url = format!("{}/#settings", local_url);
                    let _ = open::that(&settings_url);
                } else if menu_event.id == self.copy_prompt_id {
                    if let Ok(mut clipboard) = Clipboard::new() {
                        let _ = clipboard.set_text(agent_prompt_template);
                        tracing::info!("Copied Agent System Instructions to clipboard");
                    }
                } else if menu_event.id == self.copy_url_id {
                    if let Ok(mut clipboard) = Clipboard::new() {
                        let _ = clipboard.set_text(lan_url.clone());
                        tracing::info!("Copied server URL ({}) to clipboard", lan_url);
                    }
                } else if menu_event.id == self.show_folder_id {
                    let current_dir = self.config.named_dir();
                    let abs_dir = current_dir.canonicalize().unwrap_or(current_dir);
                    if let Err(e) = open::that(&abs_dir) {
                        tracing::error!("Failed to open storage folder: {}", e);
                    } else {
                        tracing::info!("Opened save folder {:?}", abs_dir);
                    }
                } else if menu_event.id == self.change_folder_id {
                    let current_dir = self.config.data_dir();
                    if let Some(new_path) = rfd::FileDialog::new()
                        .set_title("Select New Blobserve Storage Folder")
                        .set_directory(&current_dir)
                        .pick_folder()
                    {
                        if let Err(e) = self.config.set_data_dir(new_path.clone()) {
                            tracing::error!("Failed to set new storage folder: {}", e);
                        } else {
                            tracing::info!("Changed Blobserve storage folder to {:?}", new_path);
                            let new_count = self.config.count_artifacts();
                            let label = if new_count == 1 { "file" } else { "files" };
                            if let Some(ref item) = self.count_item {
                                item.set_text(format!("📦 {} {} stored", new_count, label));
                            }
                            self.last_count = new_count;
                        }
                    }
                } else if menu_event.id == self.quit_id {
                    tracing::info!("Quit requested via menu bar icon.");
                    if let Some(tx) = self.shutdown_tx.take() {
                        let _ = tx.send(());
                    }
                    event_loop.exit();
                }
            }
        }

        fn window_event(
            &mut self,
            _event_loop: &ActiveEventLoop,
            _window_id: WindowId,
            _event: WindowEvent,
        ) {
        }

        fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
            let current_count = self.config.count_artifacts();
            if current_count != self.last_count {
                let label = if current_count == 1 { "file" } else { "files" };
                if let Some(ref item) = self.count_item {
                    item.set_text(format!("📦 {} {} stored", current_count, label));
                }
                self.last_count = current_count;
            }

            let current_port = self.config.port();
            if current_port != self.last_port {
                if let Some(ref item) = self.status_item {
                    item.set_text(format!("🟢 Blobserve (0.0.0.0:{})", current_port));
                }
                self.last_port = current_port;
            }
        }
    }

    pub fn run_tray_app(config: Arc<Config>, shutdown_tx: tokio::sync::oneshot::Sender<()>) {
        let event_loop: EventLoop<UserEvent> = EventLoop::<UserEvent>::with_user_event()
            .with_activation_policy(ActivationPolicy::Accessory)
            .build()
            .expect("Failed to build winit event loop");

        event_loop.set_control_flow(ControlFlow::Wait);

        let proxy = event_loop.create_proxy();
        let proxy_tray = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            let _ = proxy_tray.send_event(UserEvent::Tray(event));
        }));

        let proxy_menu = proxy.clone();
        MenuEvent::set_event_handler(Some(move |event| {
            let _ = proxy_menu.send_event(UserEvent::Menu(event));
        }));

        let guide_id = muda::MenuId::new("guide");
        let settings_id = muda::MenuId::new("settings");
        let copy_prompt_id = muda::MenuId::new("copy_prompt");
        let copy_url_id = muda::MenuId::new("copy_url");
        let show_folder_id = muda::MenuId::new("show_folder");
        let change_folder_id = muda::MenuId::new("change_folder");
        let quit_id = muda::MenuId::new("quit");

        let mut app = TrayApp::new(
            config,
            shutdown_tx,
            guide_id,
            settings_id,
            copy_prompt_id,
            copy_url_id,
            show_folder_id,
            change_folder_id,
            quit_id,
        );

        let _ = event_loop.run_app(&mut app);
    }
}
