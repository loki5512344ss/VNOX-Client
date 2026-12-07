use super::{
    Action, Duration, Fanout, Instant, MAX_JOBS, Machine, POLL, Pending, Purpose, REFILL, Request,
    Result, TIMEOUT, Work, ensure, wire,
};

impl Machine {
    pub(crate) fn tick(&mut self, now: Instant) -> Result<Vec<Action>> {
        if let Some(request) = self
            .pending
            .as_ref()
            .filter(|pending| pending.retry_at.is_some_and(|deadline| now >= deadline))
            .map(|pending| pending.work.request.clone())
        {
            self.check_transmission(&request)?;
        }
        if let Some(pending) = self.pending.as_mut() {
            if let Some(deadline) = pending.retry_at {
                if now >= deadline {
                    pending.retry_at = None;
                    pending.sent = now;
                    return Ok(vec![Action::Request(pending.work.request.clone())]);
                }
            } else if now.saturating_duration_since(pending.sent) >= TIMEOUT {
                if matches!(pending.work.purpose, Purpose::Publish) {
                    self.pending = None;
                    self.next_refill = now + Duration::from_secs(2);
                    return Ok(vec![Action::Warning("encrypted prekey publication outcome is uncertain; checking count before generating fresh keys".into())]);
                }
                pending.failures = pending.failures.saturating_add(1);
                if pending.failures >= 3 && matches!(pending.work.purpose, Purpose::Directory(_)) {
                    let Some(Pending {
                        work:
                            Work {
                                purpose: Purpose::Directory(job),
                                ..
                            },
                        ..
                    }) = self.pending.take()
                    else {
                        anyhow::bail!("pending directory disappeared during timeout handling");
                    };
                    let mut actions = vec![Self::fail_job(&job, super::OlmSendFailure::Timeout)];
                    actions.extend(self.tick(now)?);
                    return Ok(actions);
                }
                pending.retry_at = Some(now + retry_delay(pending.failures));
                let mut actions = self.pending_progress(super::OlmDeliveryState::Retrying);
                actions.push(Action::Warning(
                    "encrypted messaging request timed out; durable operation will retry".into(),
                ));
                return Ok(actions);
            }
            return Ok(Vec::new());
        }
        if self.work.is_empty() && self.ready {
            // Poll before accepting more outgoing work so a busy sender still receives replies.
            if now >= self.next_poll {
                self.next_poll = now + POLL;
                self.delivery(
                    wire::to_device_request::Body::Pull(wire::ToDevicePull { limit: 16 }),
                    Purpose::Pull,
                );
            } else if now >= self.next_refill {
                self.next_refill = now + REFILL;
                self.device(
                    wire::device_request::Body::PrekeyCount(wire::DevicePrekeyCount {}),
                    Purpose::Count,
                );
            } else {
                self.recover();
                if self.work.is_empty()
                    && let Some(job) = self.jobs.pop_front()
                {
                    self.device(
                        wire::device_request::Body::List(wire::DeviceList {
                            account_id: job.account.clone(),
                        }),
                        Purpose::Directory(job),
                    );
                }
            }
        }
        while let Some(work) = self.work.pop_front() {
            let blocked_account = match &work.purpose {
                Purpose::Recover(request) => match &request.body {
                    Some(wire::device_request::Body::ClaimPrekey(claim)) => Some(&claim.account_id),
                    _ => None,
                },
                _ => None,
            }
            .or(match &work.request {
                Request::Delivery(request) => match &request.body {
                    Some(wire::to_device_request::Body::Send(send)) => {
                        Some(&send.recipient_account_id)
                    }
                    _ => None,
                },
                Request::Device(request) => match &request.body {
                    Some(wire::device_request::Body::ClaimPrekey(claim)) => Some(&claim.account_id),
                    _ => None,
                },
            });
            if blocked_account.is_some_and(|account| self.account_blocked(account)) {
                continue;
            }
            let request = work.request.clone();
            self.check_transmission(&request)?;
            self.pending = Some(Pending {
                work,
                sent: now,
                retry_at: None,
                failures: 0,
            });
            return Ok(vec![Action::Request(request)]);
        }
        Ok(Vec::new())
    }

    pub(crate) fn check_transmission(&mut self, request: &Request) -> Result<()> {
        let durable = match request {
            Request::Device(request) => matches!(
                request.body,
                Some(wire::device_request::Body::ClaimPrekey(_))
            ),
            Request::Delivery(request) => {
                matches!(request.body, Some(wire::to_device_request::Body::Send(_)))
            }
        };
        if durable && let Err(error) = self.store.check_retry(request.id()) {
            self.stop();
            return Err(error.context("durable encrypted retry is no longer eligible; uncertain records retained for explicit recovery"));
        }
        Ok(())
    }

    pub(super) fn device(&mut self, body: wire::device_request::Body, purpose: Purpose) {
        self.work.push_back(Work {
            request: Request::Device(wire::DeviceRequest {
                request_id: uuid::Uuid::new_v4().to_string(),
                body: Some(body),
            }),
            purpose,
        });
    }

