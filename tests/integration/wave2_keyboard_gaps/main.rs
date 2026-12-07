//! Independent source regressions for remaining keyboard reachability gaps.
//! Run with rustc --test; these contracts do not prove native focus/scroll behavior.
const MAIN: &str = include_str!("../../../src/ui/slint/app/main-window.slint");
const FORUM: &str = include_str!("../../../src/ui/slint/forum/forum-panel.slint");
const PICKER: &str = include_str!("../../../src/ui/slint/chat/composer/emoji-picker.slint");

fn compact(source: &str) -> String {
    source.split_whitespace().collect()
}

#[test]
fn preview_wires_the_shared_bundled_emoji_catalog() {
    let main = compact(include_str!("../../../examples/ui_preview.rs"));
    let navigation = compact(include_str!(
        "../../../examples/ui_preview/navigation/mod.rs"
    ));
    // ui_preview owns a separate include_modules! expansion. Include the actual
    // catalog implementation against those types, as with shared keyboard code.
    // Lint attributes may appear between #[path] and the module declaration.
    let includes_emoji = |source: &str, path: &str| {
        source
            .split_once(path)
            .and_then(|(_, rest)| rest.split_once(';'))
            .is_some_and(|(declaration, _)| declaration.ends_with("modemoji"))
    };
    let shared_module = includes_emoji(&main, "#[path=\"../src/ui/emoji/mod.rs\"]")
        || includes_emoji(&navigation, "#[path=\"../../../src/ui/emoji/mod.rs\"]");
    assert!(
        shared_module,
        "preview must include src/ui/emoji/mod.rs, not a fake catalog or an unrelated generated MainWindow"
    );
    let initialized = block(&main, "fnmain(").contains("emoji::wire(&window)")
        || block(&navigation, "pubfnbind(window:").contains("emoji::wire(window)");
    assert!(
        initialized,
        "real preview startup must wire the shared emoji catalog"
    );
    let shared = compact(include_str!("../../../src/ui/emoji/mod.rs"));
    let wire = block(&shared, "pubfnwire(");
    assert!(
        wire.contains("set_shown(") && wire.contains("items(0,\"\")") && wire.contains("on_query("),
        "shared binding must initialize rows and handle search"
    );
}

fn close_brace(source: &str, open: usize) -> usize {
    let mut depth = 0;
    let mut quoted = false;
    let mut escaped = false;
    for (offset, ch) in source[open..].char_indices() {
        if !quoted {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return open + offset;
                    }
                }
                _ => {}
            }
        }
        if ch == '"' && !escaped {
            quoted = !quoted;
        }
        escaped = ch == '\\' && !escaped;
    }
    panic!("unbalanced source block");
}

fn block<'a>(source: &'a str, marker: &str) -> &'a str {
    let start = source
        .find(marker)
        .unwrap_or_else(|| panic!("missing {marker}"));
    let open = start + source[start..].find('{').unwrap();
    &source[open + 1..close_brace(source, open)]
}

// Follow local helper calls so moving a handler into a function preserves the contract.
fn reachable(source: &str, initial: &str) -> String {
    let mut result = initial.to_owned();
    let mut visited = std::collections::BTreeSet::new();
    loop {
        let mut additions = Vec::new();
        for tail in result.split("root.").skip(1) {
            let name: String = tail
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_')
                .collect();
            if !visited.insert(name.clone()) {
                continue;
            }
            let marker = format!("function{name}(");
            if source.contains(&marker) {
                additions.push(block(source, &marker).to_owned());
            }
        }
        if additions.is_empty() {
            return result;
        }
        result.push_str(&additions.join("\n"));
    }
}

#[test]
fn forum_f6_focus_target_can_receive_history_paging() {
    let source = compact(FORUM);
    assert!(
        !source.contains("forum-focus.focus()"),
        "outer focus must not steal focus from paging scopes"
    );
    for (scope, viewport, condition) in [
        (
            "topics-focus",
            "topics",
            "!ChatState.forum-creating&&!ChatState.forum-topic-open",
        ),
        (
            "replies-focus",
            "replies",
            "!ChatState.forum-creating&&ChatState.forum-topic-open",
        ),
    ] {
        let marker = format!("if{condition}:{scope}:=FocusScope{{");
        let scoped = block(&source, &marker);
        assert!(
            scoped.contains(":NavState.focus-region;"),
            "{scope} must observe F6 region state locally"
        );
        let observer = block(scoped, "changed");
        assert!(
            observer.contains("==2") && observer.contains("self.focus()"),
            "{scope} region-2 observer must focus its own paging scope"
        );
        let handlers = reachable(&source, block(scoped, "key-pressed(event)=>"));
        for key in ["Key.PageUp", "Key.PageDown", "Key.End"] {
            assert!(handlers.contains(key), "focused {scope} must handle {key}");
        }
        assert!(
            handlers.contains("event.modifiers.control"),
            "retain Ctrl+End guard"
        );
        for suffix in ["content-y=", "height", "content-height"] {
            assert!(
                handlers.contains(&format!("{viewport}.{suffix}")),
                "{scope} must page and bound its own {viewport} viewport"
            );
        }
        assert!(
            handlers.contains("Math.clamp(") && handlers.contains("Math.min(0px,"),
            "paging must remain within content bounds"
        );
    }
}

