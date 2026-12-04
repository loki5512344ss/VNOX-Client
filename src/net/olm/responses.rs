use super::{
    Action, Duration, Fanout, Instant, MAX_DEVICES, Machine, POLL, Purpose, REFILL, Request,
    Result, Work, canonical_uuid, ensure, valid_device, wire,
};

impl Machine {
    pub(crate) fn device_result(
        &mut self,
        response: wire::DeviceResult,
        now: Instant,
    ) -> Result<Vec<Action>> {
        let pending = self
            .pending
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("unsolicited device result"))?;
        ensure!(
            matches!(pending.work.request, Request::Device(_))
                && pending.work.request.id() == response.request_id,
            "device reply correlation mismatch"
        );
        let result = match response.outcome {
            Some(wire::device_result::Outcome::Error(error)) => {
                return self.application_error(error, now);
            }
            Some(wire::device_result::Outcome::Result(result)) => result,
            None => anyhow::bail!("missing device result outcome"),
        };
        // Validate the nested operation before taking or advancing the pending work.
        let valid = matches!(
            (&pending.work.purpose, &result.body),
            (
                Purpose::Register,
                Some(wire::device_reply::Body::Register(_))
            ) | (
                Purpose::Count,
                Some(wire::device_reply::Body::PrekeyCount(_))
            ) | (
                Purpose::Publish,
                Some(wire::device_reply::Body::PublishPrekeys(_))
            ) | (
                Purpose::Directory(_) | Purpose::Recover(_) | Purpose::Receive { .. },
                Some(wire::device_reply::Body::List(_))
            ) | (
                Purpose::Claim { .. },
                Some(wire::device_reply::Body::ClaimPrekey(_))
            )
        );
        ensure!(valid, "device reply operation mismatch");
        let pending = self
            .pending
            .take()
            .ok_or_else(|| anyhow::anyhow!("missing device request"))?;
        let mut actions = Vec::new();
        match (pending.work.purpose, result.body) {
            (Purpose::Register, Some(wire::device_reply::Body::Register(reply))) => {
                let own = reply
                    .device
                    .ok_or_else(|| anyhow::anyhow!("missing registered device"))?;
                ensure!(
                    valid_device(&own, &own.account_id)
                        && own.device_id == self.device_id
                        && own.bundle == Some(self.store.bundle()),
                    "registered device identity or bundle mismatch"
                );
                self.store.bind_account(&own.account_id)?;
                self.account = Some(own.account_id.clone());
                self.ready = true;
                actions.push(Action::Ready(own.account_id));
                actions.extend(self.store.history().into_iter().map(Action::Message));
                self.device(
                    wire::device_request::Body::PrekeyCount(wire::DevicePrekeyCount {}),
                    Purpose::Count,
                );
                self.next_refill = now + REFILL;
            }
            (Purpose::Count, Some(wire::device_reply::Body::PrekeyCount(reply))) => {
                ensure!(reply.available <= 100, "invalid available prekey count");
                if reply.available < 8 {
                    // Library capacity includes consumed keys whose initial messages have not arrived.
                    match self.store.generate_prekeys((32 - reply.available) as usize) {
                        Ok(prekeys) => self.device(
                            wire::device_request::Body::PublishPrekeys(
                                wire::DevicePublishPrekeys { prekeys },
                            ),
                            Purpose::Publish,
                        ),
                        Err(error) => {
                            if self.store.is_poisoned() {
                                self.stop();
                                return Ok(vec![
                                    Action::Unavailable,
                                    Action::Warning(format!(
                                        "encrypted key persistence failed; reopen the store safely: {error:#}"
                                    )),
                                ]);
                            }
                            actions.push(Action::Warning("encrypted receive prekey refill is deferred; retained private keys were preserved".into()));
                        }
                    }
                }
            }
            (Purpose::Publish, Some(wire::device_reply::Body::PublishPrekeys(reply))) => {
                ensure!(reply.available <= 100, "invalid published prekey count");
            }
            (Purpose::Directory(job), Some(wire::device_reply::Body::List(reply))) => {
                validate_directory(&reply.devices, &job.account)?;
                ensure!(
                    !reply.devices.is_empty(),
                    "recipient has no registered encryption devices"
                );
                self.prepare(
                    Fanout {
                        job,
                        peers: reply.devices,
                        next: 0,
                    },
                    &mut actions,
                )?;
            }
            (Purpose::Recover(claim), Some(wire::device_reply::Body::List(reply))) => {
                self.check_transmission(&Request::Device(claim.clone()))?;
                let Some(wire::device_request::Body::ClaimPrekey(target)) = claim.body.as_ref()
                else {
                    anyhow::bail!("invalid durable claim")
                };
                validate_directory(&reply.devices, &target.account_id)?;
                let peer = reply
                    .devices
                    .into_iter()
                    .find(|peer| peer.device_id == target.device_id)
                    .ok_or_else(|| anyhow::anyhow!("durable claim target disappeared"))?;
                // Reuses the stored request and verifies the immutable peer bundle.
                let request = if self.store.has_session(&peer.account_id, &peer.device_id) {
                    // An inbound bootstrap may have arrived before a previous
                    // process lost its claim reply. Validate its immutable pin,
                    // then replay the retained claim to clear it atomically.
                    self.store.ensure_session(&peer, None)?;
                    claim.clone()
                } else {
                    self.store.pending_claim(&peer)?
                };
                ensure!(request == claim, "durable claim request changed");
                self.work.push_back(Work {
                    request: Request::Device(request),
                    purpose: Purpose::Claim { peer, fanout: None },
                });
            }
            (
                Purpose::Claim { peer, fanout },
                Some(wire::device_reply::Body::ClaimPrekey(reply)),
            ) => {
                ensure!(
                    reply.device.as_ref() == Some(&peer),
                    "claimed device changed since discovery"
                );
                let prekey = reply
                    .prekey
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("missing claimed one-time key"))?;
                self.store.ensure_session(&peer, Some(prekey))?;
                if let Some(fanout) = fanout {
                    self.prepare(fanout, &mut actions)?;
                }
            }
            (
                Purpose::Receive { account, envelopes },
                Some(wire::device_reply::Body::List(reply)),
            ) => {
                validate_directory(&reply.devices, &account)?;
                let own = self
                    .account
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("Olm account is unbound"))?
                    .to_owned();
                let mut ack = Vec::new();
                for envelope in envelopes {
                    let peer = reply
                        .devices
                        .iter()
                        .find(|peer| peer.device_id == envelope.sender_device_id);
                    let received = peer
                        .ok_or_else(|| anyhow::anyhow!("unknown encrypted sender device"))
                        .and_then(|peer| self.store.receive(&own, &envelope, peer));
                    match received {
                        Ok(message) => {
                            if let Some(message) = message {
                                actions.push(Action::Message(message));
                            }
                            ack.push(envelope.delivery_id);
                        }
                        Err(error) => {
                            if self.store.is_poisoned() {
                                self.stop();
                                return Ok(vec![
                                    Action::Unavailable,
                                    Action::Warning(format!(
                                        "encrypted receive persistence failed; no acknowledgement sent; reopen the store safely: {error:#}"
                                    )),
                                ]);
                            }
                            // A failed ciphertext remains on the gateway. Do not repeatedly ratchet or spin on it.
                            self.next_poll = now + Duration::from_secs(60);
                            actions.push(Action::Warning("encrypted message could not be authenticated or saved; it was not acknowledged".into()));
                        }
                    }
                }
                if !ack.is_empty() {
                    self.delivery(
                        wire::to_device_request::Body::Ack(wire::ToDeviceAck { delivery_ids: ack }),
                        Purpose::Ack,
                    );
                }
            }
            _ => anyhow::bail!("device reply operation mismatch"),
        }
        actions.extend(self.tick(now)?);
        Ok(actions)
    }

    pub(crate) fn delivery_result(
        &mut self,
        response: wire::ToDeviceResult,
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
            Some(wire::to_device_result::Outcome::Error(error)) => {
                return self.application_error(error, now);
            }
            Some(wire::to_device_result::Outcome::Result(result)) => result,
            None => anyhow::bail!("missing delivery result outcome"),
        };
        ensure!(
            matches!(
                (&pending.work.purpose, &result.body),
                (Purpose::Send, Some(wire::to_device_reply::Body::Send(_)))
                    | (Purpose::Pull, Some(wire::to_device_reply::Body::Pull(_)))
                    | (Purpose::Ack, Some(wire::to_device_reply::Body::Ack(_)))
            ),
            "delivery reply operation mismatch"
        );
        let pending = self
            .pending
            .take()
            .ok_or_else(|| anyhow::anyhow!("missing delivery request"))?;
        match (pending.work.purpose, result.body) {
            (Purpose::Send, Some(wire::to_device_reply::Body::Send(reply))) => {
                ensure!(
                    canonical_uuid(&reply.delivery_id) && valid_counter(&reply.ordinal),
                    "invalid durable delivery receipt"
                );
                self.store.confirm_sent(pending.work.request.id())?;
            }
            (Purpose::Pull, Some(wire::to_device_reply::Body::Pull(reply))) => {
                ensure!(
                    reply.messages.len() <= 16,
                    "encrypted inbox batch exceeds limit"
                );
                let mut groups: std::collections::BTreeMap<String, Vec<wire::ToDeviceEnvelope>> =
                    std::collections::BTreeMap::new();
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
                        wire::device_request::Body::List(wire::DeviceList {
                            account_id: account.clone(),
                        }),
                        Purpose::Receive { account, envelopes },
                    );
                }
                // Rate-limit even a nonempty batch; more messages are fetched on the next tick.
                self.next_poll = now + POLL;
            }
            (Purpose::Ack, Some(wire::to_device_reply::Body::Ack(reply))) => {
                let Request::Delivery(request) = pending.work.request else {
                    anyhow::bail!("invalid ACK request")
                };
                let Some(wire::to_device_request::Body::Ack(ack)) = request.body else {
                    anyhow::bail!("invalid ACK body")
                };
                ensure!(
                    reply.removed as usize <= ack.delivery_ids.len(),
                    "invalid encrypted ACK receipt"
                );
            }
            _ => anyhow::bail!("delivery reply operation mismatch"),
        }
        self.tick(now)
    }
}

fn validate_directory(devices: &[wire::PublicDevice], account: &str) -> Result<()> {
    ensure!(
        devices.len() <= MAX_DEVICES,
        "recipient device directory exceeds client safety bound"
    );
    let mut ids = std::collections::HashSet::new();
    ensure!(
        devices
            .iter()
            .all(|peer| valid_device(peer, account) && ids.insert(&peer.device_id)),
        "invalid or duplicate directory device"
    );
    Ok(())
}

fn valid_counter(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('0')
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && value.parse::<i64>().is_ok_and(|value| value > 0)
}
