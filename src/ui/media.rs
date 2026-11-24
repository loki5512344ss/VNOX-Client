//! Native local screen preview. Captured pixels never enter chat/UI persistence.
use crate::ui::slint::{MainWindow, ScreenShareWindow};
use slint::ComponentHandle;

/// Register the screen preview window; unsupported builds explain their capability.
pub fn wire(
    main: &MainWindow,
    state: &std::rc::Rc<std::cell::RefCell<crate::AppState>>,
) -> Result<(), slint::PlatformError> {
    #[cfg(not(all(target_os = "linux", feature = "screen-capture")))]
    let _ = state;
    let dialog = ScreenShareWindow::new()?;
    #[cfg(all(target_os = "linux", feature = "screen-capture"))]
    let controller = native::Controller::new(dialog.clone_strong(), state)?;
    let main_weak = main.as_weak();
    main.on_open_screen_share(move || {
        if let Some(main) = main_weak.upgrade() {
            sync_palette(&main, &dialog);
        }
        #[cfg(all(target_os = "linux", feature = "screen-capture"))]
        controller.refresh();
        if let Err(error) = dialog.show() {
            tracing::warn!(%error, "Cannot open capture window");
        }
    });
    Ok(())
}

#[cfg(any(test, all(target_os = "linux", feature = "screen-capture")))]
/// Keep the app-owned message semantic until render; diagnostic arguments remain untouched.
fn media_message(error: &str) -> crate::ui::i18n::Message {
    use crate::ui::i18n::Message;
    match error {
        "Broadcast authorization timed out" => {
            Message::with("Broadcast authorization timed out", vec![])
        }
        "Broadcast connection timed out" => Message::with("Broadcast connection timed out", vec![]),
        "WebRTC connection timed out" => Message::with("WebRTC connection timed out", vec![]),
        "Audio source inventory exceeds the supported size." => {
            Message::with("Audio source inventory exceeds the supported size.", vec![])
        }
        "Unable to read PipeWire audio source inventory." => {
            Message::with("Unable to read PipeWire audio source inventory.", vec![])
        }
        "The selected audio source is no longer available. Choose it again; system audio was not enabled." => {
            Message::with(
                "The selected audio source is no longer available. Choose it again; system audio was not enabled.",
                vec![],
            )
        }
        "PipeWire source discovery requires pw-dump." => {
            Message::with("PipeWire source discovery requires pw-dump.", vec![])
        }
        "Audio inventory pipe unavailable." => {
            Message::with("Audio inventory pipe unavailable.", vec![])
        }
        "Unable to read audio inventory." => {
            Message::with("Unable to read audio inventory.", vec![])
        }
        "Audio inventory exceeds the supported size." => {
            Message::with("Audio inventory exceeds the supported size.", vec![])
        }
        "Audio inventory process failed." => {
            Message::with("Audio inventory process failed.", vec![])
        }
        "PipeWire audio inventory is unavailable." => {
            Message::with("PipeWire audio inventory is unavailable.", vec![])
        }
        "PipeWire audio source discovery timed out." => {
            Message::with("PipeWire audio source discovery timed out.", vec![])
        }
        "Application-audio selection is not implemented on this platform yet." => Message::with(
            "Application-audio selection is not implemented on this platform yet.",
            vec![],
        ),
        "Preview must fit within 1920×1080 at 1–30 frames/s." => Message::with(
            "Preview must fit within 1920×1080 at 1–30 frames/s.",
            vec![],
        ),
        "Invalid preview frame dimensions or payload." => {
            Message::with("Invalid preview frame dimensions or payload.", vec![])
        }
        "Desktop portal offers no screen or window sources" => {
            Message::with("Desktop portal offers no screen or window sources", vec![])
        }
        "Portal omitted session handle" => Message::with("Portal omitted session handle", vec![]),
        "Portal omitted video stream" => Message::with("Portal omitted video stream", vec![]),
        "Choose exactly one screen or window" => {
            Message::with("Choose exactly one screen or window", vec![])
        }
        "D-Bus has no unique name" => Message::with("D-Bus has no unique name", vec![]),
        "Portal response stream ended" => Message::with("Portal response stream ended", vec![]),
        "Screen selection cancelled" => Message::with("Screen selection cancelled", vec![]),
        "Desktop portal rejected capture" => {
            Message::with("Desktop portal rejected capture", vec![])
        }
        "Missing portal session" => Message::with("Missing portal session", vec![]),
        "Selected audio source produced no samples. Capture stopped; no fallback source was enabled." => {
            Message::with(
                "Selected audio source produced no samples. Capture stopped; no fallback source was enabled.",
                vec![],
            )
        }
        "Capture source closed. Choose it again to resume." => {
            Message::with("Capture source closed. Choose it again to resume.", vec![])
        }
        "Missing video caps" => Message::with("Missing video caps", vec![]),
        "Unbounded or invalid video frame" => {
            Message::with("Unbounded or invalid video frame", vec![])
        }
        "Missing video buffer" => Message::with("Missing video buffer", vec![]),
        "Invalid video stride" => Message::with("Invalid video stride", vec![]),
        "Select an available audio source first." => {
            Message::with("Select an available audio source first.", vec![])
        }
        "No frames received. Capture stopped; select the source again." => Message::with(
            "No frames received. Capture stopped; select the source again.",
            vec![],
        ),
        _ => {
            if let Some(name) = error
                .strip_prefix("Missing GStreamer plugin: ")
                .and_then(|tail| tail.strip_suffix(". Install the PipeWire and base plugins."))
            {
                Message::with(
                    "Missing GStreamer plugin: {name}. Install the PipeWire and base plugins.",
                    vec![("name", name.into())],
                )
            } else if let Some(detail) = error.strip_prefix("Capture stopped: ") {
                Message::with("Capture stopped: {error}", vec![("error", detail.into())])
            } else {
                Message::with("Capture failed: {error}", vec![("error", error.into())])
            }
        }
    }
}

