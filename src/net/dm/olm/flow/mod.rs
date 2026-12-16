//! Message-scoped failures and explicit identity replacement.
use super::{
    Action, Job, MAX_DEVICES, Machine, OlmDeliveryState, OlmSendFailure, Purpose, Result, VecDeque,
};

impl Machine {
    pub(super) fn directory_failure(
        &mut self,
        job: &Job,
        peers: &[crate::proto::devices::PublicDevice],
        actions: &mut Vec<Action>,
    ) -> Result<bool> {
        let reason = if peers.is_empty() {
            Some(OlmSendFailure::NoDevices)
        } else if peers.len() > MAX_DEVICES {
            Some(OlmSendFailure::TooManyDevices)
        } else {
            super::device::validate_directory(peers, &job.account)?;
            for peer in peers {
                self.observe_identity(peer, actions);
            }
            self.account_blocked(&job.account)
                .then_some(OlmSendFailure::IdentityChanged)
        };
        if let Some(reason) = reason {
            actions.push(Self::fail_job(job, reason));
            return Ok(true);
        }
        Ok(false)
    }

    pub(crate) fn failed_jobs(&self, reason: OlmSendFailure) -> Vec<Action> {
        let mut actions = Vec::new();
        let mut ids = std::collections::HashSet::new();
        for (account, id) in &self.terminal_jobs {
            if ids.insert((account.clone(), id.clone())) {
                actions.push(Action::Failed {
                    account: account.clone(),
                    id: id.clone(),
                    reason,
                });
            }
        }
        for job in self
            .jobs
            .iter()
            .chain(self.work.iter().filter_map(|work| work.purpose.job()))
            .chain(self.pending.as_ref().and_then(|p| p.work.purpose.job()))
        {
            if ids.insert((job.account.clone(), job.id.clone())) {
                actions.push(Self::fail_job(job, reason));
            }
        }
        for message in self.store.unconfirmed_messages() {
            if ids.insert((
                message.recipient_account_id.clone(),
                message.message_id.clone(),
            )) {
                actions.push(Action::Failed {
                    account: message.recipient_account_id,
                    id: message.message_id,
                    reason,
                });
            }
        }
        actions
    }

    pub(super) fn queued_jobs(&self) -> usize {
        self.jobs.len()
            + self
                .work
                .iter()
                .filter(|work| work.purpose.job().is_some())
                .count()
            + usize::from(
                self.pending
                    .as_ref()
                    .is_some_and(|p| p.work.purpose.job().is_some()),
            )
    }

    pub(super) fn account_blocked(&self, account: &str) -> bool {
        self.blocked
            .values()
            .any(|(_, replacement)| replacement.account_id == account)
    }

    pub(super) fn fail_job(job: &Job, reason: OlmSendFailure) -> Action {
        Action::Failed {
            account: job.account.clone(),
            id: job.id.clone(),
            reason,
        }
    }

    pub(super) fn observe_identity(
        &mut self,
        peer: &crate::proto::devices::PublicDevice,
        actions: &mut Vec<Action>,
    ) -> bool {
        let Some(expected) = self.store.identity_change(peer) else {
            return false;
        };
        if self.blocked.get(&peer.device_id) != Some(&(expected.clone(), peer.clone())) {
            self.blocked
                .insert(peer.device_id.clone(), (expected.clone(), peer.clone()));
            actions.push(Action::IdentityChanged {
                expected,
                replacement: peer.clone(),
            });
        }
        let mut kept = VecDeque::new();
        while let Some(job) = self.jobs.pop_front() {
            if job.account == peer.account_id {
                actions.push(Self::fail_job(&job, OlmSendFailure::IdentityChanged));
            } else {
                kept.push_back(job);
            }
        }
        self.jobs = kept;
        true
    }

    pub(crate) fn trust_device(
        &mut self,
        expected: &crate::proto::devices::PublicDevice,
        replacement: &crate::proto::devices::PublicDevice,
    ) -> Vec<Action> {
        let observed = self.blocked.get(&replacement.device_id)
            == Some(&(expected.clone(), replacement.clone()));
        let accepted =
            self.is_ready() && observed && self.store.trust_device(expected, replacement).is_ok();
        if accepted {
            self.blocked.remove(&replacement.device_id);
        }
        vec![Action::TrustResult {
            device: replacement.clone(),
            accepted,
        }]
    }

    pub(super) fn pending_progress(&self, state: OlmDeliveryState) -> Vec<Action> {
        let Some(pending) = &self.pending else {
            return Vec::new();
        };
        let message = self.store.message_for_request(pending.work.request.id());
        if let Some(message) = message {
            return vec![Action::State {
                account: message.recipient_account_id,
                id: message.message_id,
                state,
            }];
        }
        pending
            .work
            .purpose
            .job()
            .map(|job| {
                vec![Action::State {
                    account: job.account.clone(),
                    id: job.id.clone(),
                    state,
                }]
            })
            .unwrap_or_default()
    }
}

impl Purpose {
    pub(super) fn job(&self) -> Option<&Job> {
        match self {
            Self::Directory(job) => Some(job),
            Self::Claim {
                fanout: Some(fanout),
                ..
            } => Some(&fanout.job),
            _ => None,
        }
    }
}
