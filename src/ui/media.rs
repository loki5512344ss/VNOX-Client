//! Native local screen preview. Captured pixels never enter chat/UI persistence.
use crate::ui::slint::{MainWindow, ScreenShareWindow};
use slint::ComponentHandle;

/// Register the screen preview window; unsupported builds explain their capability.
pub fn wire(main: &MainWindow) -> Result<(), slint::PlatformError> {
    let dialog = ScreenShareWindow::new()?;
    #[cfg(all(target_os = "linux", feature = "screen-capture"))]
    let controller = native::Controller::new(dialog.clone_strong());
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
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
        sync::mpsc,
        time::{Duration, Instant},
    };
    use vnox_client::media::{
        self, AudioChoice, AudioKind, AudioSource, CaptureOptions, CaptureSession,
    };

    enum Event {
        Sources(Result<Vec<AudioSource>, String>),
        Capture(u64, Result<CaptureSession, String>),
    }
    pub struct Controller {
        window: ScreenShareWindow,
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
        pub fn new(window: ScreenShareWindow) -> Rc<Self> {
            window.set_capable(true);
            let (tx, rx) = mpsc::channel();
            let this = Rc::new(Self {
                window,
                sources: RefCell::new(Vec::new()),
                selected: RefCell::new(Vec::new()),
                session: RefCell::new(None),
                pending: RefCell::new(None),
                tx,
                rx: RefCell::new(rx),
                timer: slint::Timer::default(),
                started: RefCell::new(None),
                generation: Cell::new(0),
                error: RefCell::new(None),
            });
            let weak = Rc::downgrade(&this);
            this.timer.start(
                slint::TimerMode::Repeated,
                Duration::from_millis(50),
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
            this.window.window().on_close_requested(move || {
                if let Some(this) = weak.upgrade() {
                    this.stop();
                }
                slint::CloseRequestResponse::HideWindow
            });
            this
        }
        pub fn refresh(&self) {
            let tx = self.tx.clone();
            tokio::spawn(async move {
                let _ = tx.send(Event::Sources(media::audio_sources().await));
            });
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
            let labels: Vec<slint::SharedString> =
                selected.iter().map(|s| s.name.as_str().into()).collect();
            self.window
                .set_audio_sources(Rc::new(slint::VecModel::from(labels)).into());
            self.window.set_source_index(0);
            *self.selected.borrow_mut() = selected;
        }
        fn report_error(&self, error: &str) {
            let message = media_message(error);
            self.window.set_error(message.to_string().into());
            *self.error.borrow_mut() = Some(message);
        }
        fn start(&self) {
            self.stop();
            self.window.set_error("".into());
            let audio = match self.window.get_audio_mode() {
                1 | 2 => {
                    let index = usize::try_from(self.window.get_source_index()).ok();
                    let selected = self.selected.borrow();
                    let Some(source) = index.and_then(|index| selected.get(index)) else {
                        self.report_error("Select an available audio source first.");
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
                let result = CaptureSession::choose(CaptureOptions {
                    audio,
                    ..Default::default()
                })
                .await;
                let _ = tx.send(Event::Capture(generation, result));
            }));
        }
        fn stop(&self) {
            self.generation.set(self.generation.get().wrapping_add(1));
            if let Some(task) = self.pending.borrow_mut().take() {
                task.abort();
            }
            self.session.borrow_mut().take();
            // Discard late completion before another selection can start.
            while self.rx.borrow_mut().try_recv().is_ok() {}
            *self.started.borrow_mut() = None;
            self.error.borrow_mut().take();
            self.window.set_error("".into());
            self.window.set_running(false);
            self.window.set_busy(false);
            self.window.set_has_frame(false);
            self.window.set_preview(slint::Image::default());
            self.window.set_audio_level(0.0);
        }
        fn tick(&self) {
            while let Ok(event) = self.rx.borrow_mut().try_recv() {
                match event {
                    Event::Sources(Ok(sources)) => {
                        *self.sources.borrow_mut() = sources;
                        self.filter_sources();
                    }
                    Event::Sources(Err(error)) => self.report_error(&error),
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
                            Err(error) => self.report_error(&error),
                        }
                    }
                }
            }
            let mut error = None;
            if let Some(session) = self.session.borrow().as_ref() {
                if let Err(message) = session.check() {
                    error = Some(message);
                }
                if let Some(frame) = session.feed.take_frame() {
                    let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                        &frame.rgba,
                        frame.width,
                        frame.height,
                    );
                    self.window.set_preview(slint::Image::from_rgba8(buffer));
                    self.window.set_has_frame(true);
                    *self.started.borrow_mut() = None;
                }
                self.window.set_audio_level(session.feed.audio_level());
                if self
                    .started
                    .borrow()
                    .is_some_and(|time| time.elapsed() > Duration::from_secs(10))
                {
                    error = Some(
                        "No frames received. Capture stopped; select the source again.".into(),
                    );
                }
            }
            if let Some(error) = error {
                self.stop();
                self.report_error(&error);
            }
            if let Some(message) = self.error.borrow().as_ref() {
                self.window.set_error(message.to_string().into());
            }
        }
    }
    impl Drop for Controller {
        fn drop(&mut self) {
            self.stop();
        }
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

#[cfg(test)]
mod message_tests {
    use super::*;
    use crate::ui::i18n::{Language, Message, format_in};
    fn render(language: Language, error: &str) -> String {
        match media_message(error) {
            Message::App(source, args) => format_in(language, source, &args),
            Message::Raw(_) => panic!("capture errors retain a semantic key"),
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
