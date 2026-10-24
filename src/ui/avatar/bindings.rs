use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use sha2::{Digest, Sha256};
use slint::ComponentHandle;

use super::CropSource;
use crate::AppState;
use crate::ui::slint::MainWindow;

fn avatar_path(identity: &str) -> PathBuf {
    // Scope local photos by account; never place untrusted identity text in a path.
    let name = hex::encode(Sha256::digest(identity.as_bytes()));
    dirs::config_dir()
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
    let path = avatar_path(&state.borrow().identity.pubkey_hex);
    if persist && path.exists() {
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
        window.on_choose_avatar(move || {
            let weak = weak.clone();
            let pending = pending.clone();
            if let Some(window) = weak.upgrade() {
                window.set_avatar_error("".into());
            }
            let task_window = weak.clone();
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
                    return;
                };
                let path = file.path().to_owned();
                let result = tokio::task::spawn_blocking(move || CropSource::load(&path)).await;
                if let Some(window) = task_window.upgrade() {
                    match result {
                        Ok(Ok(source)) => begin_crop(&window, &pending, source),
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
        window.on_confirm_avatar(move || {
            if let Some(window) = weak.upgrade() {
                let result = {
                    let source = pending.borrow();
                    source.as_ref().map(|source| {
                        if persist {
                            source.save_to(&path)
                        } else {
                            Ok(source.cropped_ui_image())
                        }
                    })
                };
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
        window.on_remove_avatar(move || {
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
