use super::{Controller, Error, Pending, Secret, WebhookInfo, WebhookOperation};

impl Controller {
    fn take_pending(&mut self, id: &str) -> Option<Pending> {
        if self.pending.as_ref().is_some_and(|p| p.request_id == id) {
            self.pending.take()
        } else {
            None
        }
    }
    fn valid_hook(&self, h: &WebhookInfo) -> bool {
        self.scope
            .as_ref()
            .is_some_and(|s| h.channel_id == s.channel_id)
            && !h.id.is_empty()
            && h.id.len() <= 128
            && h.name.chars().count() <= 64
            && h.endpoint.len() <= 2048
            && matches!(
                (h.direction.as_str(), h.provider.as_str()),
                ("incoming", "generic" | "github") | ("outgoing", "generic")
            )
    }
    pub fn receive_list(&mut self, request_id: &str, hooks: Vec<WebhookInfo>) -> bool {
        let Some(pending) = self.take_pending(request_id) else {
            return false;
        };
        if !matches!(pending.operation, WebhookOperation::List)
            || hooks.len() > 32
            || hooks.iter().any(|h| !self.valid_hook(h) || h.revoked)
        {
            self.allowed = false;
            self.error = Some(Error::InvalidResponse);
            return true;
        }
        let mut ids = std::collections::HashSet::new();
        if hooks.iter().any(|h| !ids.insert(&h.id)) {
            self.allowed = false;
            self.error = Some(Error::InvalidResponse);
            return true;
        }
        self.hooks = hooks;
        self.allowed = true;
        self.error = None;
        true
    }
    pub fn receive_result(
        &mut self,
        request_id: &str,
        hook: Option<WebhookInfo>,
        secret: String,
    ) -> bool {
        let Some(pending) = self.take_pending(request_id) else {
            return false;
        };
        let Some(hook) = hook else {
            self.allowed = false;
            self.error = Some(Error::InvalidResponse);
            return true;
        };
        let revoke = matches!(pending.operation, WebhookOperation::Revoke);
        if matches!(pending.operation, WebhookOperation::List)
            || !self.valid_hook(&hook)
            || (!matches!(pending.operation, WebhookOperation::Create)
                && hook.id != pending.hook_id)
            || hook.revoked != revoke
            || (revoke && !secret.is_empty())
            || (!revoke && (secret.len() != 64 || !secret.bytes().all(|b| b.is_ascii_hexdigit())))
        {
            self.allowed = false;
            self.error = Some(Error::InvalidResponse);
            return true;
        }
        self.hooks.retain(|h| h.id != hook.id);
        if !revoke {
            self.hooks.push(hook.clone());
            self.secret = Some(Secret(secret.into_bytes()));
            self.secret_hook = Some(hook);
        }
        self.error = None;
        true
    }
    pub fn receive_error(&mut self, request_id: &str, code: u32) -> bool {
        if self.take_pending(request_id).is_none() {
            return false;
        }
        self.hide_secret();
        self.confirmation = None;
        self.error = Some(match code {
            5 => {
                self.allowed = false;
                self.hooks.clear();
                Error::PermissionDenied
            }
            8 => Error::RateLimited,
            _ => Error::RequestFailed,
        });
        true
    }
}