#[cfg(all(target_os = "linux", feature = "screen-capture"))]
mod native {
    use super::*;
    use crate::ui::{slint::ScreenViewerWindow, state::ConnState};
    use std::{
        cell::{Cell, RefCell},
        rc::{Rc, Weak},
        sync::mpsc,
        time::{Duration, Instant},
    };
    use vnox_client::{
        media::{
            self, AudioChoice, AudioKind, AudioSource, CaptureOptions, CaptureSession,
            broadcast::{AvailableShare, BroadcastManager},
            peer::{AudioTrack, Tracks},
        },
        net::{NetCommand, wire::MediaEvent},
    };
    thread_local! { static ACTIVE: RefCell<Weak<Controller>> = const { RefCell::new(Weak::new()) }; }
    pub fn route(event: MediaEvent) {
        ACTIVE.with(|active| {
            if let Some(controller) = active.borrow().upgrade()
                && let Err(error) = controller.manager.borrow_mut().on_event(event)
            {
                controller.set_error(&error);
            }
        });
    }
    pub fn reject(error: &str) {
        ACTIVE.with(|active| {
            if let Some(controller) = active.borrow().upgrade() {
                controller.manager.borrow_mut().stop();
                controller.set_error(error);
            }
        });
    }
    enum Event {
        Sources(Result<Vec<AudioSource>, String>),
        Capture(u64, Result<CaptureSession, String>),
    }
    pub struct Controller {
        window: ScreenShareWindow,
        viewer: ScreenViewerWindow,
        state: Weak<RefCell<crate::AppState>>,
        manager: RefCell<BroadcastManager>,
        shares: RefCell<Vec<AvailableShare>>,
        viewing: RefCell<Option<String>>,
        sources: RefCell<Vec<AudioSource>>,
        selected: RefCell<Vec<AudioSource>>,
        session: RefCell<Option<CaptureSession>>,
        pending: RefCell<Option<tokio::task::JoinHandle<()>>>,
        tx: mpsc::Sender<Event>,
        rx: RefCell<mpsc::Receiver<Event>>,
        timer: slint::Timer,
        started: RefCell<Option<Instant>>,
        generation: Cell<u64>,
        error: RefCell<Option<crate::ui::i18n::Message>>,
    }
    impl Controller {
        pub fn new(
            window: ScreenShareWindow,
            state: &Rc<RefCell<crate::AppState>>,
        ) -> Result<Rc<Self>, slint::PlatformError> {
            window.set_capable(true);
            let (tx, rx) = mpsc::channel();
            let mut manager = BroadcastManager::default();
            let ice_error = manager
                .configure_ice(media::peer::IceServers {
                    stun: std::env::var("VNOX_STUN_SERVER").ok(),
                    turn: std::env::var("VNOX_TURN_SERVER").ok(),
                })
                .err();
            let this = Rc::new(Self {
                window,
                viewer: ScreenViewerWindow::new()?,
                state: Rc::downgrade(state),
                manager: RefCell::new(manager),
                shares: RefCell::new(Vec::new()),
                viewing: RefCell::new(None),
                sources: RefCell::new(Vec::new()),
                selected: RefCell::new(Vec::new()),
                session: RefCell::new(None),
                pending: RefCell::new(None),
                tx,
                rx: RefCell::new(rx),
                timer: slint::Timer::default(),
                started: RefCell::new(None),
                generation: Cell::new(0),
                error: RefCell::new(ice_error.as_deref().map(super::media_message)),
            });
            ACTIVE.with(|active| *active.borrow_mut() = Rc::downgrade(&this));
            let weak = Rc::downgrade(&this);
            this.timer.start(
                slint::TimerMode::Repeated,
                Duration::from_millis(33),
                move || {
                    if let Some(this) = weak.upgrade() {
                        this.tick();
                    }
                },
            );
            let weak = Rc::downgrade(&this);
            this.window.on_refresh_audio(move || {
                if let Some(this) = weak.upgrade() {
                    this.refresh();
                }
            });
            let weak = Rc::downgrade(&this);
            this.window.on_audio_mode_changed(move || {
                if let Some(this) = weak.upgrade() {
                    this.filter_sources();
                }
            });
            let weak = Rc::downgrade(&this);
            this.window.on_choose_source(move || {
                if let Some(this) = weak.upgrade() {
                    this.start();
                }
            });
            let weak = Rc::downgrade(&this);
            this.window.on_stop_capture(move || {
                if let Some(this) = weak.upgrade() {
                    this.stop();
                }
            });
            let weak = Rc::downgrade(&this);
            this.window.on_toggle_broadcast(move || {
                if let Some(this) = weak.upgrade() {
                    this.toggle_broadcast();
                }
            });
            let weak = Rc::downgrade(&this);
            this.window.on_watch_broadcast(move || {
                if let Some(this) = weak.upgrade() {
                    this.watch();
                }
            });
            let weak = Rc::downgrade(&this);
            this.viewer.on_stop_viewing(move || {
                if let Some(this) = weak.upgrade() {
                    this.stop_viewing();
                }
            });
            let weak = Rc::downgrade(&this);
            this.viewer.on_audio_changed(move || {
                if let Some(this) = weak.upgrade() {
                    this.clear_mixer();
                }
            });
            let weak = Rc::downgrade(&this);
            this.viewer.window().on_close_requested(move || {
                if let Some(this) = weak.upgrade() {
                    this.stop_viewing();
                }
                slint::CloseRequestResponse::HideWindow
            });
            let weak = Rc::downgrade(&this);
            this.window.window().on_close_requested(move || {
                if let Some(this) = weak.upgrade() {
                    this.stop();
                }
                slint::CloseRequestResponse::HideWindow
            });
            Ok(this)
        }
        pub fn refresh(&self) {
            let tx = self.tx.clone();
            tokio::spawn(async move {
                let _ = tx.send(Event::Sources(media::audio_sources().await));
            });
        }
        fn set_error(&self, error: &str) {
            *self.error.borrow_mut() = Some(super::media_message(error));
        }
        fn clear_error(&self) {
            self.error.borrow_mut().take();
            self.window.set_error("".into());
        }
        fn filter_sources(&self) {
            let kind = match self.window.get_audio_mode() {
                1 => Some(AudioKind::Application),
                2 => Some(AudioKind::System),
                _ => None,
            };
            let selected: Vec<_> = self
                .sources
                .borrow()
                .iter()
                .filter(|source| Some(source.kind) == kind)
                .cloned()
                .collect();
            let labels: Vec<slint::SharedString> = selected
                .iter()
                .map(|source| source.name.as_str().into())
                .collect();
            self.window
                .set_audio_sources(Rc::new(slint::VecModel::from(labels)).into());
            self.window.set_source_index(0);
            *self.selected.borrow_mut() = selected;
        }
        fn start(&self) {
            self.stop();
            self.clear_error();
            let audio = match self.window.get_audio_mode() {
                1 | 2 => {
                    let index = usize::try_from(self.window.get_source_index()).ok();
                    let selected = self.selected.borrow();
                    let Some(source) = index.and_then(|index| selected.get(index)) else {
                        self.set_error("Select an available audio source first.");
                        return;
                    };
                    match source.kind {
                        AudioKind::Application => AudioChoice::Application(source.serial),
                        AudioKind::System => AudioChoice::System(source.serial),
                    }
                }
                _ => AudioChoice::Disabled,
            };
            self.window.set_busy(true);
            let tx = self.tx.clone();
            let generation = self.generation.get();
            *self.pending.borrow_mut() = Some(tokio::spawn(async move {
                let _ = tx.send(Event::Capture(
                    generation,
                    CaptureSession::choose(CaptureOptions {
                        audio,
                        ..Default::default()
                    })
                    .await,
                ));
            }));
        }
        fn toggle_broadcast(&self) {
            let mut manager = self.manager.borrow_mut();
            if manager.publication_pending() {
                manager.stop_publishing();
                self.window.set_publishing(false);
                self.window.set_publication_starting(false);
                return;
            }
            let session = self.session.borrow();
            let Some(session) = session.as_ref() else {
                return;
            };
            let tracks = Tracks {
                application_audio: self.window.get_audio_mode() > 0,
                microphone: false,
            };
            if let Err(error) = manager.publish(&session.feed, tracks) {
                self.set_error(&error);
            }
        }
        fn watch(&self) {
            self.stop_viewing();
            let index = usize::try_from(self.window.get_broadcast_index()).ok();
            let share = index.and_then(|index| self.shares.borrow().get(index).cloned());
            if let Some(share) = share {
                if let Err(error) = self.manager.borrow_mut().watch(&share.id) {
                    self.set_error(&error);
                    return;
                }
                super::sync_viewer_palette(&self.window, &self.viewer);
                self.viewer
                    .set_publisher(self.publisher_name(&share.publisher_user).into());
                self.viewer.set_has_frame(false);
                self.viewer.set_frame(slint::Image::default());
                self.viewer.set_audio_enabled(true);
                *self.viewing.borrow_mut() = Some(share.id);
                let _ = self.viewer.show();
            }
        }
        fn publisher_name(&self, user: &str) -> String {
            self.state
                .upgrade()
                .and_then(|state| {
                    state
                        .try_borrow()
                        .ok()
                        .map(|state| state.ui.nick_for(user).to_owned())
                })
                .unwrap_or_else(|| user.into())
        }
        fn clear_mixer(&self) {
            if let Some(state) = self.state.upgrade()
                && let Ok(state) = state.try_borrow()
                && let Some(audio) = &state.audio
            {
                audio.media_mixer().clear();
            }
        }
        fn stop_viewing(&self) {
            if let Some(id) = self.viewing.borrow_mut().take() {
                self.manager.borrow_mut().unwatch(&id);
            }
            self.clear_mixer();
            self.viewer.set_frame(slint::Image::default());
            self.viewer.set_has_frame(false);
            let _ = self.viewer.hide();
        }
        fn stop(&self) {
            self.manager.borrow_mut().stop_publishing();
            self.generation.set(self.generation.get().wrapping_add(1));
            if let Some(task) = self.pending.borrow_mut().take() {
                task.abort();
            }
            self.session.borrow_mut().take();
            while self.rx.borrow_mut().try_recv().is_ok() {}
            *self.started.borrow_mut() = None;
            self.window.set_running(false);
            self.window.set_busy(false);
            self.window.set_publishing(false);
            self.window.set_publication_starting(false);
            self.window.set_has_frame(false);
            self.window.set_preview(slint::Image::default());
            self.window.set_audio_level(0.0);
        }
        fn tick(&self) {
            loop {
                let event = self.rx.borrow_mut().try_recv();
                let Ok(event) = event else {
                    break;
                };
                match event {
                    Event::Sources(Ok(sources)) => {
                        *self.sources.borrow_mut() = sources;
                        self.filter_sources();
                    }
                    Event::Sources(Err(error)) => self.set_error(&error),
                    Event::Capture(generation, result) => {
                        if generation != self.generation.get() {
                            continue;
                        }
                        self.pending.borrow_mut().take();
                        self.window.set_busy(false);
                        match result {
                            Ok(session) => {
                                *self.session.borrow_mut() = Some(session);
                                *self.started.borrow_mut() = Some(Instant::now());
                                self.window.set_running(true);
                            }
                            Err(error) => self.set_error(&error),
                        }
                    }
                }
            }
            let mut failure = None;
            if let Some(session) = self.session.borrow().as_ref() {
                if let Err(error) = session.check() {
                    failure = Some(error);
                }
                if let Some(frame) = session.feed.take_frame() {
                    self.window.set_preview(image(&frame));
                    self.window.set_has_frame(true);
                    self.started.borrow_mut().take();
                }
                self.window.set_audio_level(session.feed.audio_level());
                if self
                    .started
                    .borrow()
                    .is_some_and(|time| time.elapsed() > Duration::from_secs(10))
                {
                    failure = Some(
                        "No frames received. Capture stopped; select the source again.".into(),
                    );
                }
            }
            if let Some(error) = failure {
                self.stop();
                self.set_error(&error);
            }
            if let Some(state) = self.state.upgrade()
                && let Ok(state) = state.try_borrow()
            {
                let session = match &state.ui.conn {
                    ConnState::Connected { session_id, .. } => session_id.as_str(),
                    _ => "",
                };
                let mut manager = self.manager.borrow_mut();
                let channel = if session.is_empty() {
                    None
                } else {
                    state.voice_channel.as_deref()
                };
                manager.set_scope(session, channel);
                self.window.set_can_broadcast(channel.is_some());
                // Existing voice owns microphone authorization. No duplicate mic track
                // is requested by this UI; the tap remains disabled by default.
                if let Some(audio) = &state.audio {
                    audio.enable_media_microphone(false);
                }
                manager.tick();
                self.window.set_publishing(manager.publishing());
                self.window.set_publication_starting(
                    manager.publication_pending() && !manager.publishing(),
                );
                self.window.set_viewers(manager.viewer_count() as i32);
                let shares: Vec<_> = manager
                    .shares()
                    .into_iter()
                    .filter(|share| share.publisher_session != session)
                    .collect();
                let labels: Vec<slint::SharedString> = shares
                    .iter()
                    .map(|share| state.ui.nick_for(&share.publisher_user).into())
                    .collect();
                self.window
                    .set_broadcasts(Rc::new(slint::VecModel::from(labels)).into());
                *self.shares.borrow_mut() = shares;
                let mut commands = Vec::new();
                while let Some(control) = manager.take_control() {
                    commands.push(NetCommand::MediaControl(control));
                }
                let net = state.net.clone();
                if !commands.is_empty() {
                    tokio::spawn(async move {
                        for command in commands {
                            net.send(command).await;
                        }
                    });
                }
                while let Some(error) = manager.take_error() {
                    self.set_error(&error);
                }
                let viewing = self.viewing.borrow().clone();
                if let Some(id) = viewing {
                    if manager.is_watching(&id) {
                        if let Some(feed) = manager.remote_feed(&id) {
                            if let Some(frame) = feed.take_video() {
                                self.viewer.set_frame(image(&frame));
                                self.viewer.set_has_frame(true);
                            }
                            for (track, suffix) in [
                                (AudioTrack::Application, "app"),
                                (AudioTrack::Microphone, "mic"),
                            ] {
                                while let Some(frame) = feed.take_audio(track) {
                                    if self.viewer.get_audio_enabled()
                                        && !state.ui.deafen
                                        && let Some(audio) = &state.audio
                                        && let Err(error) = audio
                                            .media_mixer()
                                            .push(&format!("{id}:{suffix}"), frame)
                                    {
                                        self.set_error(&error);
                                    }
                                }
                            }
                        }
                    } else {
                        self.viewing.borrow_mut().take();
                        self.viewer.set_frame(slint::Image::default());
                        self.viewer.set_has_frame(false);
                        let _ = self.viewer.hide();
                        if let Some(audio) = &state.audio {
                            audio.media_mixer().clear();
                        }
                    }
                }
            }
            if let Some(error) = self.error.borrow().as_ref() {
                self.window.set_error(error.to_string().into());
            }
        }
    }
    impl Drop for Controller {
        fn drop(&mut self) {
            self.stop();
            self.stop_viewing();
        }
    }
    fn image(frame: &media::VideoFrame) -> slint::Image {
        slint::Image::from_rgba8(
            slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                &frame.rgba,
                frame.width,
                frame.height,
            ),
        )
    }
}

