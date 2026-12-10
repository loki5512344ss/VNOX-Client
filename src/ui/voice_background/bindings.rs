use std::path::{Path, PathBuf};

use slint::{ComponentHandle, Image};

use super::avatar_round;
use super::storage::{Background, Preferences};
use super::tile_palette;
use super::tile_types::{MainWindow, Theme, VoiceState};

fn preference_path() -> Option<PathBuf> {
    vnox_client::util::platform::paths::config_dir()
        .map(|directory| directory.join("vnox").join("voice-background.json"))
}

fn parse_color(value: &str) -> anyhow::Result<[u8; 3]> {
    let value = value.trim().strip_prefix('#').unwrap_or(value.trim());
    anyhow::ensure!(value.len() == 6 && value.is_ascii(), "invalid-color");
    Ok([
        u8::from_str_radix(&value[0..2], 16).map_err(|_| anyhow::anyhow!("invalid-color"))?,
        u8::from_str_radix(&value[2..4], 16).map_err(|_| anyhow::anyhow!("invalid-color"))?,
        u8::from_str_radix(&value[4..6], 16).map_err(|_| anyhow::anyhow!("invalid-color"))?,
    ])
}

fn apply(window: &MainWindow, mut background: Background, persist: bool) -> anyhow::Result<()> {
    // Decode and validate before saving, then apply only after persistence succeeds.
    let image = if let Background::Image(path) = &mut background {
        *path = path
            .canonicalize()
            .map_err(|_| anyhow::anyhow!("invalid-image"))?;
        let metadata = path
            .metadata()
            .map_err(|_| anyhow::anyhow!("invalid-image"))?;
        anyhow::ensure!(
            metadata.is_file() && metadata.len() <= 16 * 1024 * 1024,
            "invalid-image"
        );
        let mut reader = image::ImageReader::open(&*path)
            .and_then(|reader| reader.with_guessed_format())
            .map_err(|_| anyhow::anyhow!("invalid-image"))?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        let decoded = reader
            .decode()
            .map_err(|_| anyhow::anyhow!("invalid-image"))?
            .to_rgba8();
        Some(Image::from_rgba8(
            slint::SharedPixelBuffer::clone_from_slice(
                decoded.as_raw(),
                decoded.width(),
                decoded.height(),
            ),
        ))
    } else {
        None
    };
    if persist {
        let path = preference_path().ok_or_else(|| anyhow::anyhow!("save-failed"))?;
        Preferences {
            background: background.clone(),
        }
        .save(&path)
        .map_err(|_| anyhow::anyhow!("save-failed"))?;
    }
    let state = window.global::<VoiceState>();
    match background {
        Background::Auto => {
            state.set_background_mode("auto".into());
            state.set_background_image(Image::default());
            state.set_background_path("".into());
        }
        Background::Color(rgb) => {
            state.set_background_color(slint::Color::from_rgb_u8(rgb[0], rgb[1], rgb[2]));
            let linear = rgb.map(|channel| {
                let value = f64::from(channel) / 255.0;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            });
            let luminance = linear[0] * 0.2126 + linear[1] * 0.7152 + linear[2] * 0.0722;
            state.set_background_label_color(if luminance > 0.179 {
                slint::Color::from_rgb_u8(0, 0, 0)
            } else {
                slint::Color::from_rgb_u8(255, 255, 255)
            });
            state.set_background_hex(format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]).into());
            state.set_background_mode("color".into());
            state.set_background_image(Image::default());
        }
        Background::Image(path) => {
            state.set_background_image(image.unwrap_or_default());
            state.set_background_path(path.to_string_lossy().as_ref().into());
            state.set_background_mode("image".into());
        }
    }
    state.set_background_error("".into());
    Ok(())
}

fn report(window: &MainWindow, result: anyhow::Result<()>) {
    if let Err(error) = result {
        window
            .global::<VoiceState>()
            .set_background_error(error.to_string().into());
    }
}