#[test]
fn f6_composer_region_is_guarded_by_actual_forum_editor_availability() {
    let source = compact(MAIN);
    let f6 = reachable(&source, block(&source, "ifevent.text==Key.F6"));
    assert!(
        f6.contains("event.modifiers.shift"),
        "guard must preserve reverse region cycling"
    );
    let start = f6
        .find("ifNavState.focus-region==3")
        .expect("region-3 skip guard");
    let open = start + f6[start..].find('{').unwrap();
    let condition = &f6[start..open];
    // Availability must participate in the skip predicate, not unrelated submit code.
    assert!(
        condition.contains("ChatState.forum-creating")
            && condition.contains("ChatState.forum-topic-open"),
        "F6 must skip composer in forum list mode for forward AND reverse cycling"
    );
    assert!(
        condition.contains("ChatState.forum-supported"),
        "unsupported forums must not expose a composer region"
    );
    assert!(
        condition.contains("NavState.show-chat")
            && condition.contains("NavState.show-forum")
            && condition.contains('!'),
        "skip absent editors while retaining chat context"
    );
    let skip = &f6[open + 1..close_brace(&f6, open)];
    assert!(
        skip.contains("event.modifiers.shift?2:4"),
        "skip composer backward to history and forward toward members"
    );
    let composer = compact(include_str!(
        "../../../src/ui/slint/common/atoms/input/composer/composer.slint"
    ));
    assert!(
        composer.contains("NavState.focus-region")
            && composer.contains("==3")
            && composer.contains(".focus()"),
        "retain shared composer region focus transfer"
    );
}

#[test]
fn emoji_arrow_selection_updates_the_visible_grid_viewport() {
    let source = compact(PICKER);
    let keys = block(&source, "capture-key-pressed(event)=>");
    for key in [
        "Key.DownArrow",
        "Key.UpArrow",
        "Key.RightArrow",
        "Key.LeftArrow",
    ] {
        assert!(keys.contains(key), "retain {key} navigation");
    }
    let mut updates = reachable(&source, keys);
    if source.contains("changedselected=>") {
        updates.push_str(&reachable(&source, block(&source, "changedselected=>")));
    }
    let viewport = source
        .match_indices(":=Flickable{")
        .find_map(|(end, marker)| {
            let open = end + marker.len() - 1;
            let body = &source[open + 1..close_brace(&source, open)];
            body.contains("EmojiCatalog.shown").then(|| {
                source[..end]
                    .rsplit(|ch: char| !ch.is_ascii_alphanumeric() && ch != '-' && ch != '_')
                    .next()
                    .unwrap()
                    .to_owned()
            })
        });
    let viewport =
        viewport.expect("emoji grid needs an addressable Flickable for keyboard scrolling");
    for marker in [
        "ifevent.text==Key.RightArrow",
        "ifevent.text==Key.LeftArrow",
    ] {
        let arrow = block(keys, marker);
        let assignment = arrow
            .find("root.selected=")
            .expect("arrow changes selection");
        let reveal = arrow
            .find("root.reveal-selected()")
            .expect("arrow reveals selection");
        assert!(
            assignment < reveal,
            "reveal must run after selecting the next cell"
        );
    }
    let reveal = block(&source, "functionreveal-selected(");
    assert!(
        reveal.contains("EmojiCatalog.shown.length") && reveal.contains("return"),
        "empty or out-of-range selection must be safe"
    );
    for geometry in ["Math.floor(root.selected/8)", "37px", "36px"] {
        assert!(
            reveal.contains(geometry),
            "reveal must use actual eight-column cell geometry: {geometry}"
        );
    }
    assert!(
        reveal.contains("<0px") && reveal.contains(&format!(">{viewport}.height")),
        "reveal checks both top and bottom visibility"
    );
    assert!(
        reveal.contains("Math.clamp(") && reveal.contains("Math.min(0px,"),
        "scroll stays within current grid bounds"
    );
    assert!(
        updates.contains(&format!("{viewport}.content-y=")),
        "arrow selection must scroll the real emoji viewport"
    );
    assert!(
        updates.contains("root.selected") && updates.contains(&format!("{viewport}.height")),
        "scroll must follow the selected row relative to the visible height"
    );
    assert!(
        updates.contains(&format!("{viewport}.content-height")),
        "selection scrolling must respect grid content bounds"
    );
    let search = block(&source, "search-input:=TextInput{");
    let reset = reachable(&source, block(search, "edited=>"));
    assert!(
        reset.contains("root.selected=0") && reset.contains(&format!("{viewport}.content-y=0px")),
        "search resets selection and scroll together"
    );
    let mut categories = 0;
    for (start, _) in source.match_indices("CategoryTab{") {
        let category = block(&source[start..], "CategoryTab{");
        let reset = reachable(&source, block(category, "clicked=>"));
        assert!(
            reset.contains("root.selected=0")
                && reset.contains(&format!("{viewport}.content-y=0px")),
            "category switch resets selection and scroll together"
        );
        categories += 1;
    }
    assert_eq!(categories, 5, "retain all five category reset paths");
}
