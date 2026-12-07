use super::{
    AppState, ConnState, MainWindow, Rc, RefCell, UiState, identity, net, ui, wire_signals,
};

// Headless checks for native editor/state bindings and renderable shell geometry.
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{Model, PhysicalSize, Rgb8Pixel, SharedPixelBuffer};
use std::io::Write;

struct HeadlessPlatform {
    first_surface: Rc<MinimalSoftwareWindow>,
    first_adapter_requested: std::cell::Cell<bool>,
}
impl Platform for HeadlessPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        if self.first_adapter_requested.replace(true) {
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
        } else {
            Ok(self.first_surface.clone())
        }
    }
}

/// Pixel density of the headless snapshots, 1 by default. `VNOX_UI_SNAPSHOT_SCALE=2` renders
/// the 1280x800 window at 2560x1600 for crisp screenshots.
fn snapshot_scale() -> u32 {
    std::env::var("VNOX_UI_SNAPSHOT_SCALE")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .map_or(1, |value| value.clamp(1, 4))
}

fn render(window: &MainWindow, surface: &MinimalSoftwareWindow, name: &str) {
    window.window().request_redraw();
    let size = window.window().size();
    let (width, height) = (size.width, size.height);
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(width, height);
    assert!(surface.draw_if_needed(|renderer| {
        renderer.render(pixels.make_mut_slice(), width as usize);
    }));
    if let Some(directory) = std::env::var_os("VNOX_UI_SNAPSHOT_DIR") {
        std::fs::create_dir_all(&directory).unwrap();
        let mut file =
            std::fs::File::create(std::path::PathBuf::from(directory).join(format!("{name}.ppm")))
                .unwrap();
        write!(file, "P6\n{width} {height}\n255\n").unwrap();
        file.write_all(pixels.as_bytes()).unwrap();
    }
}

/// Moves to `(x, y)` and performs one complete left click, as a real pointer would.
fn click(window: &MainWindow, x: f32, y: f32) {
    let position = slint::LogicalPosition::new(x, y);
    window
        .window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    window.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    window
        .window()
        .dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
}

