use super::{NetCommand, command_for_session};

#[test]
fn admin_mutations_survive_only_the_session_that_prepared_them() {
    for current in ["original-session", "new-session-after-switch"] {
        let commands = [
            NetCommand::ChannelCreate {
                channel_id: "global".into(),
                channel_name: "Global".into(),
                kind: "text".into(),
                guild_id: None,
                parent_id: None,
                position: 0,
            },
            NetCommand::ChannelEdit {
                channel_id: "global".into(),
                channel_name: "Renamed".into(),
                parent_id: None,
                position: None,
            },
            NetCommand::ChannelDelete {
                channel_id: "global".into(),
            },
        ];
        for command in commands {
            let command = NetCommand::ForSession {
                session_id: "original-session".into(),
                command: Box::new(command),
            };
            assert_eq!(
                command_for_session(command, current).is_some(),
                current == "original-session"
            );
        }
    }
    let command = NetCommand::ForSession {
        session_id: "original-session".into(),
        command: Box::new(NetCommand::Connect {
            address: "another-node".into(),
            auto_reconnect: true,
        }),
    };
    assert!(command_for_session(command, "original-session").is_none());
}
