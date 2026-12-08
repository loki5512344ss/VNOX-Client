use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use sha2::{Digest, Sha256};
use slint::ComponentHandle;
use vnox_client::util::{encoding::hex, platform::paths};

use crate::AppState;
use crate::ui::avatar::CropSource;
use crate::ui::slint::MainWindow;

mod edit;
mod mutation;
type CropContext = (String, Option<String>, u64);

fn crop_context(state: &AppState) -> CropContext {
    (
        state.identity.pubkey_hex.clone(),
        state
            .ui
            .central_account
            .as_ref()
            .map(|user| user.user_id.clone()),
        crate::net::account::enrollment_epoch(),
    )
}

fn avatar_path(identity: &str) -> PathBuf {
    // Scope local photos by account; never place untrusted identity text in a path.
    let name = hex::encode(&Sha256::digest(identity.as_bytes()));
    paths::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("vnox/avatars")
        .join(format!("{name}.png"))
}

fn sync_crop(window: &MainWindow, source: &CropSource) {
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_zoom(source.zoom);
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_offset_x(source.offset_x);
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_offset_y(source.offset_y);
}

fn begin_crop(window: &MainWindow, pending: &Rc<RefCell<Option<CropSource>>>, source: CropSource) {
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_source(source.ui_image());
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_source_width(source.width() as f32);
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_source_height(source.height() as f32);
    sync_crop(window, &source);
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_error("".into());
    *pending.borrow_mut() = Some(source);
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_crop_open(true);
}

fn discard_crop(window: &MainWindow, pending: &Rc<RefCell<Option<CropSource>>>) {
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_crop_open(false);
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_source(slint::Image::default());
    *pending.borrow_mut() = None;
}
pub fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>, persist: bool) {
    let pending = Rc::new(RefCell::new(None::<CropSource>));
    let busy = Rc::new(Cell::new(false));
    let crop_owner = Rc::new(RefCell::new(None));
    let path = avatar_path(&state.borrow().identity.pubkey_hex);
    if persist
        && !window
            .global::<crate::ui::slint::SessionState>()
            .get_account_authenticated()
        && path.exists()
    {
        match CropSource::load(&path) {
            Ok(source) => {
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_own_avatar(source.cropped_ui_image());
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_has_avatar(true);
            }
            Err(error) => window
                .global::<crate::ui::slint::SessionState>()
                .set_avatar_error(error.into()),
        }
    }
    {
        let weak = window.as_weak();
        let pending = pending.clone();
        let busy = busy.clone();
        let state = state.clone();
        let crop_owner = crop_owner.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_choose_avatar(move || {
                if busy.get() {
                    return;
                }
                let weak = weak.clone();
                let pending = pending.clone();
                if let Some(window) = weak.upgrade() {
                    window
                        .global::<crate::ui::slint::SessionState>()
                        .set_avatar_error("".into());
                }
                let task_window = weak.clone();
                busy.set(true);
                let task_busy = busy.clone();
                let owner = crop_context(&state.borrow());
                let state = state.clone();
                let crop_owner = crop_owner.clone();
                let result = slint::spawn_local(async move {
                    let Some(file) = rfd::AsyncFileDialog::new()
                        .set_title(crate::ui::i18n::text("Choose profile photo"))
                        .add_filter(
                            crate::ui::i18n::text("Photos (PNG, JPEG, WebP)"),
                            &["png", "jpg", "jpeg", "webp"],
                        )
                        .pick_file()
                        .await
                    else {
                        task_busy.set(false);
                        return;
                    };
                    let path = file.path().to_owned();
                    let result = tokio::task::spawn_blocking(move || CropSource::load(&path)).await;
                    task_busy.set(false);
                    if let Some(window) = task_window.upgrade() {
                        match result {
                            Ok(Ok(source)) => {
                                if crop_context(&state.borrow()) != owner {
                                    return;
                                }
                                *crop_owner.borrow_mut() = Some(owner);
                                begin_crop(&window, &pending, source);
                            }
                            Ok(Err(error)) => window
                                .global::<crate::ui::slint::SessionState>()
                                .set_avatar_error(error.into()),
                            Err(_) => window
                                .global::<crate::ui::slint::SessionState>()
                                .set_avatar_error(
                                    crate::ui::i18n::text(
                                        "Could not process this photo. Try another image.",
                                    )
                                    .into(),
                                ),
                        }
                    }
                });
                if result.is_err()
                    && let Some(window) = weak.upgrade()
                {
                    busy.set(false);
                    window
                        .global::<crate::ui::slint::SessionState>()
                        .set_avatar_error(
                            crate::ui::i18n::text(
                                "The file picker is unavailable in this environment.",
                            )
                            .into(),
                        );
                }
            });
    }
    edit::wire(window, state, persist, &pending, busy, &crop_owner, path);
}
