fn main() -> Result<(), Box<dyn std::error::Error>> {
    // LNEx v4 legacy bodies (temporarily carried inside v5 LegacyPacket).
    println!("cargo:rerun-if-changed=protocol/lnex.proto");
    prost_build::Config::new()
        .type_attribute(".", "#[derive(serde::Serialize, serde::Deserialize)]")
        .compile_protos(&["protocol/lnex.proto"], &["protocol"])?;
    println!("cargo:rerun-if-changed=protocol/lnex/v5");
    prost_build::compile_protos(
        &[
            "protocol/lnex/v5/core/envelope.proto",
            "protocol/lnex/v5/core/error.proto",
            "protocol/lnex/v5/core/handshake.proto",
            "protocol/lnex/v5/devices/devices.proto",
            "protocol/lnex/v5/devices/blobs.proto",
            "protocol/lnex/v5/devices/enrollment.proto",
            "protocol/lnex/v5/devices/voice.proto",
        ],
        &["protocol"],
    )?;
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent".into())
        .with_default_translation_context(slint_build::DefaultTranslationContext::None)
        .with_bundled_translations("translations");
    slint_build::compile_with_config("src/ui/slint/main.slint", config)?;
    Ok(())
}
