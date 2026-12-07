use crate::ui::state::UiState;
use slint::ComponentHandle;
type MainWindow = crate::ui::slint::MainWindow;
use crate::ui::app::bridge::model::initials;
pub(in crate::ui) mod model;
use crate::ui::{
    chat::model::sync_chat, dialogs::connect::model::sync_connect, home::model::sync_friends,
    nav::model::sync_sidebar, settings::model::sync_settings, voice::model::sync_voice,
};
pub(crate) fn sync_ui(
    window: &MainWindow,
    state: &UiState,
    own_user_id: &str,
    own_nickname: &str,
    own_pubkey: &str,
) {
    crate::ui::forum::sync(window, state, own_user_id);
    if let Some(account) = &state.central_account {
        if window
            .global::<crate::ui::slint::SessionState>()
            .get_profile_display_name()
            == window
                .global::<crate::ui::slint::SessionState>()
                .get_account_name()
        {
            window
                .global::<crate::ui::slint::SessionState>()
                .set_profile_display_name(account.display_name.clone().into());
        }
        window
            .global::<crate::ui::slint::SessionState>()
            .set_account_name(account.display_name.clone().into());
        window
            .global::<crate::ui::slint::SessionState>()
            .set_profile_initials(initials(&account.display_name));
        let image = crate::ui::avatar::central::image(
            &state
                .avatar_path_for(own_user_id, own_user_id)
                .unwrap_or_default(),
        );
        window
            .global::<crate::ui::slint::SessionState>()
            .set_has_avatar(image.size().width > 0);
        window
            .global::<crate::ui::slint::SessionState>()
            .set_own_avatar(image);
    }
    let own_nickname = state
        .central_account
        .as_ref()
        .map(|account| account.display_name.as_str())
        .unwrap_or(own_nickname);
    sync_sidebar(window, state, own_nickname, own_user_id);
    sync_chat(window, state, own_user_id);
    sync_friends(window, state);
    sync_voice(window, state, own_user_id);
    sync_connect(window, state);
    sync_settings(window, state, own_pubkey);
}
