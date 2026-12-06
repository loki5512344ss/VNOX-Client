# Аудит зависимостей клиента

> Исторический снимок предыдущего обновления: версии и результаты ниже сохранены на момент того аудита. Текущий минимум workspace — Rust 1.100; Nix закрепляет 1.100.1. Старые версии компилятора ниже не являются актуальными требованиями.

Проверены crates.io/upstream metadata, Cargo registry и RustSec advisory database. Edition остаётся2024. Объявленный минимум поднят доRust1.94 для согласованности проекта; актуальный Slint требует1.92. Сборка и проверки выполняются Rust1.99.0; компилятор1.94 отдельно не проверялся.

## Прямые зависимости

| Crate | До (lock) | После (lock) |
|---|---|---|
| anyhow | 1.0.103 | 1.0.104 |
| argon2 | 0.5.3 | 0.6.0 |
| chacha20poly1305 | 0.10.1 | 0.11.0 |
| cpal | 0.17.3, 0.18.1 | 0.18.2 |
| dirs | 6.0.0 | 7.0.0 |
| ed25519-dalek | 2.2.0 | 3.0.0 |
| hex | 0.4.3 | 0.4.3 |
| hkdf | 0.13.0 | 0.13.0 |
| image | новая прямая зависимость | 0.25.10 |
| nnnoiseless | 0.5.2 | 0.5.2 |
| opus | 0.3.1 | 0.4.0 |
| rand | 0.8.6, 0.9.5, 0.10.2 | 0.9.5, 0.10.3 |
| rfd | новая прямая зависимость | 0.17.2 |
| serde | 1.0.228 | 1.0.229 |
| serde_bytes | 0.11.19 | 0.11.19 |
| serde_json | 1.0.150 | 1.0.154 |
| sha2 | 0.10.9, 0.11.0 | 0.11.1 |
| slint | 1.17.1 | 1.18.1 |
| slint-build | 1.17.1 | 1.18.1 |
| tokio | 1.52.3 | 1.54.1 |
| tracing | 0.1.44 | 0.1.44 |
| tracing-subscriber | 0.3.23 | 0.3.23 |
| uuid | 1.23.4 | 1.29.0 |
| x25519-dalek | 2.0.1 | 3.0.0 |

Неиспользуемый rodio удалён: аудиопайплайн использует cpal напрямую. Убраны неиспользуемые default backend/system-tray features Slint, сохранены Winit, OpenGL/software renderer и accessibility. Для аватара добавлены image с PNG/JPEG/WebP и rfd с portal/Wayland/Tokio.

## Безопасность

RustSec до обновления:5 advisories. После обновления:0 известных уязвимостей. Это не доказательство отсутствия неизвестных ошибок.

Все пять прежних имён (`bincode`, `ttf-parser`, `zbus_names`, `zvariant`, `zvariant_derive`) полностью удалены из lock-файла. Финальный RustSec audit: **0 известных уязвимостей, 0 предупреждений**. Advisory ignores не добавлялись.

Для этого обновлён rfd до0.17.2, parent UI/accessibility callers адаптированы к поддерживаемому zbus6, Wayland CSD использует crossfont0.9. Accessibility, portal и Wayland сохранены. `typed-index-collections` закреплён на совместимом3.2.3, чтобы убрать неиспользуемый optional bincode из resolution; это осознанное исключение из выбора самой новой версии.

Локальные compatibility backports - отдельная обязанность сопровождения, а не релизы upstream. Точные исходные версии, SHA256, лицензии, исходные ревизии и девять компактных diff записаны в `patches/`. Патчи следует удалить после соответствующих upstream релизов. Для Linux нужны FreeType/fontconfig development packages (`libfreetype6-dev libfontconfig1-dev` на Ubuntu).

## Совместимость и проверки

Криптографические API мигрированы без изменения формата nonce/KDF/vault. Добавлен фиксированный независимый fixture Argon2id+ChaCha20Poly1305 и проверка повреждённого nonce. Проверены49workspace тестов, сборка, Clippy-Dwarnings, форматирование и отдельный реальный privateD-Bus smoke. Дополнительно1141/1141 сохранённых upstream atspi-common тестов прошли без пропусков; инструкции воспроизведения в patches/test-upstream.py. Windows/macOS, реальный screen reader и Rust1.94 в этой задаче не проверялись.

Основной клиент/сервер всё ещё требуют отдельной миграции JSON→Protobuf/TLS; обновление crates этого не исправляет. Существующая u32 область nonce/sequence требует rekey/disconnect до повторного использования.

Источники: https://crates.io/ ; https://docs.rs/slint/latest/slint/ ; https://docs.rs/image/latest/image/ ; https://docs.rs/rfd/latest/rfd/ ; https://rustsec.org/ .
