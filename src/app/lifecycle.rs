use super::AppState;
use super::bindings::{sync_device_models, wire_signals};
use super::tick;
use crate::ui;
use crate::ui::slint::MainWindow;
use crate::ui::state::UiState;
use anyhow::Result;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};
use tracing::info;
use tracing_subscriber::EnvFilter;
use vnox_client::{crypto::identity, net};

pub(crate) fn run() -> Result<()> {
    vnox_client::fonts::initialize()?;
    ui::i18n::initialize();
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,wgpu=warn,wgpu_hal=warn,naga=warn"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let Some(identity) = load_identity()? else {
        return Ok(());
    };
    info!("identity: {}", identity.short_id());

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let _guard = rt.enter();

    let net = net::spawn(identity.clone());

    let state = Rc::new(RefCell::new(AppState {
        audio_shutdown: None,
        microphone_test: None,
        device_refresh: Default::default(),
        webhooks: None,
        connection_generation: 0,
        identity,
        net,
        ui: UiState::default(),
        audio: None,
        voice_channel: None,
        last_pipeline_config: None,
    }));

    {
        let mut s = state.borrow_mut();
        crate::ui::settings::preferences::load(&mut s.ui);
        crate::ui::dialogs::connect::load(&mut s.ui);
        s.ui.appearance = crate::ui::appearance::AppearancePreferences::load();
        s.ui.vault_enabled = identity::is_vault_encrypted();
        let user_id = s.identity.pubkey_hex.clone();
        let nickname = s.identity.nickname.clone();
        s.ui.user_names.insert(user_id, nickname);
    }
    let window = MainWindow::new()?;
    window
        .global::<crate::ui::slint::SessionState>()
        .set_address_input(state.borrow().ui.connect_input.as_str().into());
    sync_device_models(&window, &state.borrow().ui);

    let webhook_net = state.borrow().net.clone();
    state.borrow_mut().webhooks = Some(Rc::new(ui::dialogs::webhooks::WebhookUi::new(Rc::new(
        move |command| {
            let net = webhook_net.clone();
            tokio::spawn(async move {
                net.send(command).await;
            });
        },
    ))?));
    wire_signals(&window, &state);
    ui::forum::wire(&window, &state);
    let _account_timer = ui::dialogs::auth::wire(&window, &state);
    ui::voice::share::wire(&window, &state)?;
    ui::chat::media::runtime::wire(&window, &state);
    let _update_timer = ui::platform::update::updater::wire(&window, &state);

    let timer = slint::Timer::default();
    tick::start(&timer, &window, &state);

    window.run()?;
    Ok(())
}

fn load_identity() -> Result<Option<identity::Identity>> {
    match identity::load_or_generate() {
        Ok(identity) => Ok(Some(identity)),
        Err(error) if error.downcast_ref::<identity::LoadError>().is_some() => {
            let dialog = crate::ui::slint::UnlockWindow::new()?;
            let appearance = crate::ui::appearance::AppearancePreferences::load();
            if let Ok(spec) = appearance.resolve() {
                crate::ui::appearance::apply_unlock(&dialog, &spec);
            }
            ui::i18n::set_language(ui::i18n::current());
            let unlocked = Rc::new(RefCell::new(None));
            let result = unlocked.clone();
            let weak = dialog.as_weak();
            dialog.on_unlock(move |passphrase| {
                if let Some(dialog) = weak.upgrade() {
                    match identity::load_with_passphrase(passphrase.as_str()) {
                        Ok(identity) => {
                            *result.borrow_mut() = Some(identity);
                            let _ = dialog.hide();
                        }
                        Err(_) => dialog.set_error(
                            crate::ui::i18n::text(
                                "Could not unlock your profile. Check your passphrase.",
                            )
                            .into(),
                        ),
                    }
                }
            });
            dialog.run()?;
            let identity = unlocked.borrow_mut().take();
            Ok(identity)
        }
        Err(error) => Err(error),
    }
}
