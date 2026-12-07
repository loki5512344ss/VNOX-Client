use super::{
    Action, Duration, Fanout, Instant, MAX_DEVICES, Machine, Purpose, REFILL, Request, Result,
    Work, ensure, valid_device, wire,
};

impl Machine {
    pub(crate) fn device_result(
        &mut self,
        response: wire::DeviceResult,
        now: Instant,
    ) -> Result<Vec<Action>> {
        let id = response.request_id.clone();
        let active = self
            .pending
            .as_ref()
            .filter(|pending| pending.work.request.id() == id)
            .and_then(|pending| pending.work.purpose.job())
            .map(|job| (job.account.clone(), job.id.clone()));
        let result = self.apply_device_result(response, now);
        if result.is_err()
            && !self.owns(&id)
            && let Some(active) = active
        {
            self.terminal_jobs.push(active);
        }
        result
    }

    fn apply_device_result(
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
                for message in self.store.history() {
                    if self.store.message_confirmed(&message) {
                        actions.push(Action::State {
                            account: message.recipient_account_id.clone(),
                            id: message.message_id.clone(),
                            state: super::OlmDeliveryState::Sent,
                        });
                    }
                    actions.push(Action::Message(message));
                }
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
                                let mut failures =
                                    self.failed_jobs(super::OlmSendFailure::StorageUnavailable);
                                failures.extend([
                                    Action::Unavailable,
                                    Action::Warning(format!(
                                        "encrypted key persistence failed; reopen the store safely: {error:#}"
                                    )),
                                ]);
                                return Ok(failures);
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
                if self.directory_failure(&job, &reply.devices, &mut actions)? {
                    actions.extend(self.tick(now)?);
                    return Ok(actions);
                }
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
                if self.observe_identity(&peer, &mut actions) {
                    actions.extend(self.tick(now)?);
                    return Ok(actions);
                }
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
                if let Some(changed) = reply
                    .device
                    .as_ref()
                    .filter(|device| **device != peer && valid_device(device, &peer.account_id))
                    && self.observe_identity(changed, &mut actions)
                {
                    if let Some(fanout) = fanout.as_ref() {
                        actions.push(Self::fail_job(
                            &fanout.job,
                            super::OlmSendFailure::IdentityChanged,
                        ));
                    }
                    actions.extend(self.tick(now)?);
                    return Ok(actions);
                }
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
                for peer in &reply.devices {
                    self.observe_identity(peer, &mut actions);
                }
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
                        .filter(|peer| !self.account_blocked(&peer.account_id))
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
                                let mut failures =
                                    self.failed_jobs(super::OlmSendFailure::StorageUnavailable);
                                failures.extend([
                                    Action::Unavailable,
                                    Action::Warning(format!(
                                        "encrypted receive persistence failed; no acknowledgement sent; reopen the store safely: {error:#}"
                                    )),
                                ]);
                                return Ok(failures);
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
}

pub(super) fn validate_directory(devices: &[wire::PublicDevice], account: &str) -> Result<()> {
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