fn sync_palette(main: &MainWindow, dialog: &ScreenShareWindow) {
    use crate::ui::slint::Theme;
    let source = main.global::<Theme>();
    let target = dialog.global::<Theme>();
    target.set_bg_base(source.get_bg_base());
    target.set_bg_surface(source.get_bg_surface());
    target.set_bg_rail(source.get_bg_rail());
    target.set_bg_hover(source.get_bg_hover());
    target.set_bg_interactive(source.get_bg_interactive());
    target.set_bg_elevated(source.get_bg_elevated());
    target.set_selected(source.get_selected());
    target.set_border(source.get_border());
    target.set_accent(source.get_accent());
    target.set_text_primary(source.get_text_primary());
    target.set_text_secondary(source.get_text_secondary());
    target.set_text_muted(source.get_text_muted());
    target.set_text_disabled(source.get_text_disabled());
    target.set_danger(source.get_danger());
    target.set_success(source.get_success());
    target.set_font_size(source.get_font_size());
    target.set_on_accent(source.get_on_accent());
}

#[cfg(all(target_os = "linux", feature = "screen-capture"))]
fn sync_viewer_palette(main: &ScreenShareWindow, dialog: &crate::ui::slint::ScreenViewerWindow) {
    use crate::ui::slint::Theme;
    let source = main.global::<Theme>();
    let target = dialog.global::<Theme>();
    target.set_bg_base(source.get_bg_base());
    target.set_bg_surface(source.get_bg_surface());
    target.set_bg_rail(source.get_bg_rail());
    target.set_bg_hover(source.get_bg_hover());
    target.set_bg_interactive(source.get_bg_interactive());
    target.set_bg_elevated(source.get_bg_elevated());
    target.set_selected(source.get_selected());
    target.set_border(source.get_border());
    target.set_accent(source.get_accent());
    target.set_text_primary(source.get_text_primary());
    target.set_text_secondary(source.get_text_secondary());
    target.set_text_muted(source.get_text_muted());
    target.set_text_disabled(source.get_text_disabled());
    target.set_danger(source.get_danger());
    target.set_success(source.get_success());
    target.set_font_size(source.get_font_size());
    target.set_on_accent(source.get_on_accent());
}