// Image backgrounds cannot be represented by Slint's solid mask brush. Crop the
// source itself to a circle so software rendering leaves the background visible.
fn circular_avatar(source: Image) -> Image {
    let Some(pixels) = source.to_rgba8() else {
        return source;
    };
    let side = pixels.width().min(pixels.height());
    if side == 0 {
        return source;
    }
    let size = side.min(256);
    let mut output = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(size, size);
    let offset_x = (pixels.width() - side) / 2;
    let offset_y = (pixels.height() - side) / 2;
    let center = f64::from(size) / 2.0;
    // Transparent margin: rounding the displayed size must not cut visible pixels.
    let radius = center - 1.5;
    for (index, pixel) in output.make_mut_slice().iter_mut().enumerate() {
        let x = u32::try_from(index % size as usize).unwrap_or_default();
        let y = u32::try_from(index / size as usize).unwrap_or_default();
        let source_x = offset_x + x * side / size;
        let source_y = offset_y + y * side / size;
        *pixel = pixels.as_slice()[(source_y * pixels.width() + source_x) as usize];
        let distance =
            ((f64::from(x) + 0.5 - center).powi(2) + (f64::from(y) + 0.5 - center).powi(2)).sqrt();
        pixel.a = (f64::from(pixel.a) * (radius - distance).clamp(0.0, 1.0)).round() as u8;
    }
    Image::from_rgba8(output)
}

/// Bind local background controls. Preview uses `persist = false` and never loads preferences.
pub fn wire(window: &MainWindow, persist: bool) {
    window.global::<Theme>().on_name_color(|name| {
        let [red, green, blue] = tile_palette::initials_color(&name);
        slint::Color::from_rgb_u8(red, green, blue)
    });
    window
        .global::<Theme>()
        .on_fit_avatar(avatar_round::fit_image);
    window
        .global::<VoiceState>()
        .on_circular_avatar(circular_avatar);
    if persist {
        if let Some(path) = preference_path() {
            let result = Preferences::load(&path)
                .map_err(|_| anyhow::anyhow!("load-failed"))
                .and_then(|preferences| apply(window, preferences.background, false));
            report(window, result);
        } else {
            report(window, Err(anyhow::anyhow!("load-failed")));
        }
    }
    let weak = window.as_weak();
    window.global::<VoiceState>().on_background_auto(move || {
        if let Some(window) = weak.upgrade() {
            report(&window, apply(&window, Background::Auto, persist));
        }
    });
    let weak = window.as_weak();
    window
        .global::<VoiceState>()
        .on_background_set_color(move |hex| {
            if let Some(window) = weak.upgrade() {
                let result = parse_color(hex.as_str())
                    .and_then(|rgb| apply(&window, Background::Color(rgb), persist));
                report(&window, result);
            }
        });
    let weak = window.as_weak();
    window
        .global::<VoiceState>()
        .on_background_set_image(move |path| {
            if let Some(window) = weak.upgrade() {
                report(
                    &window,
                    apply(
                        &window,
                        Background::Image(Path::new(path.trim()).to_path_buf()),
                        persist,
                    ),
                );
            }
        });
    let weak = window.as_weak();
    window
        .global::<VoiceState>()
        .on_background_choose_image(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let title = window
                .global::<VoiceState>()
                .get_background_picker_title()
                .to_string();
            let filter = window
                .global::<VoiceState>()
                .get_background_picker_filter()
                .to_string();
            let weak = weak.clone();
            let result = slint::spawn_local(async move {
                let Some(file) = rfd::AsyncFileDialog::new()
                    .set_title(title)
                    .add_filter(filter, &["png", "jpg", "jpeg", "webp", "gif"])
                    .pick_file()
                    .await
                else {
                    return;
                };
                if let Some(window) = weak.upgrade() {
                    report(
                        &window,
                        apply(
                            &window,
                            Background::Image(file.path().to_path_buf()),
                            persist,
                        ),
                    );
                }
            });
            if result.is_err() {
                window
                    .global::<VoiceState>()
                    .set_background_error("invalid-image".into());
            }
        });
}
