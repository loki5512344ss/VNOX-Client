use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use slint::ComponentHandle;

use crate::AppState;
use crate::ui::avatar::CropSource;
use crate::ui::slint::MainWindow;

use super::{CropContext, crop_context, discard_crop, mutation::mutate_central, sync_crop};
pub(super) fn wire(
    window: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    persist: bool,
    pending: &Rc<RefCell<Option<CropSource>>>,
    busy: Rc<Cell<bool>>,
    crop_owner: &Rc<RefCell<Option<CropContext>>>,
    path: PathBuf,
) {
    {
        let weak = window.as_weak();
        let pending = pending.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_avatar_crop_moved(move |x, y| {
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
        window
            .global::<crate::ui::slint::SessionState>()
            .on_avatar_zoom_changed(move |zoom| {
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
        window
            .global::<crate::ui::slint::SessionState>()
            .on_confirm_avatar(move || {
                if busy.get() {
                    return;
                }
                if let Some(window) = weak.upgrade() {
                    if crop_owner.borrow().as_ref() != Some(&crop_context(&state.borrow())) {
                        discard_crop(&window, &pending);
                        window
                            .global::<crate::ui::slint::SessionState>()
                            .set_avatar_error(
                                crate::ui::i18n::text("Account changed. Choose your photo again.")
                                    .into(),
                            );
                        return;
                    }
                    if window
                        .global::<crate::ui::slint::SessionState>()
                        .get_account_authenticated()
                    {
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
                                window
                                    .global::<crate::ui::slint::SessionState>()
                                    .set_own_avatar(image);
                                window
                                    .global::<crate::ui::slint::SessionState>()
                                    .set_has_avatar(true);
                                window
                                    .global::<crate::ui::slint::SessionState>()
                                    .set_avatar_error("".into());
                                discard_crop(&window, &pending);
                            }
                            Err(error) => window
                                .global::<crate::ui::slint::SessionState>()
                                .set_avatar_error(error.into()),
                        }
                    }
                }
            });
    }
    {
        let weak = window.as_weak();
        let pending = pending.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_cancel_avatar(move || {
                if let Some(window) = weak.upgrade() {
                    discard_crop(&window, &pending);
                    window
                        .global::<crate::ui::slint::SessionState>()
                        .set_avatar_error("".into());
                }
            });
    }
    {
        let weak = window.as_weak();
        let state = state.clone();
        let pending = pending.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_remove_avatar(move || {
                if busy.get() {
                    return;
                }
                if let Some(window) = weak.upgrade()
                    && window
                        .global::<crate::ui::slint::SessionState>()
                        .get_account_authenticated()
                {
                    mutate_central(&window, &state, &pending, &busy, None);
                    return;
                }
                if let Some(window) = weak.upgrade() {
                    if persist
                        && let Err(error) = std::fs::remove_file(&path)
                        && error.kind() != std::io::ErrorKind::NotFound
                    {
                        window
                            .global::<crate::ui::slint::SessionState>()
                            .set_avatar_error(
                                crate::ui::i18n::format(
                                    "Could not remove photo: {error}",
                                    &[("error", error.to_string())],
                                )
                                .into(),
                            );
                        return;
                    }
                    window
                        .global::<crate::ui::slint::SessionState>()
                        .set_own_avatar(slint::Image::default());
                    window
                        .global::<crate::ui::slint::SessionState>()
                        .set_has_avatar(false);
                    window
                        .global::<crate::ui::slint::SessionState>()
                        .set_avatar_error("".into());
                }
            });
    }
}
