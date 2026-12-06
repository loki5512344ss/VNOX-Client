use std::cell::{Cell, RefCell};
use std::rc::Rc;

use slint::ComponentHandle;

use crate::AppState;
use crate::ui::avatar::CropSource;
use crate::ui::slint::MainWindow;

use super::discard_crop;
pub(super) fn mutate_central(
    window: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    pending: &Rc<RefCell<Option<CropSource>>>,
    busy: &Rc<Cell<bool>>,
    picture: Option<image::DynamicImage>,
) {
    if busy.replace(true) {
        return;
    }
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_saving(true);
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_error("".into());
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
        let still_current = window
            .global::<crate::ui::slint::SessionState>()
            .get_account_authenticated()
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
        window
            .global::<crate::ui::slint::SessionState>()
            .set_avatar_saving(false);
        match result {
            Ok(Ok(user)) => {
                crate::ui::dialogs::auth::apply_profile(&window, &mut state.borrow_mut(), user);
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_avatar_error("".into());
                discard_crop(&window, &pending);
            }
            Ok(Err(error)) => window
                .global::<crate::ui::slint::SessionState>()
                .set_avatar_error(crate::ui::i18n::text(&error.to_string()).into()),
            Err(_) => window
                .global::<crate::ui::slint::SessionState>()
                .set_avatar_error(crate::ui::i18n::text("Could not save photo. Try again.").into()),
        }
    });
    if result.is_err() {
        busy.set(false);
        if let Some(window) = weak.upgrade() {
            window
                .global::<crate::ui::slint::SessionState>()
                .set_avatar_saving(false);
            window
                .global::<crate::ui::slint::SessionState>()
                .set_avatar_error(crate::ui::i18n::text("Could not save photo. Try again.").into());
        }
    }
}
