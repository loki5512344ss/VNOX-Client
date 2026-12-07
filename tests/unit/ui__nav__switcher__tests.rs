use super::{SwitchCandidate, SwitchTarget, moved_selection, search};

fn candidate(key: &str, label: &str, target: SwitchTarget) -> SwitchCandidate {
    SwitchCandidate {
        key: key.into(),
        label: label.into(),
        context: String::new(),
        target,
    }
}

fn fixtures() -> Vec<SwitchCandidate> {
    vec![
        candidate(
            "text",
            "Общий",
            SwitchTarget::Channel {
                guild_id: None,
                channel_id: "general".into(),
            },
        ),
        candidate(
            "voice",
            "Общая",
            SwitchTarget::Voice {
                guild_id: None,
                channel_id: "voice-room".into(),
            },
        ),
        candidate("dm", "Миша", SwitchTarget::Dm("olm:peer".into())),
        candidate(
            "person",
            "Михаил",
            SwitchTarget::Person("peer-account".into()),
        ),
        candidate("friends", "Друзья", SwitchTarget::Friends),
        candidate("settings", "Настройки", SwitchTarget::Settings),
        candidate("connect", "Подключиться к узлу", SwitchTarget::ConnectNode),
    ]
}

fn keys(values: Vec<SwitchCandidate>) -> Vec<String> {
    values.into_iter().map(|row| row.key).collect()
}

#[test]
fn wave2_switcher_channel_prefix_excludes_voice_and_people() {
    assert_eq!(keys(search(&fixtures(), &[], "#общ")), ["text"]);
}

#[test]
fn wave2_switcher_people_prefix_finds_both_open_dm_and_new_people() {
    assert_eq!(keys(search(&fixtures(), &[], "@ми")), ["dm", "person"]);
}

#[test]
fn wave2_switcher_action_prefix_excludes_matching_channel_labels() {
    let mut values = fixtures();
    values.push(candidate(
        "named-channel",
        "Настройки",
        SwitchTarget::Channel {
            guild_id: None,
            channel_id: "settings-room".into(),
        },
    ));
    assert_eq!(keys(search(&values, &[], ">настрой")), ["settings"]);
}

#[test]
fn wave2_switcher_fuzzy_unicode_search_is_case_insensitive() {
    assert_eq!(keys(search(&fixtures(), &[], "ОЩЙ")), ["text"]);
    assert!(search(&fixtures(), &[], "no such destination").is_empty());
}

#[test]
fn wave2_switcher_exact_then_substring_then_subsequence_with_stable_ties() {
    let values = vec![
        candidate("fuzzy", "a long b", SwitchTarget::Person("one".into())),
        candidate("substring-one", "cab", SwitchTarget::Person("two".into())),
        candidate("exact", "ab", SwitchTarget::Person("three".into())),
        candidate("substring-two", "abc", SwitchTarget::Person("four".into())),
    ];
    assert_eq!(
        keys(search(&values, &[], "ab")),
        ["exact", "substring-one", "substring-two", "fuzzy"]
    );
}

#[test]
fn wave2_switcher_empty_query_keeps_recent_order_skips_stale_and_deduplicates() {
    let recent = ["missing", "dm", "text", "dm", "voice"].map(String::from);
    let result = keys(search(&fixtures(), &recent, ""));
    assert_eq!(&result[..3], ["dm", "text", "voice"]);
    assert_eq!(result.iter().filter(|key| key.as_str() == "dm").count(), 1);
    assert!(!result.iter().any(|key| key == "missing"));
    assert!(result.iter().any(|key| key == "settings"));
    assert!(result.iter().any(|key| key == "connect"));
}

#[test]
fn wave2_switcher_empty_query_limits_recents_to_six_without_hiding_actions() {
    let mut values = fixtures();
    for number in 0..8 {
        values.push(candidate(
            &format!("p{number}"),
            "Person",
            SwitchTarget::Person(number.to_string()),
        ));
    }
    let recent: Vec<String> = (0..8).map(|number| format!("p{number}")).collect();
    let result = keys(search(&values, &recent, ""));
    assert_eq!(&result[..6], ["p0", "p1", "p2", "p3", "p4", "p5"]);
    assert!(!result.iter().any(|key| key == "p6" || key == "p7"));
    assert!(result.iter().any(|key| key == "settings"));
}

#[test]
fn wave2_switcher_keyboard_selection_wraps_and_handles_no_results() {
    for (current, delta, len, expected) in [
        (0, -1, 3, 2),
        (2, 1, 3, 0),
        (1, 1, 3, 2),
        (0, -4, 3, 2),
        (0, 4, 3, 1),
        (0, 1, 0, 0),
        (7, -1, 0, 0),
        (0, 1, 1, 0),
    ] {
        assert_eq!(moved_selection(current, delta, len), expected);
    }
}
