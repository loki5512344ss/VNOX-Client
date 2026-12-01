use super::{NetEvent, PID_USER_JOIN, UserJoinPayload, handle, mpsc};

use prost::Message;

#[tokio::test]
async fn central_account_profile_reaches_client_join_event() {
    let (tx, mut rx) = mpsc::channel(1);
    let message = UserJoinPayload {
        channel_id: "general".into(),
        user_id: "device-key".into(),
        nickname: "Central Name".into(),
        account_id: "account-id".into(),
        avatar_url: "/v1/avatars/default/account-id".into(),
    };
    handle(PID_USER_JOIN, &message.encode_to_vec(), &tx)
        .await
        .unwrap();
    match rx.recv().await.unwrap() {
        NetEvent::UserJoin {
            user_id,
            account_id,
            avatar_url,
            nickname,
            ..
        } => {
            assert_eq!(user_id, "device-key");
            assert_eq!(account_id, "account-id");
            assert_eq!(nickname, "Central Name");
            assert_eq!(avatar_url, "/v1/avatars/default/account-id");
        }
        other => panic!("unexpected {other:?}"),
    }
}
