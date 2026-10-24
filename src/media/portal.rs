//! ScreenCast portal session. The portal, rather than VNOX, owns source consent.
use std::{collections::HashMap, os::fd::OwnedFd};
use zbus::{
    Connection, OwnedObjectPath, OwnedVariant as OwnedValue, Proxy, Variant as Value,
    export::futures_core::Stream,
};

type Options<'a> = HashMap<&'a str, Value<'a>>;
type Results = HashMap<String, OwnedValue>;

pub struct PortalSession {
    _lease: SessionLease,
    pub remote: OwnedFd,
    pub node: u32,
    pub serial: Option<u64>,
}

impl PortalSession {
    pub async fn choose() -> Result<Self, String> {
        let connection = Connection::session().await.map_err(err)?;
        let proxy = Proxy::new(
            &connection,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.ScreenCast",
        )
        .await
        .map_err(err)?;
        let available: u32 = proxy
            .get_property("AvailableSourceTypes")
            .await
            .map_err(err)?;
        let source_types = available & 3;
        if source_types == 0 {
            return Err("Desktop portal offers no screen or window sources".into());
        }
        let cursor_modes: u32 = proxy
            .get_property("AvailableCursorModes")
            .await
            .unwrap_or(1);
        let version: u32 = proxy.get_property("version").await.unwrap_or(1);
        let session_token = format!("vnox_{}", uuid::Uuid::new_v4().simple());
        let mut options = Options::new();
        options.insert("session_handle_token", Value::from(session_token.as_str()));
        let result = request(&connection, &proxy, "CreateSession", None, None, options).await?;
        let path = result
            .get("session_handle")
            .ok_or("Portal omitted session handle")?;
        let path = OwnedObjectPath::try_from(path.try_clone().map_err(err)?).map_err(err)?;
        let lease = SessionLease {
            connection: connection.clone(),
            path: path.clone(),
        };
        let result = async {
            let mut options = Options::new();
            options.insert("types", Value::from(source_types));
            options.insert("multiple", Value::from(false));
            if cursor_modes & 2 != 0 {
                options.insert("cursor_mode", Value::from(2u32));
            } else if cursor_modes & 1 != 0 {
                options.insert("cursor_mode", Value::from(1u32));
            }
            if version >= 4 {
                options.insert("persist_mode", Value::from(0u32));
            }
            request(
                &connection,
                &proxy,
                "SelectSources",
                Some(&path),
                None,
                options,
            )
            .await?;
            let mut results = request(
                &connection,
                &proxy,
                "Start",
                Some(&path),
                Some(""),
                Options::new(),
            )
            .await?;
            let streams = results
                .remove("streams")
                .ok_or("Portal omitted video stream")?;
            let streams: Vec<(u32, Results)> = streams.try_into().map_err(err)?;
            if streams.len() != 1 {
                return Err("Choose exactly one screen or window".into());
            }
            let (node, properties) = streams
                .into_iter()
                .next()
                .ok_or("Portal omitted video stream")?;
            let serial = properties
                .get("pipewire-serial")
                .and_then(|v| u64::try_from(v).ok());
            let fd: zbus::OwnedFd = proxy
                .call("OpenPipeWireRemote", &(&path, Options::new()))
                .await
                .map_err(err)?;
            Ok((node, serial, fd.into()))
        }
        .await;
        match result {
            Ok((node, serial, remote)) => Ok(Self {
                _lease: lease,
                remote,
                node,
                serial,
            }),
            Err(error) => {
                close(&connection, &path).await;
                Err(error)
            }
        }
    }
}

struct SessionLease {
    connection: Connection,
    path: OwnedObjectPath,
}
impl Drop for SessionLease {
    fn drop(&mut self) {
        let connection = self.connection.clone();
        let path = self.path.clone();
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                close(&connection, &path).await;
            });
        }
    }
}

struct RequestLease {
    connection: Connection,
    path: String,
    pending: bool,
}
impl Drop for RequestLease {
    fn drop(&mut self) {
        if !self.pending {
            return;
        }
        let connection = self.connection.clone();
        let path = self.path.clone();
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                if let Ok(proxy) = Proxy::new(
                    &connection,
                    "org.freedesktop.portal.Desktop",
                    path.as_str(),
                    "org.freedesktop.portal.Request",
                )
                .await
                {
                    let _: Result<(), _> = proxy.call("Close", &()).await;
                }
            });
        }
    }
}

async fn close(connection: &Connection, path: &OwnedObjectPath) {
    if let Ok(proxy) = Proxy::new(
        connection,
        "org.freedesktop.portal.Desktop",
        path,
        "org.freedesktop.portal.Session",
    )
    .await
    {
        let _: Result<(), _> = proxy.call("Close", &()).await;
    }
}

async fn request(
    connection: &Connection,
    proxy: &Proxy<'_>,
    method: &str,
    session: Option<&OwnedObjectPath>,
    parent: Option<&str>,
    mut options: Options<'_>,
) -> Result<Results, String> {
    let token = format!("vnox_{}", uuid::Uuid::new_v4().simple());
    let sender = connection
        .unique_name()
        .ok_or("D-Bus has no unique name")?
        .as_str()
        .trim_start_matches(':')
        .replace('.', "_");
    let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let mut lease = RequestLease {
        connection: connection.clone(),
        path: path.clone(),
        pending: true,
    };
    let response = Proxy::new(
        connection,
        "org.freedesktop.portal.Desktop",
        path.as_str(),
        "org.freedesktop.portal.Request",
    )
    .await
    .map_err(err)?;
    let mut signals = response.receive_signal("Response").await.map_err(err)?;
    options.insert("handle_token", Value::from(token));
    let _: OwnedObjectPath = match (session, parent) {
        (None, _) => proxy.call(method, &(options,)).await,
        (Some(session), None) => proxy.call(method, &(session, options)).await,
        (Some(session), Some(parent)) => proxy.call(method, &(session, parent, options)).await,
    }
    .map_err(err)?;
    let message = std::future::poll_fn(|cx| std::pin::Pin::new(&mut signals).poll_next(cx))
        .await
        .ok_or("Portal response stream ended")?;
    lease.pending = false;
    let (code, result): (u32, Results) = message.body().deserialize().map_err(err)?;
    match code {
        0 => Ok(result),
        1 => Err("Screen selection cancelled".into()),
        _ => Err("Desktop portal rejected capture".into()),
    }
}
fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}
