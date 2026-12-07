use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, ModelRc, Rgb8Pixel, SharedPixelBuffer};
use std::cell::Cell;
use std::rc::Rc;

#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::todo,
    reason = "Slint generated code contains internal unwrap, panic, and todo calls."
)]
mod generated {
    slint::slint! {
        #[edition = "1.19"]
        import { MessageRow } from "../../../src/ui/slint/chat/messages/message-row.slint";
        import { MessageItem } from "../../../src/ui/slint/common/types/structs.slint";
        export { ChatState } from "../../../src/ui/slint/chat/chat-state.slint";
        export { MessageItem, ReactionItem, MessageActions } from "../../../src/ui/slint/common/types/structs.slint";
        export component ReactionWindow inherits Window {
            width: 640px; height: 240px;
            in property <MessageItem> message;
            out property <length> row-height: row.height;
            callback reacted();
            row := MessageRow {
                x: 0px; y: 0px; width: parent.width; height: self.preferred-height;
                message: root.message;
                react(id, emoji) => { root.reacted(); }
            }
        }
    }
}
use generated::{ChatState, MessageActions, MessageItem, ReactionItem, ReactionWindow};

struct HeadlessPlatform(Rc<MinimalSoftwareWindow>);

impl Platform for HeadlessPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

fn pixels(window: &ReactionWindow, surface: &MinimalSoftwareWindow) -> Vec<u8> {
    window.window().request_redraw();
    let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(640, 240);
    assert!(surface.draw_if_needed(|renderer| {
        renderer.render(buffer.make_mut_slice(), 640);
    }));
    buffer.as_bytes().to_vec()
}

fn click(window: &ReactionWindow, y: f32) {
    let position = slint::LogicalPosition::new(80.0, y);
    window
        .window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    window.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    window
        .window()
        .dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
}

#[test]
fn existing_reactions_remain_visible_without_mutation_permission() {
    let surface = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(HeadlessPlatform(surface.clone()))).unwrap();
    let window = ReactionWindow::new().unwrap();
    let permitted = Rc::new(Cell::new(false));
    let permission = permitted.clone();
    window
        .global::<ChatState>()
        .on_message_actions(move |_, _, _, _| MessageActions {
            react: permission.get(),
            ..Default::default()
        });
    let clicks = Rc::new(Cell::new(0));
    let observed = clicks.clone();
    window.on_reacted(move || observed.set(observed.get() + 1));
    let mut message = MessageItem {
        content: "A message with existing reactions".into(),
        show_author: true,
        sender_name: "Alex".into(),
        ..Default::default()
    };
    window.set_message(message.clone());
    window.show().unwrap();
    surface.set_size(slint::PhysicalSize::new(640, 240));
    let empty = pixels(&window, &surface);
    message.reactions = ModelRc::from(Rc::new(slint::VecModel::from(vec![ReactionItem {
        emoji: "Like".into(),
        count: 3,
        ..Default::default()
    }])));
    window.set_message(message.clone());
    let populated = pixels(&window, &surface);
    assert!(
        populated != empty,
        "existing reaction chips must render when mutations are forbidden"
    );
    let y = window.get_row_height() - 14.0;
    click(&window, y);
    assert_eq!(
        clicks.get(),
        0,
        "read-only reaction chips must not emit mutations"
    );
    permitted.set(true);
    window.set_message(MessageItem {
        is_own: true,
        ..message
    });
    pixels(&window, &surface);
    click(&window, window.get_row_height() - 14.0);
    assert_eq!(clicks.get(), 1, "permitted reaction chips remain clickable");
}