    pub(super) fn delivery(&mut self, body: wire::to_device_request::Body, purpose: Purpose) {
        self.work.push_back(Work {
            request: Request::Delivery(wire::ToDeviceRequest {
                request_id: uuid::Uuid::new_v4().to_string(),
                body: Some(body),
            }),
            purpose,
        });
    }

    pub(super) fn prepare(&mut self, mut fanout: Fanout, actions: &mut Vec<Action>) -> Result<()> {
        while let Some(peer) = fanout.peers.get(fanout.next) {
            if !self.store.has_session(&peer.account_id, &peer.device_id) {
                let request = self.store.pending_claim(peer)?;
                self.work.push_back(Work {
                    request: Request::Device(request),
                    purpose: Purpose::Claim {
                        peer: peer.clone(),
                        fanout: Some(fanout),
                    },
                });
                return Ok(());
            }
            self.store.ensure_session(peer, None)?;
            fanout.next += 1;
        }
        let job = fanout.job;
        let own = self
            .account
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("Olm account is unbound"))?;
        self.store
            .prepare_fanout(own, &fanout.peers, &job.id, &job.content, job.timestamp)?;
        if let Some(message) = self.store.history().into_iter().find(|message| {
            message.message_id == job.id && message.recipient_account_id == job.account
        }) {
            actions.push(Action::Message(message));
        }
        Ok(())
    }

    pub(super) fn recover(&mut self) {
        // Refill after each bounded window drains. Confirmed sends/claims disappear
        // from the durable accessors, so later windows cannot be starved or replayed.
        let mut ids = std::collections::HashSet::new();
        for claim in self.store.claims() {
            if self.work.len() >= MAX_JOBS {
                break;
            }
            if !ids.insert(claim.request_id.clone()) {
                continue;
            }
            if let Some(wire::device_request::Body::ClaimPrekey(target)) = claim.body.as_ref() {
                if self.account_blocked(&target.account_id) {
                    continue;
                }
                self.device(
                    wire::device_request::Body::List(wire::DeviceList {
                        account_id: target.account_id.clone(),
                    }),
                    Purpose::Recover(claim),
                );
            }
        }
        for request in self.store.pending() {
            if let Some(wire::to_device_request::Body::Send(send)) = &request.body
                && self.account_blocked(&send.recipient_account_id)
            {
                continue;
            }
            if self.work.len() >= MAX_JOBS {
                break;
            }
            if ids.insert(request.request_id.clone()) {
                self.work.push_back(Work {
                    request: Request::Delivery(request),
                    purpose: Purpose::Send,
                });
            }
        }
    }

    pub(super) fn application_error(
        &mut self,
        error: wire::Phase1Error,
        now: Instant,
    ) -> Result<Vec<Action>> {
        ensure!(
            wire::Phase1ErrorCode::try_from(error.code).is_ok() && error.code != 0,
            "invalid Phase 1 error code"
        );
        if matches!(
            wire::Phase1ErrorCode::try_from(error.code),
            Ok(wire::Phase1ErrorCode::CapabilityRequired
                | wire::Phase1ErrorCode::Unauthorized
                | wire::Phase1ErrorCode::Forbidden
                | wire::Phase1ErrorCode::Conflict
                | wire::Phase1ErrorCode::InvalidRequest)
        ) {
            let mut actions = self.failed_jobs(super::OlmSendFailure::GatewayRejected);
            self.ready = false;
            self.pending = None;
            self.work.clear();
            self.jobs.clear();
            actions.extend([
                Action::Unavailable,
                Action::Warning(format!(
                    "encrypted messaging stopped (gateway error {})",
                    error.code
                )),
            ]);
            return Ok(actions);
        }
        let pending = self
            .pending
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("unexpected encrypted messaging error"))?;
        pending.failures = pending.failures.saturating_add(1);
        if matches!(pending.work.purpose, Purpose::Publish) {
            // Publish is not idempotent: never replay potentially consumed key material.
            self.pending = None;
            self.next_refill = now + REFILL;
            self.next_poll = now + POLL;
        } else {
            pending.retry_at = Some(now + retry_delay(pending.failures));
        }
        Ok(vec![Action::Warning(format!(
            "encrypted messaging delayed (gateway error {}); retrying with backoff",
            error.code
        ))])
    }

    /// Stop cryptographic work on an invalid response while keeping the ordinary session usable.
    pub(crate) fn stop(&mut self) {
        self.terminal_jobs = self
            .failed_jobs(super::OlmSendFailure::StorageUnavailable)
            .into_iter()
            .filter_map(|action| match action {
                Action::Failed { account, id, .. } => Some((account, id)),
                _ => None,
            })
            .collect();
        self.ready = false;
        self.pending = None;
        self.work.clear();
        self.jobs.clear();
    }
}

fn retry_delay(failures: u32) -> Duration {
    Duration::from_secs(1u64 << failures.min(6))
}
