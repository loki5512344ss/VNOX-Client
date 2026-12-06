use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use sha2::{Digest, Sha256};
use slint::ComponentHandle;
use vnox_client::util::{encoding::hex, platform::paths};

use super::CropSource;
use crate::AppState;
use crate::ui::slint::MainWindow;

fn crop_context(state: &AppState) -> (String, Option<String>, u64) {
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
    window.set_avatar_zoom(source.zoom);
    window.set_avatar_offset_x(source.offset_x);
    window.set_avatar_offset_y(source.offset_y);
}

fn begin_crop(window: &MainWindow, pending: &Rc<RefCell<Option<CropSource>>>, source: CropSource) {
    window.set_avatar_source(source.ui_image());
    window.set_avatar_source_width(source.width() as f32);
    window.set_avatar_source_height(source.height() as f32);
    sync_crop(window, &source);
    window.set_avatar_error("".into());
    *pending.borrow_mut() = Some(source);
    window.set_avatar_crop_open(true);
}

fn discard_crop(window: &MainWindow, pending: &Rc<RefCell<Option<CropSource>>>) {
    window.set_avatar_crop_open(false);
    window.set_avatar_source(slint::Image::default());
    *pending.borrow_mut() = None;
}

pub fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>, persist: bool) {
    let pending = Rc::new(RefCell::new(None::<CropSource>));
    let busy = Rc::new(Cell::new(false));
    let crop_owner = Rc::new(RefCell::new(None));
    let path = avatar_path(&state.borrow().identity.pubkey_hex);
    if persist && !window.get_account_authenticated() && path.exists() {
        match CropSource::load(&path) {
            Ok(source) => {
                window.set_own_avatar(source.ui_image());
                window.set_has_avatar(true);
            }
            Err(error) => window.set_avatar_error(error.into()),
        }
    }
    {
        let weak = window.as_weak();
        let pending = pending.clone();
        let busy = busy.clone();
        let state = state.clone();
        let crop_owner = crop_owner.clone();
        window.on_choose_avatar(move || {
            if busy.get() {
                return;
            }
            let weak = weak.clone();
            let pending = pending.clone();
            if let Some(window) = weak.upgrade() {
                window.set_avatar_error("".into());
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
                        Ok(Err(error)) => window.set_avatar_error(error.into()),
                        Err(_) => window.set_avatar_error(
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
                window.set_avatar_error(
                    crate::ui::i18n::text("The file picker is unavailable in this environment.")
                        .into(),
                );
            }
        });
    }
    {
        let weak = window.as_weak();
        let pending = pending.clone();
        window.on_avatar_crop_moved(move |x, y| {
            if let Some(window) = weak.upgrade()
                && let Some(source) = pending.borrow_mut().as_mut()
            {
                source.adjust(source.zoom, x, y);
                sync_crop(&window, source);
            }
        });
    }
    {
        let weak = window.as_weak();
        let pending = pending.clone();
        window.on_avatar_zoom_changed(move |zoom| {
            if let Some(window) = weak.upgrade()
                && let Some(source) = pending.borrow_mut().as_mut()
            {
                source.adjust(zoom, source.offset_x, source.offset_y);
                sync_crop(&window, source);
            }
        });
    }
    {
        let weak = window.as_weak();
        let pending = pending.clone();
        let path = path.clone();
        let state = state.clone();
        let busy = busy.clone();
        let crop_owner = crop_owner.clone();
        window.on_confirm_avatar(move || {
            if busy.get() {
                return;
            }
            if let Some(window) = weak.upgrade() {
                if crop_owner.borrow().as_ref() != Some(&crop_context(&state.borrow())) {
                    discard_crop(&window, &pending);
                    window.set_avatar_error(
                        crate::ui::i18n::text("Account changed. Choose your photo again.").into(),
                    );
                    return;
                }
                if window.get_account_authenticated() {
                    let picture = pending.borrow().as_ref().map(CropSource::cropped);
                    if let Some(picture) = picture {
                        mutate_central(&window, &state, &pending, &busy, Some(picture));
                    }
                    return;
                }
                let result = pending.borrow().as_ref().map(|source| {
                    if persist {
                        source.save_to(&path)
                    } else {
                        Ok(source.cropped_ui_image())
                    }
                });
                if let Some(result) = result {
                    match result {
                        Ok(image) => {
                            window.set_own_avatar(image);
                            window.set_has_avatar(true);
                            window.set_avatar_error("".into());
                            discard_crop(&window, &pending);
                        }
                        Err(error) => window.set_avatar_error(error.into()),
                    }
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        let pending = pending.clone();
        window.on_cancel_avatar(move || {
            if let Some(window) = weak.upgrade() {
                discard_crop(&window, &pending);
                window.set_avatar_error("".into());
            }
        });
    }
    {
        let weak = window.as_weak();
        let state = state.clone();
        let pending = pending.clone();
        window.on_remove_avatar(move || {
            if busy.get() {
                return;
            }
            if let Some(window) = weak.upgrade()
                && window.get_account_authenticated()
            {
                mutate_central(&window, &state, &pending, &busy, None);
                return;
            }
            if let Some(window) = weak.upgrade() {
                if persist
                    && let Err(error) = std::fs::remove_file(&path)
                    && error.kind() != std::io::ErrorKind::NotFound
                {
                    window.set_avatar_error(
                        crate::ui::i18n::format(
                            "Could not remove photo: {error}",
                            &[("error", error.to_string())],
                        )
                        .into(),
                    );
                    return;
                }
                window.set_own_avatar(slint::Image::default());
                window.set_has_avatar(false);
                window.set_avatar_error("".into());
            }
        });
    }
}

fn mutate_central(
    window: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    pending: &Rc<RefCell<Option<CropSource>>>,
    busy: &Rc<Cell<bool>>,
    picture: Option<image::DynamicImage>,
) {
    if busy.replace(true) {
        return;
    }
    window.set_avatar_saving(true);
    window.set_avatar_error("".into());
    let weak = window.as_weak();
    let state = state.clone();
    let pending = pending.clone();
    let busy = busy.clone();
    let identity = state.borrow().identity.clone();
    let account_id = state
        .borrow()
        .ui
        .central_account
        .as_ref()
        .map(|account| account.user_id.clone());
    let request_identity = identity.clone();
    let epoch = crate::net::account::enrollment_epoch();
    let task_busy = busy.clone();
    let task_window = weak.clone();
    let result = slint::spawn_local(async move {
        let result = tokio::spawn(async move {
            let png = if let Some(picture) = picture {
                Some(
                    tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
                        let mut output = std::io::Cursor::new(Vec::new());
                        picture.write_to(&mut output, image::ImageFormat::Png)?;
                        Ok(output.into_inner())
                    })
                    .await??,
                )
            } else {
                None
            };
            crate::net::account::set_avatar(&request_identity, png, epoch).await
        })
        .await;
        task_busy.set(false);
        let Some(window) = task_window.upgrade() else {
            return;
        };
        let still_current = window.get_account_authenticated()
            && epoch == crate::net::account::enrollment_epoch()
            && state.borrow().identity.pubkey_hex == identity.pubkey_hex
            && state
                .borrow()
                .ui
                .central_account
                .as_ref()
                .map(|account| &account.user_id)
                == account_id.as_ref();
        if !still_current {
            return;
        }
        window.set_avatar_saving(false);
        match result {
            Ok(Ok(user)) => {
                crate::ui::account::apply_profile(&window, &mut state.borrow_mut(), user);
                window.set_avatar_error("".into());
                discard_crop(&window, &pending);
            }
            Ok(Err(error)) => {
                window.set_avatar_error(crate::ui::i18n::text(&error.to_string()).into())
            }
            Err(_) => window
                .set_avatar_error(crate::ui::i18n::text("Could not save photo. Try again.").into()),
        }
    });
    if result.is_err() {
        busy.set(false);
        if let Some(window) = weak.upgrade() {
            window.set_avatar_saving(false);
            window
                .set_avatar_error(crate::ui::i18n::text("Could not save photo. Try again.").into());
        }
    }
}