#[cfg(test)]
mod message_tests {
    use super::*;
    use crate::ui::i18n::{Language, Message, format_in};
    fn render(language: Language, error: &str) -> String {
        match media_message(error) {
            Message::App(source, args) => format_in(language, source, &args),
            Message::Raw(_) | Message::Server(_) => panic!("capture errors retain a semantic key"),
        }
    }
    #[test]
    fn media_errors_translate_without_reprocessing_external_details() {
        assert_eq!(
            render(Language::Russian, "Screen selection cancelled"),
            "Выбор экрана отменён."
        );
        assert_eq!(
            render(Language::English, "Screen selection cancelled"),
            "Screen selection cancelled"
        );
        assert_eq!(
            render(Language::Russian, "Capture stopped: plugin {error} failed"),
            "Захват остановлен: plugin {error} failed"
        );
        assert_eq!(
            render(
                Language::Russian,
                "Missing GStreamer plugin: pipewiresrc. Install the PipeWire and base plugins."
            ),
            "Отсутствует плагин GStreamer: pipewiresrc. Установи плагины PipeWire и базовый набор."
        );
        assert_eq!(
            render(Language::Russian, "org.example.Error {error}"),
            "Ошибка захвата: org.example.Error {error}"
        );
    }
}

/// Forward authenticated media events from the existing network/UI event pump.
pub fn on_event(event: vnox_client::net::wire::MediaEvent) {
    #[cfg(all(target_os = "linux", feature = "screen-capture"))]
    native::route(event);
    #[cfg(not(all(target_os = "linux", feature = "screen-capture")))]
    let _ = event;
}

