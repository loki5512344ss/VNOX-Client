use super::{Error, Form, Kind, Scope};
use crate::proto::types::NetCommand;
use crate::proto::types::WebhookOperation;
use crate::proto::wire::WebhookInfo;
use crate::proto::wire::WebhookRequest;
use std::time::{Duration, Instant};
mod responses;

struct Secret(Vec<u8>);
impl Drop for Secret {
    fn drop(&mut self) {
        self.0.fill(0)
    }
}
struct Pending {
    request_id: String,
    operation: WebhookOperation,
    hook_id: String,
    deadline: Instant,
}
/// One outstanding request with explicit correlation; late responses are always discarded.
#[derive(Default)]
pub struct Controller {
    scope: Option<Scope>,
    connected: bool,
    open: bool,
    allowed: bool,
    hooks: Vec<WebhookInfo>,
    pending: Option<Pending>,
    secret: Option<Secret>,
    secret_hook: Option<WebhookInfo>,
    confirmation: Option<(WebhookOperation, String)>,
    error: Option<Error>,
}
impl Controller {
    pub fn scope(&self) -> Option<&Scope> {
        self.scope.as_ref()
    }
    pub fn hooks(&self) -> &[WebhookInfo] {
        &self.hooks
    }
    pub fn error(&self) -> Option<Error> {
        self.error
    }
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn allowed(&self) -> bool {
        self.allowed && self.connected
    }
    pub fn secret(&self) -> &str {
        self.secret
            .as_ref()
            .and_then(|s| std::str::from_utf8(&s.0).ok())
            .unwrap_or_default()
    }
    pub fn secret_hook(&self) -> Option<&WebhookInfo> {
        self.secret_hook.as_ref()
    }
    pub fn confirmation(&self) -> Option<(bool, &str)> {
        self.confirmation
            .as_ref()
            .map(|(op, id)| (matches!(op, WebhookOperation::Revoke), id.as_str()))
    }
    pub fn show_error(&mut self, error: Error) {
        self.error = Some(error)
    }
    pub fn open(&mut self, scope: Scope, connected: bool) -> Result<NetCommand, Error> {
        self.close();
        self.scope = Some(scope);
        self.connected = connected;
        self.open = true;
        self.allowed = false;
        self.hooks.clear();
        self.error = None;
        if !connected {
            return self.fail(Error::Disconnected);
        }
        if self
            .scope
            .as_ref()
            .is_none_or(|s| s.channel_id.is_empty() || s.guild_id.is_empty())
        {
            return self.fail(Error::InvalidChannel);
        }
        self.refresh()
    }
    pub fn close(&mut self) {
        self.open = false;
        self.pending = None;
        self.confirmation = None;
        self.hide_secret();
    }
    pub fn disconnected(&mut self) {
        self.connected = false;
        self.allowed = false;
        self.pending = None;
        self.confirmation = None;
        self.hooks.clear();
        self.hide_secret();
        if self.open {
            self.error = Some(Error::Disconnected)
        }
    }
    pub fn hide_secret(&mut self) {
        self.secret = None;
        self.secret_hook = None;
    }
    fn fail<T>(&mut self, error: Error) -> Result<T, Error> {
        self.error = Some(error);
        Err(error)
    }
    fn ready(&mut self, write: bool) -> Result<(), Error> {
        if !self.connected || !self.open {
            return self.fail(Error::Disconnected);
        }
        if self.pending.is_some() {
            return self.fail(Error::Busy);
        }
        if write && !self.allowed {
            return self.fail(Error::PermissionDenied);
        }
        if self.secret.is_some() {
            return self.fail(Error::SecretVisible);
        }
        Ok(())
    }
    fn command(&mut self, operation: WebhookOperation, mut request: WebhookRequest) -> NetCommand {
        let id = uuid::Uuid::new_v4().to_string();
        request.request_id = id.clone();
        self.pending = Some(Pending {
            request_id: id,
            operation,
            hook_id: request.id.clone(),
            deadline: Instant::now() + Duration::from_secs(15),
        });
        self.error = None;
        self.confirmation = None;
        NetCommand::Webhook { operation, request }
    }
    pub fn refresh(&mut self) -> Result<NetCommand, Error> {
        self.ready(false)?;
        let Some(scope) = &self.scope else {
            return self.fail(Error::InvalidChannel);
        };
        Ok(self.command(
            WebhookOperation::List,
            WebhookRequest {
                channel_id: scope.channel_id.clone(),
                ..Default::default()
            },
        ))
    }
    pub fn create(&mut self, form: Form) -> Result<NetCommand, Error> {
        self.ready(true)?;
        let name = form.name.trim();
        if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
            return self.fail(Error::InvalidName);
        }
        let endpoint = form.endpoint.trim();
        if form.kind == Kind::Outgoing
            && (!endpoint.starts_with("https://")
                || endpoint.len() > 2048
                || endpoint.contains(['?', '#', '@'])
                || endpoint.chars().any(char::is_control))
        {
            return self.fail(Error::InvalidEndpoint);
        }
        let Some(scope) = &self.scope else {
            return self.fail(Error::InvalidChannel);
        };
        let (direction, provider) = match form.kind {
            Kind::Incoming => ("incoming", "generic"),
            Kind::GitHub => ("incoming", "github"),
            Kind::Outgoing => ("outgoing", "generic"),
        };
        let req = WebhookRequest {
            channel_id: scope.channel_id.clone(),
            name: name.into(),
            direction: direction.into(),
            provider: provider.into(),
            endpoint: if form.kind == Kind::Outgoing {
                endpoint.into()
            } else {
                String::new()
            },
            ..Default::default()
        };
        Ok(self.command(WebhookOperation::Create, req))
    }
    pub fn ask_rotate(&mut self, id: &str) -> Result<(), Error> {
        self.ask(WebhookOperation::Rotate, id)
    }
    pub fn ask_revoke(&mut self, id: &str) -> Result<(), Error> {
        self.ask(WebhookOperation::Revoke, id)
    }
    fn ask(&mut self, operation: WebhookOperation, id: &str) -> Result<(), Error> {
        self.ready(true)?;
        if !self.hooks.iter().any(|h| h.id == id && !h.revoked) {
            return self.fail(Error::MissingHook);
        }
        self.confirmation = Some((operation, id.into()));
        self.error = None;
        Ok(())
    }
    pub fn cancel_confirmation(&mut self) {
        self.confirmation = None;
    }
    pub fn confirm(&mut self) -> Result<NetCommand, Error> {
        self.ready(true)?;
        let Some((operation, id)) = self.confirmation.take() else {
            return self.fail(Error::MissingHook);
        };
        Ok(self.command(
            operation,
            WebhookRequest {
                id,
                channel_id: self
                    .scope
                    .as_ref()
                    .map(|s| s.channel_id.clone())
                    .unwrap_or_default(),
                ..Default::default()
            },
        ))
    }
    /// This timeout never claims the mutation failed: the server may already have committed it.
    pub fn expire(&mut self, now: Instant) -> bool {
        if self.pending.as_ref().is_some_and(|p| now >= p.deadline) {
            self.pending = None;
            self.allowed = false;
            self.error = Some(Error::TimedOut);
            true
        } else {
            false
        }
    }
}
