async fn start_gateway() -> (Gateway, PathBuf, u16, SigningKey, String) {
    let binary = std::env::var_os("VNOX_GATEWAY_BIN")
        .expect("set VNOX_GATEWAY_BIN to the current server binary");
    let directory = std::env::temp_dir().join(format!("vnox-interop-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&directory).unwrap();
    let port = free_port();
    let issuer = SigningKey::generate(&mut rand::rng());
    let issuer_key = hex::encode(&issuer.verifying_key().to_bytes());
    let config = format!(
        r#"
[node]
name = "interop-node"
address = "127.0.0.1"
[gateway]
bind = "127.0.0.1:{port}"
admin_bind = "127.0.0.1:0"
message_rate_per_sec = 0
[gateway.central_account]
issuer = "{ISSUER}"
public_key = "{issuer_key}"
[voice]
bind = "127.0.0.1:7700"
[storage]
data_dir = "{}"
backend = "sqlite"
sqlite_path = "{}/fixture.db"
[server]
mode = "private"
"#,
        directory.display(),
        directory.display()
    );
    let config_path = directory.join("config.toml");
    std::fs::write(&config_path, config).unwrap();
    let child = Command::new(binary)
        .arg("--config")
        .arg(config_path)
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let data_dir = directory.clone();
    let gateway = Gateway { child, directory };
    let address = format!("127.0.0.1:{port}");
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if tokio::net::TcpStream::connect(&address).await.is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    (gateway, data_dir, port, issuer, address)
}