#[cfg(test)]
mod window_tests {
    use super::*;
    use slint::platform::{
        Platform, PlatformError, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    };
    use slint::{PhysicalSize, Rgb8Pixel, SharedPixelBuffer};
    use std::{cell::RefCell, rc::Rc};
    struct PlatformAdapter(Rc<RefCell<Vec<Rc<MinimalSoftwareWindow>>>>);
    impl Platform for PlatformAdapter {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            let surface = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
            self.0.borrow_mut().push(surface.clone());
            Ok(surface)
        }
    }
    fn render(
        window: &impl ComponentHandle,
        surface: &MinimalSoftwareWindow,
        name: &str,
        width: u32,
        height: u32,
    ) {
        surface.set_size(PhysicalSize::new(width, height));
        window.window().request_redraw();
        let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(width, height);
        assert!(surface.draw_if_needed(|renderer| {
            renderer.render(pixels.make_mut_slice(), width as usize);
        }));
        assert!(
            pixels.as_bytes().windows(3).any(|pair| pair[0] != pair[1]),
            "rendered content"
        );
        if let Some(path) = std::env::var_os("VNOX_UI_SNAPSHOT_DIR") {
            std::fs::create_dir_all(&path).expect("snapshot dir");
            image::save_buffer(
                std::path::PathBuf::from(path).join(format!("{name}.png")),
                pixels.as_bytes(),
                width,
                height,
                image::ColorType::Rgb8,
            )
            .expect("rendered PNG");
        }
    }
    #[test]
    fn broadcast_windows_render_without_opening_capture_or_audio_devices() {
        let surfaces = Rc::new(RefCell::new(Vec::new()));
        slint::platform::set_platform(Box::new(PlatformAdapter(surfaces.clone())))
            .expect("software platform");
        let preview = ScreenShareWindow::new().expect("preview window");
        preview.set_capable(true);
        preview.set_can_broadcast(true);
        preview.show().expect("show preview");
        assert!(!preview.get_running() && !preview.get_publishing());
        render(&preview, &surfaces.borrow()[0], "screen-preview", 820, 810);
        preview.hide().expect("hide preview");
        let viewer = crate::ui::slint::ScreenViewerWindow::new().expect("viewer window");
        viewer.set_publisher("Synthetic test publisher".into());
        viewer.show().expect("show viewer");
        assert!(!viewer.get_has_frame());
        render(&viewer, &surfaces.borrow()[1], "screen-viewer", 1100, 720);
        viewer.hide().expect("hide viewer");
    }
}

/// Fail pending/active media explicitly when the authenticated gateway rejects control.
pub fn on_error(error: &str) {
    #[cfg(all(target_os = "linux", feature = "screen-capture"))]
    native::reject(error);
    #[cfg(not(all(target_os = "linux", feature = "screen-capture")))]
    let _ = error;
}