/// Different component roots own independent instances of the same Theme global.
/// Only the two main Theme fields touched here are restored before the smoke test continues.
fn assert_theme_globals_are_independent(main: &MainWindow) {
    use ui::slint::{ScreenShareWindow, ScreenViewerWindow, Theme, UnlockWindow, WebhookWindow};

    let other_main = MainWindow::new().unwrap();
    // SessionState properties belong to their component root.
    {
        let own = main.global::<ui::slint::SessionState>();
        let other = other_main.global::<ui::slint::SessionState>();
        let saved = own.get_account_name();
        let other_saved = other.get_account_name();
        own.set_account_name("first root".into());
        assert_eq!(other.get_account_name(), other_saved);
        other.set_account_name("second root".into());
        assert_eq!(own.get_account_name(), "first root");
        assert_eq!(other.get_account_name(), "second root");
        own.set_account_name(saved);
        other.set_account_name(other_saved);
    }
    // NavState properties belong to their component root.
    {
        let own = main.global::<ui::slint::NavState>();
        let other = other_main.global::<ui::slint::NavState>();
        let saved = own.get_active_channel_id();
        let other_saved = other.get_active_channel_id();
        own.set_active_channel_id("first root".into());
        assert_eq!(other.get_active_channel_id(), other_saved);
        other.set_active_channel_id("second root".into());
        assert_eq!(own.get_active_channel_id(), "first root");
        assert_eq!(other.get_active_channel_id(), "second root");
        own.set_active_channel_id(saved);
        other.set_active_channel_id(other_saved);
    }
    // ChatState properties belong to their component root.
    {
        let own = main.global::<ui::slint::ChatState>();
        let other = other_main.global::<ui::slint::ChatState>();
        let saved = own.get_input_text();
        let other_saved = other.get_input_text();
        own.set_input_text("first root".into());
        assert_eq!(other.get_input_text(), other_saved);
        other.set_input_text("second root".into());
        assert_eq!(own.get_input_text(), "first root");
        assert_eq!(other.get_input_text(), "second root");
        own.set_input_text(saved);
        other.set_input_text(other_saved);
    }
    // HomeState properties belong to their component root.
    {
        let own = main.global::<ui::slint::HomeState>();
        let other = other_main.global::<ui::slint::HomeState>();
        let saved = own.get_add_friend_input();
        let other_saved = other.get_add_friend_input();
        own.set_add_friend_input("first root".into());
        assert_eq!(other.get_add_friend_input(), other_saved);
        other.set_add_friend_input("second root".into());
        assert_eq!(own.get_add_friend_input(), "first root");
        assert_eq!(other.get_add_friend_input(), "second root");
        own.set_add_friend_input(saved);
        other.set_add_friend_input(other_saved);
    }
    // VoiceState properties belong to their component root.
    {
        let own = main.global::<ui::slint::VoiceState>();
        let other = other_main.global::<ui::slint::VoiceState>();
        let saved = own.get_voice_channel_name();
        let other_saved = other.get_voice_channel_name();
        own.set_voice_channel_name("first root".into());
        assert_eq!(other.get_voice_channel_name(), other_saved);
        other.set_voice_channel_name("second root".into());
        assert_eq!(own.get_voice_channel_name(), "first root");
        assert_eq!(other.get_voice_channel_name(), "second root");
        own.set_voice_channel_name(saved);
        other.set_voice_channel_name(other_saved);
    }
    // SettingsState properties belong to their component root.
    {
        let own = main.global::<ui::slint::SettingsState>();
        let other = other_main.global::<ui::slint::SettingsState>();
        let saved = own.get_theme_css();
        let other_saved = other.get_theme_css();
        own.set_theme_css("first root".into());
        assert_eq!(other.get_theme_css(), other_saved);
        other.set_theme_css("second root".into());
        assert_eq!(own.get_theme_css(), "first root");
        assert_eq!(other.get_theme_css(), "second root");
        own.set_theme_css(saved);
        other.set_theme_css(other_saved);
    }
    let webhook = WebhookWindow::new().unwrap();
    let share = ScreenShareWindow::new().unwrap();
    let viewer = ScreenViewerWindow::new().unwrap();
    let unlock = UnlockWindow::new().unwrap();

    macro_rules! theme_pair {
        ($root:expr) => {{
            let theme = $root.global::<Theme>();
            (theme.get_bg_base(), theme.get_font_size())
        }};
    }
    macro_rules! populate {
        ($root:expr, $value:expr) => {{
            let theme = $root.global::<Theme>();
            let (background, font_size) = $value;
            theme.set_bg_base(background);
            theme.set_font_size(font_size);
        }};
    }
    macro_rules! snapshot {
        () => {
            [
                theme_pair!(main),
                theme_pair!(other_main),
                theme_pair!(webhook),
                theme_pair!(share),
                theme_pair!(viewer),
                theme_pair!(unlock),
            ]
        };
    }

    let saved_main = theme_pair!(main);
    let mut expected = std::array::from_fn::<_, 6, _>(|index| {
        (
            slint::Color::from_rgb_u8(31 + index as u8, 71, 113),
            13.0 + index as f32,
        )
    });
    populate!(main, expected[0]);
    populate!(other_main, expected[1]);
    populate!(webhook, expected[2]);
    populate!(share, expected[3]);
    populate!(viewer, expected[4]);
    populate!(unlock, expected[5]);
    assert_eq!(
        snapshot!(),
        expected,
        "each root retains its own Theme values"
    );

    // Mutating the original main root cannot change any independently populated root.
    expected[0] = (slint::Color::from_rgb_u8(211, 37, 59), 21.0);
    populate!(main, expected[0]);
    assert_eq!(
        snapshot!(),
        expected,
        "main Theme changes must stay in main"
    );

    // Use the existing public production population entry point, without wiring controllers.
    let preferences = ui::appearance::AppearancePreferences {
        mode: "dark".into(),
        font_size: 19.0,
        ..ui::appearance::AppearancePreferences::default()
    };
    let resolved = preferences.resolve().unwrap();
    ui::appearance::bindings_restore(&other_main, &preferences);
    expected[1] = (resolved.colors[0].color(), resolved.font_size);
    assert_eq!(
        snapshot!(),
        expected,
        "main appearance restore is root-local"
    );

    let mut unlock_theme = ui::appearance::ThemeSpec::builtin("light");
    unlock_theme.font_size = 20.0;
    ui::appearance::apply_unlock(&unlock, &unlock_theme);
    expected[5] = (unlock_theme.colors[0].color(), unlock_theme.font_size);
    assert_eq!(
        snapshot!(),
        expected,
        "unlock appearance population is root-local"
    );

    // Each remaining root can be populated again without affecting any other root.
    expected[2] = (slint::Color::from_rgb_u8(47, 149, 83), 14.0);
    populate!(webhook, expected[2]);
    assert_eq!(
        snapshot!(),
        expected,
        "webhook Theme mutation is root-local"
    );
    expected[3] = (slint::Color::from_rgb_u8(53, 97, 173), 15.0);
    populate!(share, expected[3]);
    assert_eq!(snapshot!(), expected, "share Theme mutation is root-local");
    expected[4] = (slint::Color::from_rgb_u8(151, 67, 179), 16.0);
    populate!(viewer, expected[4]);
    assert_eq!(snapshot!(), expected, "viewer Theme mutation is root-local");

    populate!(main, saved_main);
    assert_eq!(theme_pair!(main), saved_main);
}
