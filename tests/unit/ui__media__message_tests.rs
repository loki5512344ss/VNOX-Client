use super::{media_message};

use crate::ui::i18n::{Language, Message, format_in};
fn render(language: Language, error: &str) -> String {
    match media_message(error) {
        Message::App(source, args) => format_in(language, source, &args),
        Message::Raw(_) | Message::Server(_) => panic!("capture errors retain a semantic key"),
    }
}
#[test]
fn media_errors_translate_without_reprocessing_external_details() {
    assert_eq!(
        render(Language::Russian, "Screen selection cancelled"),
        "Выбор экрана отменён."
    );
    assert_eq!(
        render(Language::English, "Screen selection cancelled"),
        "Screen selection cancelled"
    );
    assert_eq!(
        render(Language::Russian, "Capture stopped: plugin {error} failed"),
        "Захват остановлен: plugin {error} failed"
    );
    assert_eq!(
        render(
            Language::Russian,
            "Missing GStreamer plugin: pipewiresrc. Install the PipeWire and base plugins."
        ),
        "Отсутствует плагин GStreamer: pipewiresrc. Установи плагины PipeWire и базовый набор."
    );
    assert_eq!(
        render(Language::Russian, "org.example.Error {error}"),
        "Ошибка захвата: org.example.Error {error}"
    );
}
