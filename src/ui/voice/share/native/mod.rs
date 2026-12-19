use crate::ui::slint::ScreenViewerWindow;
use crate::ui::slint::{MainWindow, ScreenShareWindow, VoiceState};
use slint::ComponentHandle;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::mpsc,
    time::{Duration, Instant},
};
use vnox_client::media;

use vnox_client::media::AudioSource;

use vnox_client::media::CaptureSession;

use vnox_client::media::peer::broadcast::BroadcastManager;

use vnox_client::proto::types::MediaEvent;

mod broadcast;
mod capture;
mod tick;
thread_local! { static ACTIVE: RefCell<Weak<Controller>> = const { RefCell::new(Weak::new()) }; }
pub fn route(event: MediaEvent) {
    ACTIVE.with(|active| {
        if let Some(controller) = active.borrow().upgrade()
            && let Err(error) = controller.manager.borrow_mut().on_event(event)
        {
            controller.set_error(&error);
            if controller.viewing.borrow().is_some()
                && let Some(main) = controller.main.upgrade()
            {
                controller.watch_error(&main, &error);
            }
        }
    });
}
pub fn reject(error: &str) {
    ACTIVE.with(|active| {
        if let Some(controller) = active.borrow().upgrade() {
            controller.manager.borrow_mut().stop();
            controller.set_error(error);
            if controller.viewing.borrow().is_some()
                && let Some(main) = controller.main.upgrade()
            {
                controller.watch_error(&main, error);
            }
        }
    });
}
enum Event {
    Sources(Result<Vec<AudioSource>, String>),
    Capture(u64, Result<CaptureSession, String>),
}
pub struct Controller {
    main: slint::Weak<MainWindow>,
    window: ScreenShareWindow,
    viewer: ScreenViewerWindow,
    state: Weak<RefCell<crate::AppState>>,
    manager: RefCell<BroadcastManager>,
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
        main: &MainWindow,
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
            main: main.as_weak(),
            window,
            viewer: ScreenViewerWindow::new()?,
            state: Rc::downgrade(state),
            manager: RefCell::new(manager),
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
            error: RefCell::new(
                ice_error
                    .as_deref()
                    .map(crate::ui::voice::share::messages::media_message),
            ),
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
        main.global::<VoiceState>().on_watch_broadcast(move |id| {
            if let Some(this) = weak.upgrade() {
                this.watch(id.as_str());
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
}
impl Drop for Controller {
    fn drop(&mut self) {
        self.stop();
        self.stop_viewing();
    }
}
