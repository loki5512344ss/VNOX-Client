/// One-time management secret. Debug deliberately omits it.
#[derive(Clone)]
pub struct WebhookManagementResult {
    pub request_id: String,
    pub hook: Option<crate::proto::wire::WebhookInfo>,
    pub secret: String,
}
impl std::fmt::Debug for WebhookManagementResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebhookManagementResult")
            .field("hook", &self.hook)
            .field("secret", &"[REDACTED]")
            .finish()
    }
}
