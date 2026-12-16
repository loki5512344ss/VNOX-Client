use super::{Action, Instant, Machine, POLL, Purpose, Request, Result, canonical_uuid, ensure};

impl Machine {
    pub(crate) fn delivery_result(
        &mut self,
        response: crate::proto::devices::ToDeviceResult,
        now: Instant,
    ) -> Result<Vec<Action>> {
        let pending = self
            .pending
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("unsolicited delivery result"))?;
        ensure!(
            matches!(pending.work.request, Request::Delivery(_))
                && pending.work.request.id() == response.request_id,
            "delivery reply correlation mismatch"
        );
        let result = match response.outcome {
            Some(crate::proto::devices::to_device_result::Outcome::Error(error)) => {
                return self.application_error(error, now);
            }
            Some(crate::proto::devices::to_device_result::Outcome::Result(result)) => result,
            None => anyhow::bail!("missing delivery result outcome"),
        };
        ensure!(
            matches!(
                (&pending.work.purpose, &result.body),
                (
                    Purpose::Send,
                    Some(crate::proto::devices::to_device_reply::Body::Send(_))
                ) | (
                    Purpose::Pull,
                    Some(crate::proto::devices::to_device_reply::Body::Pull(_))
                ) | (
                    Purpose::Ack,
                    Some(crate::proto::devices::to_device_reply::Body::Ack(_))
                )
            ),
            "delivery reply operation mismatch"
        );
        let pending = self
            .pending
            .take()
            .ok_or_else(|| anyhow::anyhow!("missing delivery request"))?;
        let mut actions = Vec::new();
        match (pending.work.purpose, result.body) {
            (Purpose::Send, Some(crate::proto::devices::to_device_reply::Body::Send(reply))) => {
                ensure!(
                    canonical_uuid(&reply.delivery_id) && valid_counter(&reply.ordinal),
                    "invalid durable delivery receipt"
                );
                self.store.confirm_sent(pending.work.request.id())?;
                if let Some(message) = self.store.message_for_request(pending.work.request.id())
                    && self.store.message_confirmed(&message)
                {
                    actions.push(Action::State {
                        account: message.recipient_account_id,
                        id: message.message_id,
                        state: super::OlmDeliveryState::Sent,
                    });
                }
            }
            (Purpose::Pull, Some(crate::proto::devices::to_device_reply::Body::Pull(reply))) => {
                ensure!(
                    reply.messages.len() <= 16,
                    "encrypted inbox batch exceeds limit"
                );
                let mut groups: std::collections::BTreeMap<
                    String,
                    Vec<crate::proto::devices::ToDeviceEnvelope>,
                > = std::collections::BTreeMap::new();
                let mut previous = 0i64;
                for envelope in reply.messages {
                    ensure!(
                        canonical_uuid(&envelope.delivery_id) && valid_counter(&envelope.ordinal),
                        "invalid delivery identity"
                    );
                    let ordinal = envelope.ordinal.parse::<i64>()?;
                    ensure!(ordinal > previous, "encrypted deliveries are not ordered");
                    previous = ordinal;
                    ensure!(
                        canonical_uuid(&envelope.sender_account_id),
                        "invalid sender account"
                    );
                    groups
                        .entry(envelope.sender_account_id.clone())
                        .or_default()
                        .push(envelope);
                }
                for (account, envelopes) in groups {
                    self.device(
                        crate::proto::devices::device_request::Body::List(
                            crate::proto::devices::DeviceList {
                                account_id: account.clone(),
                            },
                        ),
                        Purpose::Receive { account, envelopes },
                    );
                }
                // Rate-limit even a nonempty batch; more messages are fetched on the next tick.
                self.next_poll = now + POLL;
            }
            (Purpose::Ack, Some(crate::proto::devices::to_device_reply::Body::Ack(reply))) => {
                let Request::Delivery(request) = pending.work.request else {
                    anyhow::bail!("invalid ACK request")
                };
                let Some(crate::proto::devices::to_device_request::Body::Ack(ack)) = request.body
                else {
                    anyhow::bail!("invalid ACK body")
                };
                ensure!(
                    reply.removed as usize <= ack.delivery_ids.len(),
                    "invalid encrypted ACK receipt"
                );
            }
            _ => anyhow::bail!("delivery reply operation mismatch"),
        }
        actions.extend(self.tick(now)?);
        Ok(actions)
    }
}

fn valid_counter(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('0')
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && value.parse::<i64>().is_ok_and(|value| value > 0)
}
