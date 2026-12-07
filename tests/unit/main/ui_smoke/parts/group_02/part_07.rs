fn forum_navigation(
    window: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    surface: &MinimalSoftwareWindow,
    sync: &impl Fn(),
) {
    // Categories and forums are navigation only: they never request voice membership.
    {
        let mut s = state.borrow_mut();
        for (id, kind) in [("cat", "category"), ("forum", "forum"), ("odd", "unknown")] {
            s.ui.channels.push(ui::state::Channel {
                id: id.into(),
                name: id.into(),
                kind: kind.into(),
                guild_id: None,
                parent_id: None,
                position: 0,
                members: vec![],
            });
        }
    }
    let mic_before = state.borrow().ui.mic_enabled;
    for id in ["cat", "forum", "odd"] {
        window
            .global::<crate::ui::slint::NavState>()
            .invoke_channel_selected(id.into());
        let s = state.borrow();
        assert!(
            s.ui.pending_voice_join.is_none(),
            "{id} must not join voice"
        );
        assert!(!s.ui.showing_voice);
        assert_eq!(s.ui.mic_enabled, mic_before);
    }
    // Forum screens: real topic list, create form and an open topic with replies.
    {
        let mut s = state.borrow_mut();
        s.ui.active_channel = Some("forum".into());
        s.ui.active_guild_id = None;
        s.ui.browsing_dms = false;
        s.ui.showing_voice = false;
        s.ui.forum = ui::forum::ForumState::with_support(true);
        s.ui.forum.channel_id = Some("forum".into());
        s.ui.forum.joined = true;
        let author = |name: &str| crate::proto::wire::MemberInfo {
            user_id: format!("u-{name}"),
            nickname: name.into(),
            ..Default::default()
        };
        s.ui.forum.topics = (1..=3)
            .map(|i| crate::proto::wire::ForumTopic {
                topic_id: format!("t{i}"),
                channel_id: "forum".into(),
                title: format!("Тема {i}: как настроить сервер"),
                author: Some(author("Локи")),
                created_at: 1_700_000_000_000,
                updated_at: 1_700_000_000_000,
                reply_count: i,
            })
            .collect();
    }
    sync();
    assert!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_show_forum()
    );
    render(window, surface, "forum-topics");
    {
        let mut s = state.borrow_mut();
        s.ui.forum.create();
        s.ui.forum.edit_title("Новая тема".into());
        s.ui.forum.edit_body("Первое сообщение темы.".into());
    }
    sync();
    assert!(
        window
            .global::<crate::ui::slint::ChatState>()
            .get_forum_creating()
    );
    render(window, surface, "forum-create");
    {
        let mut s = state.borrow_mut();
        s.ui.forum.creating = false;
        s.ui.forum.topic_id = Some("t2".into());
        s.ui.forum.posts = (1..=2)
            .map(|i| crate::proto::wire::ForumPost {
                message: Some(crate::proto::wire::ChatMessage {
                    message_id: format!("m{i}"),
                    sender_id: "u-Локи".into(),
                    content: format!("Ответ номер {i} в теме."),
                    timestamp: 1_700_000_000_000,
                    ..Default::default()
                }),
                author: Some(crate::proto::wire::MemberInfo {
                    user_id: "u-Локи".into(),
                    nickname: "Локи".into(),
                    ..Default::default()
                }),
                topic_id: "t2".into(),
                ordinal: i,
            })
            .collect();
    }
    sync();
    render(window, surface, "forum-topic-open");
}
