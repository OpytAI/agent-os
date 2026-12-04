//! Runtime-owned kernel identities. Child resources use the same namespace,
//! kind, generation, and slot encoding as runtime handles.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, Weak};

use embedder_rust::{
    self as contract, CarriedOperation, ConnectionAttachment, ConnectionIdentity, ConnectionOrigin,
    ConnectionPolicyAttachment, EffectEvent, EffectTranscriptEntry, HostCallAttachment,
    LiveAttachmentManifest, SnapshotAttachmentManifest,
};
use host::output_queue::{OutputQueue, OutputRecord, OutputStats, QueueSink, LOG, STDERR, STDOUT};
use host::{
    ConnectionCredential, ConnectionPolicyAction, ConnectionPolicyOwner, ConnectionPolicyRule,
    ConnectionPolicySet, ConnectionRegistry, ControlRetryAction, ExecOptions, HostToolDef,
    KernelCacheLimit, KernelHost, KernelHostBuilder, KernelModuleCache, NativeCatalogUpdate,
    RealNet, SnapshotDescription, StreamSink, TickState, VerifiedBase,
};
use sha2::{Digest, Sha256};

use super::ambient::{Ambient, AmbientInputs};
use super::notifier::{Notifier, WakeCallback};
use super::operations::OperationRecord;
use super::relay::{EffectBody, Relay, RelayLimits};
use super::{pack_kind, unpack, MAX_GENERATION, MAX_INDEX};

pub const KERNEL_KIND: u8 = 2;
pub const VM_KIND: u8 = 3;
pub const OUTPUT_KIND: u8 = 4;
pub const BASELINE_KIND: u8 = 5;
pub const SNAPSHOT_KIND: u8 = 6;
pub const OPERATION_KIND: u8 = 7;
pub const PLAN_KIND: u8 = 8;
pub const EFFECT_KIND: u8 = 9;
pub const SOCKET_KIND: u8 = 10;
const MAX_PLAN_DEFINITION_BYTES: usize = contract::MC_HOST_HARD_MAX_PLAN_DEFINITION_BYTES as usize;

#[derive(Clone, Copy)]
pub struct RuntimeLimits {
    pub max_vms: usize,
    pub max_drive_ticks: u32,
    pub max_output_bytes: usize,
    pub max_output_records: usize,
    pub max_snapshot_bytes: usize,
    pub max_snapshot_total_bytes: usize,
    pub max_operations_per_vm: usize,
    pub relay: RelayLimits,
    pub wake: Option<WakeCallback>,
    pub wake_user_data: usize,
    pub max_kernels: usize,
    pub max_kernel_bytes: usize,
    pub max_compiled_modules: usize,
    pub max_image_bytes: usize,
    pub max_snapshot_handles: usize,
    pub max_operation_result_bytes: usize,
    pub max_message_bytes: usize,
    pub max_plans: usize,
    pub max_layers: usize,
    pub max_terminal_input_bytes: usize,
}

impl RuntimeLimits {
    pub fn new(
        max_vms: u32,
        max_drive_ticks: u32,
        max_output_bytes: u32,
        max_output_records: u32,
        max_snapshot_bytes: u32,
        max_snapshot_total_bytes: u32,
        max_operations_per_vm: u32,
        max_effect_events: u32,
        max_effect_bytes: u32,
        max_effect_response_bytes: u32,
        max_ws_sockets: u32,
        max_ws_incoming_bytes: u32,
        wake: Option<WakeCallback>,
        wake_user_data: usize,
        max_kernels: u32,
        max_kernel_bytes: u32,
        max_compiled_modules: u32,
        max_image_bytes: u32,
        max_snapshot_handles: u32,
        max_operation_result_bytes: u32,
        max_message_bytes: u32,
        max_effect_event_bytes: u32,
        max_effect_single_response_bytes: u32,
        max_plans: u32,
        max_layers: u32,
        max_terminal_input_bytes: u32,
    ) -> Result<Self, u32> {
        // Counts and aggregate byte quotas are the application's to set. Only a
        // single frame has a hard maximum, because the wire format bounds it.
        if max_operation_result_bytes > contract::MC_HOST_HARD_MAX_OPERATION_RESULT_BYTES
            || max_message_bytes > contract::MC_HOST_HARD_MAX_MESSAGE_BYTES
            || max_effect_event_bytes > contract::MC_HOST_HARD_MAX_EFFECT_EVENT_BYTES
            || max_effect_single_response_bytes
                > contract::MC_HOST_HARD_MAX_EFFECT_SINGLE_RESPONSE_BYTES
        {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        if (max_output_bytes != 0 && max_output_bytes < 4)
            || (max_output_records != 0 && max_output_records < 4)
            || (max_effect_bytes != 0 && max_effect_bytes < 4)
            || (max_operation_result_bytes != 0 && max_operation_result_bytes < 64)
            || (max_message_bytes != 0 && max_message_bytes < 128)
            || (max_effect_event_bytes != 0 && max_effect_event_bytes < 4)
        {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        let max_message_bytes = if max_message_bytes == 0 {
            contract::MC_HOST_DEFAULT_MAX_MESSAGE_BYTES
        } else {
            max_message_bytes
        } as usize;
        Ok(Self {
            max_vms: if max_vms == 0 {
                contract::MC_HOST_DEFAULT_MAX_VMS as usize
            } else {
                max_vms as usize
            },
            max_drive_ticks: if max_drive_ticks == 0 {
                contract::MC_HOST_DEFAULT_MAX_DRIVE_TICKS
            } else {
                max_drive_ticks
            },
            max_output_bytes: if max_output_bytes == 0 {
                contract::MC_HOST_DEFAULT_MAX_OUTPUT_BYTES as usize
            } else {
                max_output_bytes as usize
            },
            max_output_records: if max_output_records == 0 {
                contract::MC_HOST_DEFAULT_MAX_OUTPUT_RECORDS as usize
            } else {
                max_output_records as usize
            },
            max_snapshot_bytes: if max_snapshot_bytes == 0 {
                contract::MC_HOST_DEFAULT_MAX_SNAPSHOT_BYTES as usize
            } else {
                max_snapshot_bytes as usize
            },
            max_snapshot_total_bytes: if max_snapshot_total_bytes == 0 {
                contract::MC_HOST_DEFAULT_MAX_SNAPSHOT_TOTAL_BYTES as usize
            } else {
                max_snapshot_total_bytes as usize
            },
            max_operations_per_vm: if max_operations_per_vm == 0 {
                contract::MC_HOST_DEFAULT_MAX_OPERATIONS_PER_VM as usize
            } else {
                max_operations_per_vm as usize
            },
            relay: RelayLimits {
                max_events: if max_effect_events == 0 {
                    contract::MC_HOST_DEFAULT_MAX_EFFECT_EVENTS
                } else {
                    max_effect_events
                } as usize,
                max_event_bytes: (if max_effect_bytes == 0 {
                    contract::MC_HOST_DEFAULT_MAX_EFFECT_BYTES
                } else {
                    max_effect_bytes
                } as usize)
                    .min(max_message_bytes.saturating_sub(64)),
                max_single_event_bytes: (if max_effect_event_bytes == 0 {
                    contract::MC_HOST_DEFAULT_MAX_EFFECT_EVENT_BYTES
                } else {
                    max_effect_event_bytes
                } as usize)
                    .min(max_message_bytes.saturating_sub(64)),
                max_total_response_bytes: if max_effect_response_bytes == 0 {
                    contract::MC_HOST_DEFAULT_MAX_EFFECT_RESPONSE_BYTES
                } else {
                    max_effect_response_bytes
                } as usize,
                max_single_response_bytes: if max_effect_single_response_bytes == 0 {
                    contract::MC_HOST_DEFAULT_MAX_EFFECT_SINGLE_RESPONSE_BYTES
                } else {
                    max_effect_single_response_bytes
                } as usize,
                max_ws_sockets: if max_ws_sockets == 0 {
                    contract::MC_HOST_DEFAULT_MAX_WS_SOCKETS
                } else {
                    max_ws_sockets
                } as usize,
                max_ws_incoming_bytes: if max_ws_incoming_bytes == 0 {
                    contract::MC_HOST_DEFAULT_MAX_WS_INCOMING_BYTES
                } else {
                    max_ws_incoming_bytes
                } as usize,
            },
            wake,
            wake_user_data,
            max_kernels: if max_kernels == 0 {
                contract::MC_HOST_DEFAULT_MAX_KERNELS
            } else {
                max_kernels
            } as usize,
            max_kernel_bytes: if max_kernel_bytes == 0 {
                contract::MC_HOST_DEFAULT_MAX_KERNEL_BYTES
            } else {
                max_kernel_bytes
            } as usize,
            max_compiled_modules: if max_compiled_modules == 0 {
                contract::MC_HOST_DEFAULT_MAX_COMPILED_MODULES
            } else {
                max_compiled_modules
            } as usize,
            max_image_bytes: if max_image_bytes == 0 {
                contract::MC_HOST_DEFAULT_MAX_IMAGE_BYTES
            } else {
                max_image_bytes
            } as usize,
            max_snapshot_handles: if max_snapshot_handles == 0 {
                contract::MC_HOST_DEFAULT_MAX_SNAPSHOT_HANDLES
            } else {
                max_snapshot_handles
            } as usize,
            max_operation_result_bytes: (if max_operation_result_bytes == 0 {
                contract::MC_HOST_DEFAULT_MAX_OPERATION_RESULT_BYTES
            } else {
                max_operation_result_bytes
            } as usize)
                .min(max_message_bytes),
            max_message_bytes,
            max_plans: if max_plans == 0 {
                contract::MC_HOST_DEFAULT_MAX_PLANS
            } else {
                max_plans
            } as usize,
            max_layers: if max_layers == 0 {
                contract::MC_HOST_DEFAULT_MAX_LAYERS
            } else {
                max_layers
            } as usize,
            max_terminal_input_bytes: if max_terminal_input_bytes == 0 {
                contract::MC_HOST_DEFAULT_MAX_TERMINAL_INPUT_BYTES
            } else {
                max_terminal_input_bytes
            } as usize,
        })
    }
}

#[derive(Clone, Default)]
struct PlanRecord {
    definition_bytes: usize,
    routes: BTreeMap<String, String>,
    host_tools: Vec<HostToolDef>,
    persist_identity: Option<String>,
    http_identity: Option<String>,
    native_net: bool,
    connections: ConnectionRegistry,
    connection_identities: BTreeMap<String, Vec<String>>,
    policies: Vec<ConnectionPolicyRule>,
    sealed: bool,
}

impl PlanRecord {
    fn charge_definition(&mut self, bytes: usize) -> Result<(), u32> {
        self.definition_bytes = self
            .definition_bytes
            .checked_add(bytes)
            .filter(|total| *total <= MAX_PLAN_DEFINITION_BYTES)
            .ok_or(contract::MC_HOST_RESOURCE_LIMIT)?;
        Ok(())
    }
}

fn policy_digest(policies: &[ConnectionPolicyRule]) -> Option<Vec<u8>> {
    if policies.is_empty() {
        return None;
    }
    let mut hasher = Sha256::new();
    for rule in policies {
        let frame = ConnectionPolicyAttachment {
            owner: match rule.owner {
                ConnectionPolicyOwner::Org => "org",
                ConnectionPolicyOwner::User => "user",
            }
            .into(),
            pattern: rule.pattern.clone(),
            action: match rule.action {
                ConnectionPolicyAction::Approve => "approve",
                ConnectionPolicyAction::RequireApproval => "require_approval",
                ConnectionPolicyAction::Block => "block",
            }
            .into(),
        }
        .encode();
        hasher.update((frame.len() as u64).to_le_bytes());
        hasher.update(frame);
    }
    Some(hasher.finalize().to_vec())
}

fn live_manifest(plan: Option<&PlanRecord>) -> LiveAttachmentManifest {
    LiveAttachmentManifest {
        routes: plan.map_or_else(Vec::new, |plan| {
            plan.routes
                .iter()
                .map(|(name, identity)| HostCallAttachment {
                    name: name.clone(),
                    identity: identity.clone(),
                })
                .collect()
        }),
        persist_identity: plan.and_then(|plan| plan.persist_identity.clone()),
        http_identity: plan.and_then(|plan| plan.http_identity.clone()),
        native_net: plan.is_some_and(|plan| plan.native_net),
        policy_digest: plan.and_then(|plan| policy_digest(&plan.policies)),
        connections: plan.map_or_else(Vec::new, |plan| {
            plan.connection_identities
                .iter()
                .map(|(reference, origins)| ConnectionIdentity {
                    reference: reference.clone(),
                    origins: origins
                        .iter()
                        .cloned()
                        .map(|value| ConnectionOrigin { value })
                        .collect(),
                })
                .collect()
        }),
    }
}

struct EffectRecord {
    vm: u64,
    event_id: u64,
    kind: u32,
    socket: Option<u64>,
    /// The handle the VM's relay knows this effect by, when it is not this
    /// record's own: an effect leased by a replay keeps the handle its
    /// recording gave it, which belongs to the runtime that recorded it.
    identity: Option<u64>,
}

struct SocketRecord {
    vm: u64,
    bridge_handle: i32,
}

struct Slot<T> {
    generation: u32,
    value: Option<T>,
    retired: bool,
}

struct HandleTable<T> {
    kind: u8,
    slots: Vec<Slot<T>>,
    free: Vec<usize>,
    live: usize,
}

impl<T> HandleTable<T> {
    fn new(kind: u8) -> Self {
        Self {
            kind,
            slots: Vec::new(),
            free: Vec::new(),
            live: 0,
        }
    }

    fn insert(&mut self, namespace: u16, value: T) -> Result<u64, u32> {
        let index = if let Some(index) = self.free.pop() {
            index
        } else {
            if self.slots.len() >= MAX_INDEX {
                return Err(contract::MC_HOST_RESOURCE_LIMIT);
            }
            self.slots.push(Slot {
                generation: 1,
                value: None,
                retired: false,
            });
            self.slots.len() - 1
        };
        let slot = &mut self.slots[index];
        if slot.retired || slot.value.is_some() {
            return Err(contract::MC_HOST_INTERNAL);
        }
        slot.value = Some(value);
        self.live += 1;
        Ok(pack_kind(namespace, self.kind, slot.generation, index))
    }

    fn slot_mut(&mut self, namespace: u16, handle: u64) -> Result<(usize, &mut Slot<T>), u32> {
        let (actual_namespace, kind, generation, index) =
            unpack(handle).ok_or(contract::MC_HOST_STALE_HANDLE)?;
        if kind != self.kind {
            return Err(contract::MC_HOST_WRONG_KIND);
        }
        if actual_namespace != namespace {
            return Err(contract::MC_HOST_STALE_HANDLE);
        }
        let slot = self
            .slots
            .get_mut(index)
            .ok_or(contract::MC_HOST_STALE_HANDLE)?;
        if slot.generation != generation || slot.value.is_none() {
            return Err(contract::MC_HOST_STALE_HANDLE);
        }
        Ok((index, slot))
    }

    fn values(&self) -> impl Iterator<Item = &T> {
        self.slots.iter().filter_map(|slot| slot.value.as_ref())
    }

    /// The handle of the first live value that `matches`.
    fn find(&self, namespace: u16, mut matches: impl FnMut(&T) -> bool) -> Option<u64> {
        self.slots.iter().enumerate().find_map(|(index, slot)| {
            slot.value
                .as_ref()
                .filter(|value| matches(value))
                .map(|_| pack_kind(namespace, self.kind, slot.generation, index))
        })
    }

    fn get(&mut self, namespace: u16, handle: u64) -> Result<&T, u32> {
        Ok(self
            .slot_mut(namespace, handle)?
            .1
            .value
            .as_ref()
            .expect("validated slot"))
    }

    fn get_mut(&mut self, namespace: u16, handle: u64) -> Result<&mut T, u32> {
        Ok(self
            .slot_mut(namespace, handle)?
            .1
            .value
            .as_mut()
            .expect("validated slot"))
    }

    fn remove(&mut self, namespace: u16, handle: u64) -> Result<T, u32> {
        let (index, slot) = self.slot_mut(namespace, handle)?;
        let value = slot.value.take().expect("validated slot");
        if slot.generation == MAX_GENERATION {
            slot.retired = true;
        } else {
            slot.generation += 1;
            self.free.push(index);
        }
        self.live -= 1;
        Ok(value)
    }

    fn retire_where(&mut self, mut matches: impl FnMut(&T) -> bool) {
        for (index, slot) in self.slots.iter_mut().enumerate() {
            if !slot.value.as_ref().is_some_and(&mut matches) {
                continue;
            }
            slot.value = None;
            if slot.generation == MAX_GENERATION {
                slot.retired = true;
            } else {
                slot.generation += 1;
                self.free.push(index);
            }
            self.live -= 1;
        }
    }
}

struct KernelRecord {
    bytes: Arc<[u8]>,
    digest: [u8; 32],
    pins: usize,
}

pub struct VmRecord {
    kernel_handle: u64,
    // Present exactly for deterministic VMs.
    ambient: Option<Ambient>,
    host: Mutex<Option<KernelHost>>,
    pub output: Arc<OutputQueue>,
    observed: Mutex<VmObserved>,
    operations: Mutex<Vec<Weak<OperationRecord>>>,
    relay: Option<Arc<Relay>>,
    attachments: Mutex<Option<PlanRecord>>,
    max_drive_ticks: u32,
    // The Rust host memoizes baseline integrity by buffer address. Keep the
    // immutable full MCSN bytes at that address until this VM is closed.
    _snapshot_anchor: Option<Arc<[u8]>>,
}

pub struct SnapshotRecord {
    pub bytes: Arc<[u8]>,
    pub attachment_manifest: Vec<u8>,
    kernel_handle: u64,
    /// For an imported baseline: the check made at import, kept so that no
    /// capture or restore against the baseline repeats it.
    verified: Option<VerifiedBase>,
}

#[derive(Clone, Copy)]
pub struct VmObserved {
    pub last_tick: u32,
    pub exit_code: Option<i32>,
    pub poisoned: bool,
    pub closing: bool,
}

pub struct VmDriveResult {
    pub ticks: u32,
    pub stop_reason: u32,
    pub report: VmReport,
}

pub struct VmSnapshotReadiness {
    pub inflight_egress: bool,
    pub pending_commits: bool,
    pub pending_operations: bool,
    pub pending_effects: bool,
}

pub struct VmReport {
    pub observed: VmObserved,
    pub output: OutputStats,
    pub inflight_egress: i32,
    pub pending_commits: i32,
    pub workers: u32,
    pub at_prompt: bool,
    pub operation_ready: bool,
    pub operation_pending: bool,
    pub effect_ready: bool,
    pub active_effects: u32,
    pub monotonic_ms: i64,
    pub ticks: u64,
}

pub struct VmConfig {
    pub layers: Vec<Vec<u8>>,
    pub ambient: Option<AmbientInputs>,
    pub requested_workers: Option<i32>,
    pub contract_tier: i32,
    pub contract_budget_mib: i32,
    pub contract_fuel: i64,
    pub terminal_size: Option<(i32, i32)>,
}

impl VmRecord {
    fn monotonic_ms(&self) -> i64 {
        self.ambient.as_ref().map_or(0, Ambient::monotonic_ms)
    }

    fn ticks(&self) -> u64 {
        self.relay.as_ref().map_or(0, |relay| relay.ticks())
    }

    /// Refuse, before an input is applied, one the transcript has no room for.
    pub fn can_record(&self, bytes: usize) -> Result<(), u32> {
        match &self.relay {
            Some(relay) => relay.can_record(bytes),
            None => Ok(()),
        }
    }

    fn record(
        &self,
        direction: u32,
        kind: u32,
        id: u64,
        head: &[u8],
        body: &[u8],
    ) -> Result<(), u32> {
        match &self.relay {
            Some(relay) => relay.record(direction, kind, id, head, body),
            None => Ok(()),
        }
    }

    /// Replace a deterministic VM's ambient inputs and record the new set.
    fn set_ambient(&self, inputs: AmbientInputs) -> Result<(), u32> {
        let current = self
            .ambient
            .as_ref()
            .ok_or(contract::MC_HOST_INVALID_ARGUMENT)?;
        self.can_record(24)?;
        current
            .set(inputs)
            .map_err(|()| contract::MC_HOST_INVALID_ARGUMENT)?;
        let mut head = [0u8; 24];
        head[..8].copy_from_slice(&inputs.wall_ms.to_le_bytes());
        head[8..16].copy_from_slice(&inputs.monotonic_ms.to_le_bytes());
        head[16..].copy_from_slice(&inputs.entropy_seed.to_le_bytes());
        self.record(contract::MC_HOST_TRANSCRIPT_AMBIENT, 0, 0, &head, &[])
    }

    /// Cancel an operation and record that it was cancelled.
    fn cancel_operation(&self, record: &OperationRecord) -> Result<(), u32> {
        let mut host = self.host.try_lock().map_err(|_| contract::MC_HOST_BUSY)?;
        match host.as_mut() {
            Some(host) => {
                let ordinal = record.ordinal();
                if ordinal != 0 && record.pending()? {
                    self.can_record(0)?;
                    record.cancel(host)?;
                    self.record(
                        contract::MC_HOST_TRANSCRIPT_OPERATION_CANCEL,
                        record.kind,
                        ordinal,
                        &[],
                        &[],
                    )
                } else {
                    record.cancel(host)
                }
            }
            None => record.cancel_after_store_drop(),
        }
    }

    pub fn snapshot_readiness(&self) -> Result<VmSnapshotReadiness, u32> {
        let mut host = self.host.try_lock().map_err(|_| contract::MC_HOST_BUSY)?;
        let host = host.as_mut().ok_or(contract::MC_HOST_INVALID_STATE)?;
        let observed = self
            .observed
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        if observed.closing {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        if observed.poisoned {
            return Err(contract::MC_HOST_POISONED);
        }
        drop(observed);
        Ok(VmSnapshotReadiness {
            inflight_egress: host
                .inflight_egress()
                .map_err(|_| contract::MC_HOST_KERNEL_ERROR)?
                != 0,
            pending_commits: host
                .pending_commits()
                .map_err(|_| contract::MC_HOST_KERNEL_ERROR)?
                != 0,
            pending_operations: self.operation_readiness()?.1,
            pending_effects: self
                .relay
                .as_ref()
                .is_some_and(|relay| relay.has_snapshot_blockers()),
        })
    }

    fn operation_readiness(&self) -> Result<(bool, bool), u32> {
        let mut ready = false;
        let mut pending = false;
        for operation in self.live_operations()? {
            let state = operation.observed()?.state;
            ready |= state == contract::MC_HOST_OP_READY
                || state == contract::MC_HOST_OP_FAILED
                || state == contract::MC_HOST_OP_CANCELLED;
            pending |= state == contract::MC_HOST_OP_NEW || state == contract::MC_HOST_OP_PENDING;
        }
        Ok((ready, pending))
    }

    fn live_operations(&self) -> Result<Vec<Arc<OperationRecord>>, u32> {
        let mut records = self
            .operations
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let mut live = Vec::with_capacity(records.len());
        records.retain(|record| {
            if let Some(record) = record.upgrade() {
                live.push(record);
                true
            } else {
                false
            }
        });
        Ok(live)
    }

    /// Capture the VM. With `carry`, operations whose whole state the kernel
    /// holds may be running; they are captured with the machine.
    pub fn snapshot(
        &self,
        baseline: Option<&VerifiedBase>,
        max_bytes: usize,
        carry: bool,
    ) -> Result<Vec<u8>, u32> {
        let mut host = self.host.try_lock().map_err(|_| contract::MC_HOST_BUSY)?;
        let host = host.as_mut().ok_or(contract::MC_HOST_INVALID_STATE)?;
        let observed = self
            .observed
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        if observed.closing {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        if observed.poisoned {
            return Err(contract::MC_HOST_POISONED);
        }
        drop(observed);
        for record in self.live_operations()? {
            if record.pending()? && !(carry && record.kernel_job()?.is_some()) {
                return Err(contract::MC_HOST_NOT_QUIESCENT);
            }
        }
        if self
            .relay
            .as_ref()
            .is_some_and(|relay| relay.has_snapshot_blockers())
        {
            return Err(contract::MC_HOST_NOT_QUIESCENT);
        }
        if host
            .inflight_egress()
            .map_err(|_| contract::MC_HOST_KERNEL_ERROR)?
            != 0
            || host
                .pending_commits()
                .map_err(|_| contract::MC_HOST_KERNEL_ERROR)?
                != 0
        {
            return Err(contract::MC_HOST_NOT_QUIESCENT);
        }
        if baseline.is_none() && host.snapshot_len() > max_bytes {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        let bytes = match baseline {
            Some(base) => host
                .snapshot_incremental_verified(base, max_bytes)
                .map_err(|error| {
                    if error
                        .downcast_ref::<host::SnapshotLimitExceeded>()
                        .is_some()
                    {
                        contract::MC_HOST_RESOURCE_LIMIT
                    } else {
                        contract::MC_HOST_SNAPSHOT_ERROR
                    }
                })?,
            None => {
                let mut bytes = vec![0; host.snapshot_len()];
                host.snapshot_into(&mut bytes)
                    .map_err(|_| contract::MC_HOST_SNAPSHOT_ERROR)?;
                bytes
            }
        };
        if bytes.len() > max_bytes {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        Ok(bytes)
    }
    fn report(&self, host: &mut KernelHost) -> Result<VmReport, u32> {
        let (operation_ready, operation_pending) = self.operation_readiness()?;
        let observed = *self
            .observed
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        Ok(VmReport {
            observed,
            output: self.output.stats(),
            inflight_egress: host
                .inflight_egress()
                .map_err(|_| contract::MC_HOST_KERNEL_ERROR)?,
            pending_commits: host
                .pending_commits()
                .map_err(|_| contract::MC_HOST_KERNEL_ERROR)?,
            workers: host
                .workers()
                .try_into()
                .map_err(|_| contract::MC_HOST_KERNEL_ERROR)?,
            at_prompt: host.at_prompt(),
            operation_ready,
            operation_pending,
            effect_ready: self.relay.as_ref().is_some_and(|relay| relay.ready()),
            active_effects: self.active_effects(),
            monotonic_ms: self.monotonic_ms(),
            ticks: self.ticks(),
        })
    }

    fn active_effects(&self) -> u32 {
        self.relay
            .as_ref()
            .map_or(0, |relay| relay.active_effects())
    }

    pub fn status(&self) -> Result<VmReport, u32> {
        let observed = *self
            .observed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if observed.poisoned {
            return Ok(VmReport {
                observed,
                output: self.output.stats(),
                inflight_egress: 0,
                pending_commits: 0,
                workers: 0,
                at_prompt: false,
                operation_ready: false,
                operation_pending: false,
                effect_ready: self.relay.as_ref().is_some_and(|relay| relay.ready()),
                active_effects: self.active_effects(),
                monotonic_ms: self.monotonic_ms(),
                ticks: self.ticks(),
            });
        }
        let mut host = self.host.try_lock().map_err(|_| contract::MC_HOST_BUSY)?;
        match host.as_mut() {
            Some(host) => self.report(host),
            None => {
                let (operation_ready, operation_pending) = self.operation_readiness()?;
                Ok(VmReport {
                    operation_ready,
                    operation_pending,
                    effect_ready: self.relay.as_ref().is_some_and(|relay| relay.ready()),
                    active_effects: self.active_effects(),
                    monotonic_ms: self.monotonic_ms(),
                    ticks: self.ticks(),
                    observed: *self
                        .observed
                        .lock()
                        .map_err(|_| contract::MC_HOST_INTERNAL)?,
                    output: self.output.stats(),
                    inflight_egress: 0,
                    pending_commits: 0,
                    workers: 0,
                    at_prompt: false,
                })
            }
        }
    }

    pub fn input(&self, bytes: &[u8]) -> Result<(), u32> {
        let mut host = self.host.try_lock().map_err(|error| match error {
            std::sync::TryLockError::Poisoned(_) => contract::MC_HOST_POISONED,
            std::sync::TryLockError::WouldBlock => contract::MC_HOST_BUSY,
        })?;
        let host = host.as_mut().ok_or(contract::MC_HOST_INVALID_STATE)?;
        let observed = self
            .observed
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        if observed.closing {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        if observed.poisoned {
            return Err(contract::MC_HOST_POISONED);
        }
        drop(observed);
        if host.exit_code().is_some() {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        self.can_record(bytes.len())?;
        host.send_input(bytes)
            .map_err(|_| contract::MC_HOST_KERNEL_ERROR)?;
        self.record(
            contract::MC_HOST_TRANSCRIPT_TERMINAL_INPUT,
            0,
            0,
            &[],
            bytes,
        )
    }

    pub fn resize(&self, cols: i32, rows: i32) -> Result<(), u32> {
        let mut host = self.host.try_lock().map_err(|error| match error {
            std::sync::TryLockError::Poisoned(_) => contract::MC_HOST_POISONED,
            std::sync::TryLockError::WouldBlock => contract::MC_HOST_BUSY,
        })?;
        let host = host.as_mut().ok_or(contract::MC_HOST_INVALID_STATE)?;
        let observed = self
            .observed
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        if observed.closing {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        if observed.poisoned {
            return Err(contract::MC_HOST_POISONED);
        }
        drop(observed);
        if host.exit_code().is_some() {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        self.can_record(8)?;
        host.resize_terminal(cols, rows)
            .map_err(|_| contract::MC_HOST_KERNEL_ERROR)?;
        let mut head = [0u8; 8];
        head[..4].copy_from_slice(&cols.to_le_bytes());
        head[4..].copy_from_slice(&rows.to_le_bytes());
        self.record(
            contract::MC_HOST_TRANSCRIPT_TERMINAL_RESIZE,
            0,
            0,
            &head,
            &[],
        )
    }

    pub fn drive(
        &self,
        max_ticks: u32,
        stop_mask: u64,
        ambient: Option<AmbientInputs>,
    ) -> Result<VmDriveResult, u32> {
        if max_ticks == 0 || max_ticks > self.max_drive_ticks {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        if ambient.is_some() && self.ambient.is_none() {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        if stop_mask
            & !(contract::MC_HOST_DRIVE_ON_OUTPUT
                | contract::MC_HOST_DRIVE_ON_OPERATION
                | contract::MC_HOST_DRIVE_ON_EFFECT)
            != 0
        {
            return Err(contract::MC_HOST_UNSUPPORTED);
        }
        let mut host = self.host.try_lock().map_err(|_| contract::MC_HOST_BUSY)?;
        let host = host.as_mut().ok_or(contract::MC_HOST_INVALID_STATE)?;
        {
            let observed = self
                .observed
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            if observed.closing {
                return Err(contract::MC_HOST_INVALID_STATE);
            }
            if observed.poisoned {
                return Err(contract::MC_HOST_POISONED);
            }
        }
        if let Some(inputs) = ambient {
            self.set_ambient(inputs)?;
        }
        let _driving = self.relay.as_deref().map(Driving::begin);
        let mut ticks = 0;
        let mut stop_reason = contract::MC_HOST_DRIVE_STOP_BUDGET;
        for _ in 0..max_ticks {
            if host.exit_code().is_some() {
                stop_reason = contract::MC_HOST_DRIVE_STOP_EXITED;
                break;
            }
            let output = self.output.stats();
            if output.poisoned {
                return Err(contract::MC_HOST_OUTPUT_LOST);
            }
            if output.above_high_water {
                stop_reason = contract::MC_HOST_DRIVE_STOP_OUTPUT;
                break;
            }
            if self
                .relay
                .as_ref()
                .is_some_and(|relay| relay.above_high_water())
            {
                stop_reason = contract::MC_HOST_DRIVE_STOP_EFFECT;
                break;
            }
            if stop_mask & contract::MC_HOST_DRIVE_ON_OUTPUT != 0 && output.record_count != 0 {
                stop_reason = contract::MC_HOST_DRIVE_STOP_OUTPUT;
                break;
            }
            if stop_mask & contract::MC_HOST_DRIVE_ON_OPERATION != 0
                && self.operation_readiness()?.0
            {
                stop_reason = contract::MC_HOST_DRIVE_STOP_OPERATION;
                break;
            }
            if stop_mask & contract::MC_HOST_DRIVE_ON_EFFECT != 0
                && self.relay.as_ref().is_some_and(|relay| relay.ready())
            {
                stop_reason = contract::MC_HOST_DRIVE_STOP_EFFECT;
                break;
            }
            let tick = match host.tick() {
                Ok(tick) => tick,
                Err(_) => {
                    self.observed
                        .lock()
                        .map_err(|_| contract::MC_HOST_INTERNAL)?
                        .poisoned = true;
                    return Err(contract::MC_HOST_GUEST_TRAP);
                }
            };
            ticks += 1;
            if let Some(relay) = &self.relay {
                relay.tick();
            }
            let operations = self.live_operations()?;
            for operation in &operations {
                if operation.poll_exec(host).is_err() {
                    self.observed
                        .lock()
                        .map_err(|_| contract::MC_HOST_INTERNAL)?
                        .poisoned = true;
                    return Err(contract::MC_HOST_KERNEL_ERROR);
                }
                if operation.poll_service(host).is_err() {
                    self.observed
                        .lock()
                        .map_err(|_| contract::MC_HOST_INTERNAL)?
                        .poisoned = true;
                    return Err(contract::MC_HOST_KERNEL_ERROR);
                }
            }
            for operation in operations {
                if operation.retry_waiting()? {
                    if operation.advance_retry(host).is_err() {
                        self.observed
                            .lock()
                            .map_err(|_| contract::MC_HOST_INTERNAL)?
                            .poisoned = true;
                        return Err(contract::MC_HOST_KERNEL_ERROR);
                    }
                    break;
                }
            }
            let mut observed = self
                .observed
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            observed.last_tick = match tick {
                TickState::Runnable => contract::MC_HOST_TICK_RUNNABLE,
                TickState::Waiting => contract::MC_HOST_TICK_WAITING,
                TickState::Exited => contract::MC_HOST_TICK_EXITED,
            };
            observed.exit_code = host.exit_code();
            drop(observed);
            if tick == TickState::Exited {
                stop_reason = contract::MC_HOST_DRIVE_STOP_EXITED;
                break;
            }
            if stop_mask & contract::MC_HOST_DRIVE_ON_OUTPUT != 0
                && self.output.stats().record_count != 0
            {
                stop_reason = contract::MC_HOST_DRIVE_STOP_OUTPUT;
                break;
            }
            if stop_mask & contract::MC_HOST_DRIVE_ON_OPERATION != 0
                && self.operation_readiness()?.0
            {
                stop_reason = contract::MC_HOST_DRIVE_STOP_OPERATION;
                break;
            }
            if stop_mask & contract::MC_HOST_DRIVE_ON_EFFECT != 0
                && self.relay.as_ref().is_some_and(|relay| relay.ready())
            {
                stop_reason = contract::MC_HOST_DRIVE_STOP_EFFECT;
                break;
            }
            if tick == TickState::Waiting {
                stop_reason = contract::MC_HOST_DRIVE_STOP_WAITING;
                break;
            }
        }
        Ok(VmDriveResult {
            ticks,
            stop_reason,
            report: self.report(host)?,
        })
    }
}

/// What a mount operation does to the path it names.
#[derive(Clone, Copy)]
pub enum MountAction {
    Mount { read_only: bool, revalidate: bool },
    Unmount,
    Invalidate,
}

/// Marks a relay as being driven for as long as the drive holds it.
struct Driving<'a>(&'a Relay);

impl<'a> Driving<'a> {
    fn begin(relay: &'a Relay) -> Self {
        relay.set_driving(true);
        Self(relay)
    }
}

impl Drop for Driving<'_> {
    fn drop(&mut self) {
        self.0.set_driving(false);
    }
}

struct Resources {
    kernels: HandleTable<KernelRecord>,
    kernel_bytes: usize,
    vms: HandleTable<Arc<VmRecord>>,
    outputs: HandleTable<OutputLease>,
    baselines: HandleTable<Arc<SnapshotRecord>>,
    snapshots: HandleTable<Arc<SnapshotRecord>>,
    operations: HandleTable<Arc<OperationRecord>>,
    plans: HandleTable<PlanRecord>,
    effects: HandleTable<EffectRecord>,
    sockets: HandleTable<SocketRecord>,
    snapshot_bytes: usize,
}

struct OutputLease {
    vm: u64,
    queue: Arc<OutputQueue>,
    record: OutputRecord,
}

pub struct RuntimeState {
    namespace: u16,
    limits: RuntimeLimits,
    pub cache: Arc<KernelModuleCache>,
    pub notifier: Option<Arc<Notifier>>,
    resources: Mutex<Resources>,
}

struct WakeSink {
    inner: QueueSink,
    notifier: Option<Arc<Notifier>>,
}

impl StreamSink for WakeSink {
    fn write(&mut self, bytes: &[u8]) {
        self.inner.write(bytes);
        if !bytes.is_empty() {
            if let Some(notifier) = &self.notifier {
                notifier.notify();
            }
        }
    }
}

fn wake_sink(
    output: &Arc<OutputQueue>,
    channel: u32,
    notifier: &Option<Arc<Notifier>>,
) -> Box<dyn StreamSink> {
    Box::new(WakeSink {
        inner: output.sink(channel),
        notifier: notifier.clone(),
    })
}

struct SnapshotCaptureReservation<'a> {
    runtime: &'a RuntimeState,
    reserved: usize,
}

impl Drop for SnapshotCaptureReservation<'_> {
    fn drop(&mut self) {
        if self.reserved != 0 {
            let mut resources = self
                .runtime
                .resources
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            resources.snapshot_bytes -= self.reserved;
        }
    }
}

impl RuntimeState {
    pub fn new(namespace: u16, limits: RuntimeLimits) -> Result<Self, u32> {
        let notifier = limits
            .wake
            .map(|wake| Notifier::new(wake, limits.wake_user_data))
            .transpose()?;
        Ok(Self {
            namespace,
            limits,
            cache: Arc::new(KernelModuleCache::bounded(
                limits.max_compiled_modules,
                limits.max_kernel_bytes,
            )),
            notifier,
            resources: Mutex::new(Resources {
                kernels: HandleTable::new(KERNEL_KIND),
                kernel_bytes: 0,
                vms: HandleTable::new(VM_KIND),
                outputs: HandleTable::new(OUTPUT_KIND),
                baselines: HandleTable::new(BASELINE_KIND),
                snapshots: HandleTable::new(SNAPSHOT_KIND),
                operations: HandleTable::new(OPERATION_KIND),
                plans: HandleTable::new(PLAN_KIND),
                effects: HandleTable::new(EFFECT_KIND),
                sockets: HandleTable::new(SOCKET_KIND),
                snapshot_bytes: 0,
            }),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.resources.lock().is_ok_and(|resources| {
            resources.kernels.live == 0
                && resources.vms.live == 0
                && resources.outputs.live == 0
                && resources.baselines.live == 0
                && resources.snapshots.live == 0
                && resources.operations.live == 0
                && resources.plans.live == 0
                && resources.effects.live == 0
                && resources.sockets.live == 0
        })
    }

    pub fn max_image_bytes(&self) -> usize {
        self.limits.max_image_bytes
    }

    pub fn max_layers(&self) -> usize {
        self.limits.max_layers
    }

    pub fn max_terminal_input_bytes(&self) -> usize {
        self.limits.max_terminal_input_bytes
    }

    pub fn max_message_bytes(&self) -> usize {
        self.limits.max_message_bytes
    }

    pub fn poison_vm(&self, handle: u64) {
        if let Ok(vm) = self.vm(handle) {
            let mut observed = vm
                .observed
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            observed.poisoned = true;
            drop(observed);
            vm.observed.clear_poison();
        }
    }

    pub fn create_plan(&self) -> Result<u64, u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        if resources.plans.live >= self.limits.max_plans {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        resources
            .plans
            .insert(self.namespace, PlanRecord::default())
    }

    pub fn add_host_call_route(
        &self,
        plan: u64,
        name: String,
        identity: String,
        frame_bytes: usize,
    ) -> Result<(), u32> {
        if name.is_empty() || name.contains('\0') || identity.is_empty() || identity.contains('\0')
        {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let plan = resources.plans.get_mut(self.namespace, plan)?;
        if plan.sealed {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        if plan.routes.len() >= 128 || plan.routes.contains_key(&name) {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        plan.charge_definition(frame_bytes)?;
        plan.routes.insert(name, identity);
        Ok(())
    }

    pub fn add_host_tool(
        &self,
        plan: u64,
        tool: HostToolDef,
        frame_bytes: usize,
    ) -> Result<(), u32> {
        if tool.address.is_empty()
            || tool.binding_name.is_empty()
            || (tool.args_mode != "json" && tool.args_mode != "raw")
        {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let plan = resources.plans.get_mut(self.namespace, plan)?;
        if plan.sealed {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        if plan.host_tools.len() >= 256
            || plan
                .host_tools
                .iter()
                .any(|existing| existing.address == tool.address)
        {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        plan.charge_definition(frame_bytes)?;
        plan.host_tools.push(tool);
        Ok(())
    }

    pub fn add_persist_provider(
        &self,
        plan: u64,
        identity: String,
        frame_bytes: usize,
    ) -> Result<(), u32> {
        if identity.is_empty() || identity.contains('\0') {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let plan = resources.plans.get_mut(self.namespace, plan)?;
        if plan.sealed {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        if plan.persist_identity.is_some() {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        plan.charge_definition(frame_bytes)?;
        plan.persist_identity = Some(identity);
        Ok(())
    }

    pub fn add_http_application(
        &self,
        plan: u64,
        identity: String,
        frame_bytes: usize,
    ) -> Result<(), u32> {
        if identity.is_empty() || identity.contains('\0') {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let plan = resources.plans.get_mut(self.namespace, plan)?;
        if plan.sealed {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        if plan.http_identity.is_some() || plan.native_net {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        plan.charge_definition(frame_bytes)?;
        plan.http_identity = Some(identity);
        Ok(())
    }

    pub fn add_connection(
        &self,
        handle: u64,
        definition: ConnectionAttachment,
        frame_bytes: usize,
    ) -> Result<(), u32> {
        let credential = match definition.credential_kind.as_str() {
            "none" if definition.credential_a.is_empty() && definition.credential_b.is_empty() => {
                ConnectionCredential::None
            }
            "bearer" if definition.credential_b.is_empty() => ConnectionCredential::Bearer {
                token: definition.credential_a,
            },
            "header" => ConnectionCredential::Header {
                name: definition.credential_a,
                value: definition.credential_b,
            },
            "query" => ConnectionCredential::Query {
                name: definition.credential_a,
                value: definition.credential_b,
            },
            _ => return Err(contract::MC_HOST_INVALID_ARGUMENT),
        };
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let plan = resources.plans.get_mut(self.namespace, handle)?;
        if plan.sealed || plan.http_identity.is_some() || plan.connection_identities.len() >= 128 {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        let mut registry = plan.connections.clone();
        registry
            .insert(
                definition.reference.clone(),
                credential,
                definition.origins.into_iter().map(|origin| origin.value),
            )
            .map_err(|_| contract::MC_HOST_INVALID_ARGUMENT)?;
        let (_, origins) = registry
            .egress(&definition.reference)
            .ok_or(contract::MC_HOST_INTERNAL)?;
        plan.charge_definition(frame_bytes)?;
        plan.connection_identities
            .insert(definition.reference, origins);
        plan.connections = registry;
        plan.native_net = true;
        Ok(())
    }

    pub fn add_connection_policy(
        &self,
        handle: u64,
        definition: ConnectionPolicyAttachment,
        frame_bytes: usize,
    ) -> Result<(), u32> {
        let owner = match definition.owner.as_str() {
            "org" => ConnectionPolicyOwner::Org,
            "user" => ConnectionPolicyOwner::User,
            _ => return Err(contract::MC_HOST_INVALID_ARGUMENT),
        };
        let action = match definition.action.as_str() {
            "approve" => ConnectionPolicyAction::Approve,
            "require_approval" => ConnectionPolicyAction::RequireApproval,
            "block" => ConnectionPolicyAction::Block,
            _ => return Err(contract::MC_HOST_INVALID_ARGUMENT),
        };
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let plan = resources.plans.get_mut(self.namespace, handle)?;
        if plan.sealed || plan.http_identity.is_some() || plan.policies.len() >= 128 {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        let mut policies = plan.policies.clone();
        policies.push(ConnectionPolicyRule {
            owner,
            pattern: definition.pattern,
            action,
        });
        ConnectionPolicySet::new(policies.clone())
            .map_err(|_| contract::MC_HOST_INVALID_ARGUMENT)?;
        plan.charge_definition(frame_bytes)?;
        plan.policies = policies;
        plan.native_net = true;
        Ok(())
    }

    pub fn seal_plan(&self, plan: u64) -> Result<(), u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        resources.plans.get_mut(self.namespace, plan)?.sealed = true;
        Ok(())
    }

    pub fn close_plan(&self, plan: u64) -> Result<(), u32> {
        self.resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .plans
            .remove(self.namespace, plan)?;
        Ok(())
    }

    fn plan_capabilities(&self, plan: u64) -> Result<Option<PlanRecord>, u32> {
        if plan == 0 {
            return Ok(None);
        }
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let plan = resources.plans.get(self.namespace, plan)?;
        if !plan.sealed {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        Ok(Some(plan.clone()))
    }

    pub fn vm_attachment_manifest(&self, vm_handle: u64) -> Result<Vec<u8>, u32> {
        let vm = self.vm(vm_handle)?;
        let attachments = vm
            .attachments
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let frame = live_manifest(attachments.as_ref()).encode();
        if frame.len() > contract::LIVE_ATTACHMENT_MANIFEST_MAX_FRAME_BYTES
            || frame.len() > self.limits.max_message_bytes
        {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        Ok(frame)
    }

    pub fn vm_attach_update(&self, vm_handle: u64, plan_handle: u64) -> Result<(), u32> {
        let candidate = self.plan_capabilities(plan_handle)?;
        let vm = self.vm(vm_handle)?;
        let mut attachments = vm
            .attachments
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let same_fixed = |current: Option<&PlanRecord>| {
            current.and_then(|plan| plan.persist_identity.as_ref())
                == candidate
                    .as_ref()
                    .and_then(|plan| plan.persist_identity.as_ref())
                && current.and_then(|plan| plan.http_identity.as_ref())
                    == candidate
                        .as_ref()
                        .and_then(|plan| plan.http_identity.as_ref())
                && current.is_some_and(|plan| plan.native_net)
                    == candidate.as_ref().is_some_and(|plan| plan.native_net)
                && current.map_or_else(ConnectionRegistry::new, |plan| plan.connections.clone())
                    == candidate
                        .as_ref()
                        .map_or_else(ConnectionRegistry::new, |plan| plan.connections.clone())
                && current.map_or(&[][..], |plan| plan.policies.as_slice())
                    == candidate
                        .as_ref()
                        .map_or(&[][..], |plan| plan.policies.as_slice())
        };
        if !same_fixed(attachments.as_ref()) {
            return Err(contract::MC_HOST_UNSUPPORTED);
        }
        if candidate.as_ref().is_some_and(|plan| {
            plan.host_tools
                .iter()
                .any(|tool| !plan.routes.contains_key(&tool.binding_name))
        }) {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        let mut host = vm.host.try_lock().map_err(|_| contract::MC_HOST_BUSY)?;
        let host = host.as_mut().ok_or(contract::MC_HOST_INVALID_STATE)?;
        let observed = vm.observed.lock().map_err(|_| contract::MC_HOST_INTERNAL)?;
        if observed.closing || observed.poisoned {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        drop(observed);
        let pending_operation = vm
            .live_operations()?
            .iter()
            .try_fold(false, |pending, operation| {
                operation.pending().map(|is_pending| pending || is_pending)
            })?;
        if host
            .inflight_egress()
            .map_err(|_| contract::MC_HOST_KERNEL_ERROR)?
            != 0
            || host
                .pending_commits()
                .map_err(|_| contract::MC_HOST_KERNEL_ERROR)?
                != 0
            || pending_operation
            || vm
                .relay
                .as_ref()
                .is_some_and(|relay| relay.has_snapshot_blockers())
        {
            return Err(contract::MC_HOST_NOT_QUIESCENT);
        }
        let routes = candidate.as_ref().map_or_else(Default::default, |plan| {
            plan.routes.keys().cloned().collect()
        });
        let connections = candidate.as_ref().map_or_else(Default::default, |plan| {
            plan.connection_identities.keys().cloned().collect()
        });
        host::validate_native_restored_catalog(
            host,
            candidate
                .as_ref()
                .map_or(&[], |plan| plan.host_tools.as_slice()),
            &connections,
        )
        .map_err(|_| contract::MC_HOST_INVALID_STATE)?;
        host::validate_native_restored_mounts(host, &routes, true)
            .map_err(|_| contract::MC_HOST_INVALID_STATE)?;
        // The identities the VM now holds are an input: a replay must reach this
        // tick with the same attachments.
        let identities = live_manifest(candidate.as_ref()).encode();
        vm.can_record(identities.len())?;
        vm.relay
            .as_ref()
            .ok_or(contract::MC_HOST_INTERNAL)?
            .replace_routes(routes)?;
        *attachments = candidate;
        vm.record(
            contract::MC_HOST_TRANSCRIPT_ATTACH_UPDATE,
            0,
            0,
            &[],
            &identities,
        )
    }

    pub fn effect_next(&self, vm_handle: u64, mask: u64) -> Result<(u64, u32, u64), u32> {
        let vm = self.vm(vm_handle)?;
        let relay = vm.relay.as_ref().ok_or(contract::MC_HOST_UNSUPPORTED)?;
        let leased = relay.next(mask)?.ok_or(contract::MC_HOST_WOULD_BLOCK)?;
        // `socket_handle` is this runtime's handle for the effect's socket and
        // `socket_identity` the one the relay knows it by. They differ for a
        // socket a replay opened, which keeps its recorded handle in the relay.
        let prepared = (|| -> Result<(u64, Option<u64>, Option<u64>, bool), u32> {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            let mut new_socket = false;
            let (socket_handle, socket_identity) = if let Some(bridge_handle) = leased.socket {
                match relay.socket_native_handle(bridge_handle)? {
                    Some(identity) => {
                        let handle = resources
                            .sockets
                            .find(self.namespace, |record| {
                                record.vm == vm_handle && record.bridge_handle == bridge_handle
                            })
                            .ok_or(contract::MC_HOST_STALE_HANDLE)?;
                        (Some(handle), Some(identity))
                    }
                    None if leased.kind == contract::MC_HOST_EVENT_WS_CONNECT => {
                        new_socket = true;
                        let handle = resources.sockets.insert(
                            self.namespace,
                            SocketRecord {
                                vm: vm_handle,
                                bridge_handle,
                            },
                        )?;
                        (Some(handle), Some(handle))
                    }
                    None => return Err(contract::MC_HOST_INTERNAL),
                }
            } else {
                (None, None)
            };
            let inserted = resources.effects.insert(
                self.namespace,
                EffectRecord {
                    vm: vm_handle,
                    event_id: leased.id,
                    kind: leased.kind,
                    socket: socket_handle,
                    identity: None,
                },
            );
            let handle = match inserted {
                Ok(handle) => handle,
                Err(error) => {
                    if new_socket {
                        resources
                            .sockets
                            .remove(self.namespace, socket_handle.expect("new socket"))?;
                    }
                    return Err(error);
                }
            };
            Ok((handle, socket_handle, socket_identity, new_socket))
        })();
        let (handle, socket_handle, socket_identity, new_socket) = match prepared {
            Ok(value) => value,
            Err(error) => {
                relay.unlease(leased.id);
                return Err(error);
            }
        };
        if let Err(error) = relay.bind_handle(leased.id, handle, socket_identity) {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            resources.effects.remove(self.namespace, handle)?;
            if new_socket {
                resources
                    .sockets
                    .remove(self.namespace, socket_handle.expect("new socket"))?;
            }
            relay.unlease(leased.id);
            return Err(error);
        }
        let frame = EffectEvent {
            kind: leased.kind,
            event_id: handle as i64,
            vm_id: vm_handle as i64,
            operation_id: None,
            socket_id: socket_handle.map(|handle| handle as i64),
            flags: 0,
            payload: leased.payload,
        }
        .encode();
        Ok((handle, leased.kind, frame.len() as u64))
    }

    /// The VM, the relay's event, the handle the relay knows the event by, and
    /// the relay, for an effect handle of this runtime.
    fn effect_record(&self, handle: u64) -> Result<(u64, u64, u64, Arc<Relay>), u32> {
        let (vm_handle, event_id, identity) = {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            let record = resources.effects.get(self.namespace, handle)?;
            (
                record.vm,
                record.event_id,
                record.identity.unwrap_or(handle),
            )
        };
        let vm = self.vm(vm_handle)?;
        let relay = Arc::clone(vm.relay.as_ref().ok_or(contract::MC_HOST_INTERNAL)?);
        Ok((vm_handle, event_id, identity, relay))
    }

    pub fn effect_frame(&self, handle: u64) -> Result<Vec<u8>, u32> {
        let (vm, event_id, identity, relay) = self.effect_record(handle)?;
        let (kind, payload) = relay.event(event_id, identity)?;
        let socket = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .effects
            .get(self.namespace, handle)?
            .socket;
        Ok(EffectEvent {
            kind,
            event_id: handle as i64,
            vm_id: vm as i64,
            operation_id: None,
            socket_id: socket.map(|handle| handle as i64),
            flags: 0,
            payload,
        }
        .encode())
    }

    pub fn effect_info(&self, handle: u64) -> Result<(u32, u64), u32> {
        let (vm, event_id, identity, relay) = self.effect_record(handle)?;
        let (kind, payload) = relay.event(event_id, identity)?;
        let socket = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .effects
            .get(self.namespace, handle)?
            .socket;
        let frame_len = EffectEvent {
            kind,
            event_id: handle as i64,
            vm_id: vm as i64,
            operation_id: None,
            socket_id: socket.map(|id| id as i64),
            flags: 0,
            payload,
        }
        .encode()
        .len() as u64;
        Ok((kind, frame_len))
    }

    pub fn effect_stats(&self, vm_handle: u64) -> Result<super::relay::RelayStats, u32> {
        let vm = self.vm(vm_handle)?;
        vm.relay
            .as_ref()
            .ok_or(contract::MC_HOST_UNSUPPORTED)?
            .stats()
    }

    pub fn effect_transcript_next(&self, vm_handle: u64) -> Result<Option<Vec<u8>>, u32> {
        let vm = self.vm(vm_handle)?;
        vm.relay
            .as_ref()
            .ok_or(contract::MC_HOST_UNSUPPORTED)?
            .transcript_next()
    }

    pub fn effect_transcript_ack(&self, vm_handle: u64, sequence: u64) -> Result<(), u32> {
        let vm = self.vm(vm_handle)?;
        vm.relay
            .as_ref()
            .ok_or(contract::MC_HOST_UNSUPPORTED)?
            .transcript_ack(sequence)
    }

    pub fn effect_release(&self, handle: u64) -> Result<(), u32> {
        let (_, event_id, identity, relay) = self.effect_record(handle)?;
        relay.release(event_id, identity)?;
        self.resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .effects
            .remove(self.namespace, handle)?;
        Ok(())
    }

    pub fn effect_respond(&self, handle: u64, kind: u32, response: EffectBody) -> Result<(), u32> {
        let (_, event_id, identity, relay) = self.effect_record(handle)?;
        relay.respond(event_id, identity, kind, response)?;
        self.resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .effects
            .remove(self.namespace, handle)?;
        Ok(())
    }

    pub fn effect_cancel(&self, handle: u64) -> Result<(), u32> {
        let (_, event_id, identity, relay) = self.effect_record(handle)?;
        let kind = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .effects
            .get(self.namespace, handle)?
            .kind;
        let response = || EffectBody {
            failed: true,
            head: Vec::new(),
            body: if kind == contract::MC_HOST_EVENT_TOOL_APPROVAL {
                vec![0]
            } else {
                Vec::new()
            },
        };
        match relay.respond(event_id, identity, kind, response()) {
            Ok(()) => {}
            Err(error) if error == contract::MC_HOST_INVALID_STATE => {
                relay.response_abort(event_id, identity)?;
                relay.respond(event_id, identity, kind, response())?;
            }
            Err(error) => return Err(error),
        }
        self.resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .effects
            .remove(self.namespace, handle)?;
        Ok(())
    }

    pub fn effect_response_begin(
        &self,
        handle: u64,
        kind: u32,
        response: EffectBody,
        declared_body_len: usize,
    ) -> Result<(), u32> {
        let (_, event_id, identity, relay) = self.effect_record(handle)?;
        relay.response_begin(event_id, identity, kind, response, declared_body_len)
    }

    pub fn effect_response_write(&self, handle: u64, chunk: &[u8]) -> Result<(), u32> {
        let (_, event_id, identity, relay) = self.effect_record(handle)?;
        relay.response_write(event_id, identity, chunk)
    }

    pub fn effect_response_finish(&self, handle: u64) -> Result<(), u32> {
        let (_, event_id, identity, relay) = self.effect_record(handle)?;
        relay.response_finish(event_id, identity)?;
        self.resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .effects
            .remove(self.namespace, handle)?;
        Ok(())
    }

    pub fn effect_response_abort(&self, handle: u64) -> Result<(), u32> {
        let (_, event_id, identity, relay) = self.effect_record(handle)?;
        relay.response_abort(event_id, identity)
    }

    pub fn effect_ack(&self, handle: u64) -> Result<(), u32> {
        let (_, event_id, identity, relay) = self.effect_record(handle)?;
        let (kind, socket) = {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            let record = resources.effects.get(self.namespace, handle)?;
            (record.kind, record.socket)
        };
        if kind == contract::MC_HOST_EVENT_WS_CLOSE {
            relay.ack_socket_close(event_id, identity)?;
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            resources.effects.remove(self.namespace, handle)?;
            resources
                .sockets
                .remove(self.namespace, socket.ok_or(contract::MC_HOST_INTERNAL)?)?;
            return Ok(());
        }
        let original_handle = relay.ack_cancelled(event_id, identity)?;
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        resources.effects.remove(self.namespace, handle)?;
        let original = resources
            .effects
            .find(self.namespace, |record| {
                record.identity == Some(original_handle)
            })
            .unwrap_or(original_handle);
        resources.effects.remove(self.namespace, original)?;
        Ok(())
    }

    fn socket_record(&self, handle: u64) -> Result<(Arc<Relay>, i32), u32> {
        let (vm_handle, bridge_handle) = {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            let record = resources.sockets.get(self.namespace, handle)?;
            (record.vm, record.bridge_handle)
        };
        let vm = self.vm(vm_handle)?;
        Ok((
            Arc::clone(vm.relay.as_ref().ok_or(contract::MC_HOST_INTERNAL)?),
            bridge_handle,
        ))
    }

    pub fn socket_push(&self, handle: u64, data: &[u8]) -> Result<(), u32> {
        let (relay, bridge_handle) = self.socket_record(handle)?;
        relay.socket_push(bridge_handle, data)
    }

    pub fn socket_close(&self, handle: u64) -> Result<(), u32> {
        let (relay, bridge_handle) = self.socket_record(handle)?;
        relay.socket_close(bridge_handle)
    }

    pub fn load_kernel(&self, wasm: &[u8]) -> Result<(u64, [u8; 32]), u32> {
        if wasm.is_empty() {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        if wasm.len() > self.limits.max_kernel_bytes {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        {
            let resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            if resources.kernels.live >= self.limits.max_kernels
                || resources
                    .kernel_bytes
                    .checked_add(wasm.len())
                    .is_none_or(|total| total > self.limits.max_kernel_bytes)
            {
                return Err(contract::MC_HOST_RESOURCE_LIMIT);
            }
        }
        // A runtime call reference protects this runtime while compilation runs.
        // Hold no resource table lock across Wasmtime compilation.
        let digest = self.cache.load(wasm).map_err(|error| {
            if error.is::<KernelCacheLimit>() {
                contract::MC_HOST_RESOURCE_LIMIT
            } else {
                contract::MC_HOST_KERNEL_ERROR
            }
        })?;
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        if resources.kernels.live >= self.limits.max_kernels
            || resources
                .kernel_bytes
                .checked_add(wasm.len())
                .is_none_or(|total| total > self.limits.max_kernel_bytes)
        {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        let record = KernelRecord {
            bytes: Arc::from(wasm),
            digest,
            pins: 0,
        };
        let handle = resources.kernels.insert(self.namespace, record)?;
        resources.kernel_bytes += wasm.len();
        Ok((handle, digest))
    }

    pub fn close_kernel(&self, handle: u64) -> Result<(), u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        if resources.kernels.get(self.namespace, handle)?.pins != 0 {
            return Err(contract::MC_HOST_BUSY);
        }
        let record = resources.kernels.remove(self.namespace, handle)?;
        resources.kernel_bytes -= record.bytes.len();
        Ok(())
    }

    fn unpin_kernel(&self, handle: u64) -> Result<(), u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let record = resources.kernels.get_mut(self.namespace, handle)?;
        record.pins = record
            .pins
            .checked_sub(1)
            .ok_or(contract::MC_HOST_INTERNAL)?;
        Ok(())
    }

    pub fn create_vm(
        &self,
        kernel_handle: u64,
        plan_handle: u64,
        config: VmConfig,
    ) -> Result<u64, u32> {
        if config.layers.len() > self.limits.max_layers
            || config.requested_workers.is_some_and(|workers| workers < 0)
            || !(0..=4).contains(&config.contract_tier)
        {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        if config
            .layers
            .iter()
            .try_fold(0usize, |total, layer| total.checked_add(layer.len()))
            .is_none_or(|total| total > self.limits.max_image_bytes)
        {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        let capabilities = self.plan_capabilities(plan_handle)?;
        let deterministic = config.ambient.is_some();
        if deterministic && capabilities.as_ref().is_some_and(|plan| plan.native_net) {
            return Err(contract::MC_HOST_UNSUPPORTED);
        }
        let native_net = capabilities
            .as_ref()
            .filter(|plan| plan.native_net)
            .map(|plan| {
                RealNet::new()
                    .with_connections(plan.connections.clone())
                    .with_connection_policies(plan.policies.clone())
                    .map_err(|_| contract::MC_HOST_INVALID_ARGUMENT)
            })
            .transpose()?;
        let kernel_bytes = {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            if resources.vms.live >= self.limits.max_vms {
                return Err(contract::MC_HOST_RESOURCE_LIMIT);
            }
            let record = resources.kernels.get_mut(self.namespace, kernel_handle)?;
            record.pins = record
                .pins
                .checked_add(1)
                .ok_or(contract::MC_HOST_RESOURCE_LIMIT)?;
            Arc::clone(&record.bytes)
        };

        let output = OutputQueue::new(
            self.limits.max_output_bytes,
            self.limits.max_output_bytes * 3 / 4,
            self.limits.max_output_records,
        );
        let mut builder = KernelHostBuilder::new(kernel_bytes.to_vec())
            .with_module_cache(Arc::clone(&self.cache))
            .with_layers(config.layers)
            .with_contract(
                config.contract_tier,
                config.contract_budget_mib,
                config.contract_fuel,
            )
            .with_stdout(wake_sink(&output, STDOUT, &self.notifier))
            .with_stderr(wake_sink(&output, STDERR, &self.notifier))
            .with_log(wake_sink(&output, LOG, &self.notifier));
        let relay = Some({
            Relay::new(
                capabilities.as_ref().map_or_else(Default::default, |plan| {
                    plan.routes.keys().cloned().collect()
                }),
                capabilities
                    .as_ref()
                    .is_some_and(|plan| plan.persist_identity.is_some()),
                capabilities
                    .as_ref()
                    .is_some_and(|plan| plan.http_identity.is_some()),
                self.limits.relay,
                self.notifier.clone(),
                deterministic,
            )
        });
        if let Some(relay) = &relay {
            builder = builder.with_host_call(relay.adapter());
            if relay.persist_enabled() {
                builder = builder.with_persist(relay.persist_adapter());
            }
            if relay.http_enabled() {
                builder = builder.with_net(relay.net_adapter());
            } else if let Some(net) = native_net {
                let net = net.with_tool_approver(relay.approver());
                builder = builder.with_net(Box::new(net));
            }
        }
        let ambient = config.ambient.map(Ambient::new);
        if let Some(ambient) = &ambient {
            builder = builder.with_clock(ambient.clock()).with_rng(ambient.rng());
        }
        if let Some(workers) = config.requested_workers {
            builder = builder.with_workers(workers);
        }
        let mut host = match builder.build_pre_prompt() {
            Ok(host) => host,
            Err(_) => {
                self.unpin_kernel(kernel_handle)?;
                return Err(contract::MC_HOST_KERNEL_ERROR);
            }
        };
        if let Some((cols, rows)) = config.terminal_size {
            if host.resize_terminal(cols, rows).is_err() {
                self.unpin_kernel(kernel_handle)?;
                return Err(contract::MC_HOST_KERNEL_ERROR);
            }
        }
        let exit_code = host.exit_code();
        let vm = Arc::new(VmRecord {
            kernel_handle,
            ambient,
            host: Mutex::new(Some(host)),
            output,
            observed: Mutex::new(VmObserved {
                last_tick: if exit_code.is_some() {
                    contract::MC_HOST_TICK_EXITED
                } else {
                    contract::MC_HOST_TICK_RUNNABLE
                },
                exit_code,
                poisoned: false,
                closing: false,
            }),
            operations: Mutex::new(Vec::new()),
            relay,
            attachments: Mutex::new(capabilities),
            max_drive_ticks: self.limits.max_drive_ticks,
            _snapshot_anchor: None,
        });
        let inserted = {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            if resources.vms.live >= self.limits.max_vms {
                Err(contract::MC_HOST_RESOURCE_LIMIT)
            } else {
                resources.vms.insert(self.namespace, vm)
            }
        };
        if inserted.is_err() {
            self.unpin_kernel(kernel_handle)?;
        }
        inserted
    }

    pub fn restore_vm(
        &self,
        kernel_handle: u64,
        plan_handle: u64,
        mode: u32,
        snapshot: &[u8],
        baseline: Option<&[u8]>,
        manifest_bytes: Option<&[u8]>,
        ambient: Option<AmbientInputs>,
    ) -> Result<u64, u32> {
        self.restore_vm_inner(
            kernel_handle,
            plan_handle,
            mode,
            snapshot,
            baseline,
            manifest_bytes,
            ambient,
            false,
        )
    }

    fn restore_vm_inner(
        &self,
        kernel_handle: u64,
        plan_handle: u64,
        mode: u32,
        snapshot: &[u8],
        baseline: Option<&[u8]>,
        manifest_bytes: Option<&[u8]>,
        ambient: Option<AmbientInputs>,
        fork_catalog: bool,
    ) -> Result<u64, u32> {
        let deterministic = ambient.is_some();
        if snapshot.is_empty()
            || snapshot.len() > self.limits.max_snapshot_bytes
            || baseline
                .is_some_and(|base| base.is_empty() || base.len() > self.limits.max_snapshot_bytes)
        {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        // A full snapshot that is byte for byte an imported baseline was checked
        // when it was imported. Equal bytes need no second check, so the restore
        // works from the baseline's own copy and its check.
        let verified: Option<VerifiedBase> = {
            let full = baseline.unwrap_or(snapshot);
            let resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            let found = resources
                .baselines
                .values()
                .filter(|record| record.kernel_handle == kernel_handle)
                .filter_map(|record| record.verified.as_ref())
                .find(|verified| verified.bytes() == full)
                .cloned();
            found
        };
        let capabilities = if mode == contract::MC_HOST_RESTORE_STRICT {
            self.plan_capabilities(plan_handle)?
        } else {
            None
        };
        if deterministic && capabilities.as_ref().is_some_and(|plan| plan.native_net) {
            return Err(contract::MC_HOST_UNSUPPORTED);
        }
        let native_net = capabilities
            .as_ref()
            .filter(|plan| plan.native_net)
            .map(|plan| {
                RealNet::new()
                    .with_connections(plan.connections.clone())
                    .with_connection_policies(plan.policies.clone())
                    .map_err(|_| contract::MC_HOST_INVALID_ARGUMENT)
            })
            .transpose()?;
        let mut carried = Vec::new();
        if mode == contract::MC_HOST_RESTORE_STRICT {
            if let Some(bytes) = manifest_bytes {
                let manifest = SnapshotAttachmentManifest::decode(bytes)
                    .map_err(|_| contract::MC_HOST_INVALID_ARGUMENT)?;
                if manifest.operations.len() > self.limits.max_operations_per_vm {
                    return Err(contract::MC_HOST_RESOURCE_LIMIT);
                }
                carried = manifest.operations.clone();
                // The manifest names the snapshot by its exact bytes. Whether those
                // bytes are a sound snapshot is settled by the restore itself.
                let content_digest = match (&verified, baseline) {
                    (Some(verified), None) => verified.description().content_digest,
                    _ => host::snapshot_content_digest(snapshot),
                };
                if manifest.content_digest != content_digest {
                    return Err(contract::MC_HOST_SNAPSHOT_ERROR);
                }
                let mut routes = BTreeMap::new();
                for route in manifest.routes {
                    if route.name.is_empty()
                        || route.identity.is_empty()
                        || routes.insert(route.name, route.identity).is_some()
                    {
                        return Err(contract::MC_HOST_INVALID_ARGUMENT);
                    }
                }
                if routes
                    != capabilities
                        .as_ref()
                        .map_or_else(BTreeMap::new, |p| p.routes.clone())
                    || manifest.persist_identity
                        != capabilities
                            .as_ref()
                            .and_then(|p| p.persist_identity.clone())
                    || manifest.http_identity
                        != capabilities.as_ref().and_then(|p| p.http_identity.clone())
                    || manifest.native_net != capabilities.as_ref().is_some_and(|p| p.native_net)
                    || manifest.policy_digest
                        != capabilities
                            .as_ref()
                            .and_then(|p| policy_digest(&p.policies))
                    || manifest.connections
                        != capabilities.as_ref().map_or_else(Vec::new, |p| {
                            p.connection_identities
                                .iter()
                                .map(|(reference, origins)| ConnectionIdentity {
                                    reference: reference.clone(),
                                    origins: origins
                                        .iter()
                                        .cloned()
                                        .map(|value| ConnectionOrigin { value })
                                        .collect(),
                                })
                                .collect()
                        })
                {
                    return Err(contract::MC_HOST_INVALID_STATE);
                }
            } else if capabilities.as_ref().is_some_and(|p| {
                p.persist_identity.is_some() || p.http_identity.is_some() || p.native_net
            }) {
                return Err(contract::MC_HOST_INVALID_STATE);
            }
        }
        if capabilities.as_ref().is_some_and(|plan| {
            plan.host_tools
                .iter()
                .any(|tool| !plan.routes.contains_key(&tool.binding_name))
        }) {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        // A VM restored from caller bytes keeps a copy of its full snapshot, so
        // that later captures need not hash it again. A VM restored from an
        // imported baseline keeps nothing: the baseline holds its bytes and its
        // check, once, for every VM.
        let (transient_bytes, retained_bytes) = match (&verified, baseline) {
            (Some(_), Some(_)) => (snapshot.len(), 0),
            (Some(_), None) => (0, 0),
            (None, _) => (
                snapshot
                    .len()
                    .checked_add(baseline.map_or(0, |bytes| bytes.len()))
                    .ok_or(contract::MC_HOST_RESOURCE_LIMIT)?,
                baseline.map_or(snapshot.len(), |bytes| bytes.len()),
            ),
        };
        let kernel_bytes = {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            if resources.vms.live >= self.limits.max_vms {
                return Err(contract::MC_HOST_RESOURCE_LIMIT);
            }
            if resources
                .snapshot_bytes
                .checked_add(transient_bytes)
                .is_none_or(|total| total > self.limits.max_snapshot_total_bytes)
            {
                return Err(contract::MC_HOST_RESOURCE_LIMIT);
            }
            let record = resources.kernels.get_mut(self.namespace, kernel_handle)?;
            record.pins = record
                .pins
                .checked_add(1)
                .ok_or(contract::MC_HOST_RESOURCE_LIMIT)?;
            let bytes = Arc::clone(&record.bytes);
            resources.snapshot_bytes += transient_bytes;
            bytes
        };
        let incremental = baseline.is_some();
        let (snapshot, baseline): (Arc<[u8]>, Option<Arc<[u8]>>) = match &verified {
            Some(verified) if incremental => (Arc::from(snapshot), Some(verified.shared())),
            Some(verified) => (verified.shared(), None),
            None => (Arc::from(snapshot), baseline.map(Arc::from)),
        };
        let output = OutputQueue::new(
            self.limits.max_output_bytes,
            self.limits.max_output_bytes * 3 / 4,
            self.limits.max_output_records,
        );
        let mut builder = KernelHostBuilder::new(kernel_bytes.to_vec())
            .with_module_cache(Arc::clone(&self.cache))
            .with_stdout(wake_sink(&output, STDOUT, &self.notifier))
            .with_stderr(wake_sink(&output, STDERR, &self.notifier))
            .with_log(wake_sink(&output, LOG, &self.notifier));
        let relay = Some({
            Relay::new(
                capabilities.as_ref().map_or_else(Default::default, |plan| {
                    plan.routes.keys().cloned().collect()
                }),
                capabilities
                    .as_ref()
                    .is_some_and(|plan| plan.persist_identity.is_some()),
                capabilities
                    .as_ref()
                    .is_some_and(|plan| plan.http_identity.is_some()),
                self.limits.relay,
                self.notifier.clone(),
                deterministic,
            )
        });
        if let Some(relay) = &relay {
            builder = builder.with_host_call(relay.adapter());
            if relay.persist_enabled() {
                builder = builder.with_persist(relay.persist_adapter());
            }
            if relay.http_enabled() {
                builder = builder.with_net(relay.net_adapter());
            } else if let Some(net) = native_net {
                let net = net.with_tool_approver(relay.approver());
                builder = builder.with_net(Box::new(net));
            }
        }
        let ambient = ambient.map(Ambient::new);
        if let Some(ambient) = &ambient {
            builder = builder.with_clock(ambient.clock()).with_rng(ambient.rng());
        }
        let restored = match (&verified, baseline.as_deref()) {
            (Some(verified), Some(_)) => builder.restore_verified(&snapshot, verified),
            (Some(verified), None) => builder.restore_base(verified),
            (None, Some(base)) => builder.restore_incremental(&snapshot, base),
            (None, None) => builder.restore(&snapshot),
        };
        let mut host = match restored {
            Ok(host) => host,
            Err(_) => {
                self.unpin_kernel(kernel_handle)?;
                self.release_snapshot_charge(transient_bytes)?;
                return Err(contract::MC_HOST_SNAPSHOT_ERROR);
            }
        };
        let routes = capabilities.as_ref().map_or_else(Default::default, |plan| {
            plan.routes.keys().cloned().collect()
        });
        let connections = capabilities.as_ref().map_or_else(Default::default, |plan| {
            plan.connection_identities.keys().cloned().collect()
        });
        let catalog_valid = if mode != contract::MC_HOST_RESTORE_STRICT {
            true
        } else if fork_catalog {
            host::validate_native_fork_catalog(&mut host, &routes, &connections).is_ok()
        } else {
            host::validate_native_restored_catalog(
                &mut host,
                capabilities
                    .as_ref()
                    .map_or(&[], |plan| plan.host_tools.as_slice()),
                &connections,
            )
            .is_ok()
        };
        let strict_valid = mode != contract::MC_HOST_RESTORE_STRICT
            || (catalog_valid
                && host::validate_native_restored_mounts(
                    &mut host,
                    &routes,
                    manifest_bytes.is_some(),
                )
                .is_ok());
        if !strict_valid {
            self.unpin_kernel(kernel_handle)?;
            self.release_snapshot_charge(transient_bytes)?;
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        let exit_code = host.exit_code();
        let vm = Arc::new(VmRecord {
            kernel_handle,
            ambient,
            host: Mutex::new(Some(host)),
            output,
            observed: Mutex::new(VmObserved {
                last_tick: if exit_code.is_some() {
                    contract::MC_HOST_TICK_EXITED
                } else {
                    contract::MC_HOST_TICK_RUNNABLE
                },
                exit_code,
                poisoned: false,
                closing: false,
            }),
            operations: Mutex::new(Vec::new()),
            relay,
            attachments: Mutex::new(capabilities),
            max_drive_ticks: self.limits.max_drive_ticks,
            _snapshot_anchor: if verified.is_some() {
                None
            } else {
                Some(baseline.unwrap_or(snapshot))
            },
        });
        let inserted = {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            if resources.vms.live >= self.limits.max_vms {
                Err(contract::MC_HOST_RESOURCE_LIMIT)
            } else {
                resources.vms.insert(self.namespace, vm)
            }
        };
        if inserted.is_err() {
            self.unpin_kernel(kernel_handle)?;
            self.release_snapshot_charge(transient_bytes)?;
        } else {
            self.release_snapshot_charge(transient_bytes - retained_bytes)?;
        }
        let vm_handle = inserted?;
        // The operations that were running are in the restored kernel. Give each
        // a record here, so the caller can ask for them and nothing is orphaned.
        if let Err(error) = self.adopt_operations(vm_handle, &carried) {
            let _ = self.cancel_and_close_vm(vm_handle);
            let _ = self.close_vm(vm_handle);
            return Err(error);
        }
        Ok(vm_handle)
    }

    fn adopt_operations(&self, vm_handle: u64, carried: &[CarriedOperation]) -> Result<(), u32> {
        if carried.is_empty() {
            return Ok(());
        }
        let vm = self.vm(vm_handle)?;
        for (index, operation) in carried.iter().enumerate() {
            let record = Arc::new(OperationRecord::carried(
                vm_handle,
                operation.kind,
                operation.job,
                self.limits.max_operation_result_bytes,
            )?);
            record.set_ordinal(index as u64 + 1);
            self.resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?
                .operations
                .insert(self.namespace, Arc::clone(&record))?;
            vm.operations
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?
                .push(Arc::downgrade(&record));
        }
        if let Some(relay) = &vm.relay {
            relay.operations_carried(carried.len() as u64)?;
        }
        Ok(())
    }

    /// The handle of the operation a VM carried across its last snapshot at
    /// position `ordinal`, counting from one in the order they were started.
    pub fn carried_operation(&self, vm_handle: u64, ordinal: u64) -> Result<u64, u32> {
        let vm = self.vm(vm_handle)?;
        if ordinal == 0 {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        let record = vm
            .live_operations()?
            .into_iter()
            .find(|record| record.ordinal() == ordinal)
            .ok_or(contract::MC_HOST_STALE_HANDLE)?;
        self.resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .operations
            .find(self.namespace, |candidate| Arc::ptr_eq(candidate, &record))
            .ok_or(contract::MC_HOST_STALE_HANDLE)
    }

    /// Fork through the same full-MCSN and strict-restore path as an external
    /// caller. The temporary plan is a private copy of the source VM's live
    /// native attachment registry.
    pub fn fork_vm(&self, source_handle: u64) -> Result<u64, u32> {
        let source = self.vm(source_handle)?;
        let (snapshot_handle, _, source_attachments) =
            self.begin_snapshot_inner(source_handle, None, false)?;
        let result = (|| {
            let snapshot = self.snapshot_record(snapshot_handle)?;
            let plan_handle = if let Some(mut plan) = source_attachments {
                plan.sealed = true;
                let mut resources = self
                    .resources
                    .lock()
                    .map_err(|_| contract::MC_HOST_INTERNAL)?;
                if resources.plans.live >= self.limits.max_plans {
                    return Err(contract::MC_HOST_RESOURCE_LIMIT);
                }
                resources.plans.insert(self.namespace, plan)?
            } else {
                0
            };
            let restored = self.restore_vm_inner(
                source.kernel_handle,
                plan_handle,
                contract::MC_HOST_RESTORE_STRICT,
                &snapshot.bytes,
                None,
                Some(&snapshot.attachment_manifest),
                source.ambient.as_ref().map(Ambient::fork_inputs),
                true,
            );
            let closed_plan = if plan_handle == 0 {
                Ok(())
            } else {
                self.close_plan(plan_handle)
            };
            match (restored, closed_plan) {
                (Ok(child), Ok(())) => Ok(child),
                (Ok(child), Err(error)) => {
                    let _ = self.close_vm(child);
                    Err(error)
                }
                (Err(error), _) => Err(error),
            }
        })();
        let closed_snapshot = self.close_snapshot(snapshot_handle);
        match (result, closed_snapshot) {
            (Ok(child), Ok(())) => Ok(child),
            (Ok(child), Err(error)) => {
                let _ = self.close_vm(child);
                Err(error)
            }
            (Err(error), _) => Err(error),
        }
    }

    fn release_snapshot_charge(&self, amount: usize) -> Result<(), u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        resources.snapshot_bytes = resources
            .snapshot_bytes
            .checked_sub(amount)
            .ok_or(contract::MC_HOST_INTERNAL)?;
        Ok(())
    }

    pub fn import_baseline(
        &self,
        kernel_handle: u64,
        bytes: &[u8],
    ) -> Result<(u64, SnapshotDescription), u32> {
        if bytes.is_empty() || bytes.len() > self.limits.max_snapshot_bytes {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        if host::snapshot_is_incremental(bytes).map_err(|_| contract::MC_HOST_SNAPSHOT_ERROR)? {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        // The one full check of these bytes. Every capture and restore against
        // the baseline afterwards relies on it.
        let verified =
            VerifiedBase::verify(Arc::from(bytes)).map_err(|_| contract::MC_HOST_SNAPSHOT_ERROR)?;
        let description = verified.description();
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        if resources.baselines.live + resources.snapshots.live >= self.limits.max_snapshot_handles {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        if resources
            .snapshot_bytes
            .checked_add(bytes.len())
            .is_none_or(|total| total > self.limits.max_snapshot_total_bytes)
        {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        let kernel = resources.kernels.get_mut(self.namespace, kernel_handle)?;
        if kernel.digest != description.kernel_digest {
            return Err(contract::MC_HOST_SNAPSHOT_ERROR);
        }
        kernel.pins = kernel
            .pins
            .checked_add(1)
            .ok_or(contract::MC_HOST_RESOURCE_LIMIT)?;
        let record = Arc::new(SnapshotRecord {
            bytes: verified.shared(),
            attachment_manifest: Vec::new(),
            kernel_handle,
            verified: Some(verified),
        });
        match resources.baselines.insert(self.namespace, record) {
            Ok(handle) => {
                resources.snapshot_bytes += bytes.len();
                Ok((handle, description))
            }
            Err(error) => {
                resources
                    .kernels
                    .get_mut(self.namespace, kernel_handle)?
                    .pins -= 1;
                Err(error)
            }
        }
    }

    pub fn baseline(&self, handle: u64) -> Result<Arc<SnapshotRecord>, u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        Ok(Arc::clone(resources.baselines.get(self.namespace, handle)?))
    }

    pub fn close_baseline(&self, handle: u64) -> Result<(), u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let record = resources.baselines.remove(self.namespace, handle)?;
        resources.snapshot_bytes -= record.bytes.len();
        resources
            .kernels
            .get_mut(self.namespace, record.kernel_handle)?
            .pins -= 1;
        Ok(())
    }

    pub fn begin_snapshot(
        &self,
        vm_handle: u64,
        baseline_handle: Option<u64>,
        carry: bool,
    ) -> Result<(u64, SnapshotDescription), u32> {
        let (handle, description, _) =
            self.begin_snapshot_inner(vm_handle, baseline_handle, carry)?;
        Ok((handle, description))
    }

    fn begin_snapshot_inner(
        &self,
        vm_handle: u64,
        baseline_handle: Option<u64>,
        carry: bool,
    ) -> Result<(u64, SnapshotDescription, Option<PlanRecord>), u32> {
        let vm = self.vm(vm_handle)?;
        let baseline = match baseline_handle {
            Some(handle) => {
                let record = self.baseline(handle)?;
                if record.kernel_handle != vm.kernel_handle {
                    return Err(contract::MC_HOST_SNAPSHOT_ERROR);
                }
                Some(record)
            }
            None => None,
        };
        let mut reservation = {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            if resources.baselines.live + resources.snapshots.live
                >= self.limits.max_snapshot_handles
            {
                return Err(contract::MC_HOST_RESOURCE_LIMIT);
            }
            let available = self
                .limits
                .max_snapshot_total_bytes
                .checked_sub(resources.snapshot_bytes)
                .ok_or(contract::MC_HOST_INTERNAL)?;
            if available == 0 {
                return Err(contract::MC_HOST_RESOURCE_LIMIT);
            }
            resources.snapshot_bytes += available;
            SnapshotCaptureReservation {
                runtime: self,
                reserved: available,
            }
        };
        let attachments = vm
            .attachments
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let live_manifest = live_manifest(attachments.as_ref());
        let bytes = vm.snapshot(
            baseline
                .as_ref()
                .and_then(|record| record.verified.as_ref()),
            self.limits.max_snapshot_bytes.min(reservation.reserved),
            carry,
        )?;
        // The capture wrote this header from the image it had in hand; there is
        // nothing to find out by rebuilding the image and hashing it again.
        let description =
            host::describe_capture(&bytes).map_err(|_| contract::MC_HOST_SNAPSHOT_ERROR)?;
        if let Some(relay) = &vm.relay {
            relay.mark_snapshot(&description.content_digest)?;
        }
        // The operations still running are in the capture. A VM restored from
        // it numbers them from one in the order they were started, so this VM
        // does the same now: the two then call every operation alike.
        let mut carried = Vec::new();
        for record in vm.live_operations()? {
            if let Some(job) = record.kernel_job()? {
                carried.push(CarriedOperation {
                    kind: record.kind,
                    job,
                });
                record.set_ordinal(carried.len() as u64);
            }
        }
        if let Some(relay) = &vm.relay {
            relay.operations_carried(carried.len() as u64)?;
        }
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        if resources.baselines.live + resources.snapshots.live >= self.limits.max_snapshot_handles {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        let length = bytes.len();
        let attachment_manifest = SnapshotAttachmentManifest {
            content_digest: description.content_digest.to_vec(),
            routes: live_manifest.routes,
            persist_identity: live_manifest.persist_identity,
            http_identity: live_manifest.http_identity,
            native_net: live_manifest.native_net,
            policy_digest: live_manifest.policy_digest,
            connections: live_manifest.connections,
            operations: carried,
        }
        .encode();
        if attachment_manifest.len() > contract::SNAPSHOT_ATTACHMENT_MANIFEST_MAX_FRAME_BYTES
            || attachment_manifest.len() > self.limits.max_message_bytes
        {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        let record = Arc::new(SnapshotRecord {
            bytes: bytes.into(),
            attachment_manifest,
            kernel_handle: vm.kernel_handle,
            verified: None,
        });
        let handle = resources.snapshots.insert(self.namespace, record)?;
        resources.snapshot_bytes -= reservation.reserved - length;
        reservation.reserved = 0;
        Ok((handle, description, attachments.clone()))
    }

    pub fn snapshot_record(&self, handle: u64) -> Result<Arc<SnapshotRecord>, u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        Ok(Arc::clone(resources.snapshots.get(self.namespace, handle)?))
    }

    pub fn close_snapshot(&self, handle: u64) -> Result<(), u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let record = resources.snapshots.remove(self.namespace, handle)?;
        resources.snapshot_bytes -= record.bytes.len();
        Ok(())
    }

    pub fn vm(&self, handle: u64) -> Result<Arc<VmRecord>, u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        Ok(Arc::clone(resources.vms.get(self.namespace, handle)?))
    }

    pub fn start_exec(
        &self,
        vm_handle: u64,
        kind: u32,
        request: ctl_rust::ExecRequest,
    ) -> Result<u64, u32> {
        if (kind == contract::MC_HOST_OP_EXEC_SHELL && request.command.is_none())
            || (kind == contract::MC_HOST_OP_EXEC_DIRECT && request.argv.is_empty())
            || (kind != contract::MC_HOST_OP_EXEC_SHELL && kind != contract::MC_HOST_OP_EXEC_DIRECT)
        {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        let vm = self.vm(vm_handle)?;
        let mut host = vm.host.try_lock().map_err(|_| contract::MC_HOST_BUSY)?;
        let host = host.as_mut().ok_or(contract::MC_HOST_INVALID_STATE)?;
        let observed = vm.observed.lock().map_err(|_| contract::MC_HOST_INTERNAL)?;
        if observed.closing || observed.exit_code.is_some() {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        if observed.poisoned {
            return Err(contract::MC_HOST_POISONED);
        }
        drop(observed);
        if vm.live_operations()?.len() >= self.limits.max_operations_per_vm {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }

        let record = Arc::new(OperationRecord::new(
            vm_handle,
            kind,
            self.limits.max_operation_result_bytes,
        ));
        let handle = {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            resources
                .operations
                .insert(self.namespace, Arc::clone(&record))?
        };
        vm.operations
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .push(Arc::downgrade(&record));
        let options = ExecOptions {
            cwd: request.cwd,
            env: request.env,
            stdin: request.stdin,
        };
        let started = if kind == contract::MC_HOST_OP_EXEC_SHELL {
            host.exec_start(
                request
                    .command
                    .as_deref()
                    .ok_or(contract::MC_HOST_INVALID_ARGUMENT)?,
                options,
            )
        } else {
            let mut args = request.argv.into_iter().map(|arg| arg.value);
            let program = args.next().ok_or(contract::MC_HOST_INVALID_ARGUMENT)?;
            host.run_start(&program, &args.collect::<Vec<_>>(), options)
        };
        match started {
            Ok(job) => {
                if let Err(error) = record.set_exec_job(job) {
                    let _ = host.exec_cancel(job);
                    self.remove_operation(handle)?;
                    return Err(error);
                }
                Ok(handle)
            }
            Err(_) => {
                self.remove_operation(handle)?;
                Err(contract::MC_HOST_KERNEL_ERROR)
            }
        }
    }

    pub fn start_service(
        &self,
        vm_handle: u64,
        kind: u32,
        request: ctl_rust::SvcRequest,
    ) -> Result<u64, u32> {
        let vm = self.vm(vm_handle)?;
        let mut host = vm.host.try_lock().map_err(|_| contract::MC_HOST_BUSY)?;
        let host = host.as_mut().ok_or(contract::MC_HOST_INVALID_STATE)?;
        let observed = vm.observed.lock().map_err(|_| contract::MC_HOST_INTERNAL)?;
        if observed.closing || observed.exit_code.is_some() {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        if observed.poisoned {
            return Err(contract::MC_HOST_POISONED);
        }
        drop(observed);
        if vm.live_operations()?.len() >= self.limits.max_operations_per_vm {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        let record = Arc::new(OperationRecord::new(
            vm_handle,
            kind,
            self.limits.max_operation_result_bytes,
        ));
        let handle = {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            resources
                .operations
                .insert(self.namespace, Arc::clone(&record))?
        };
        vm.operations
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .push(Arc::downgrade(&record));
        match host.service_start(&request.service, &request.request) {
            Ok(job) => {
                if let Err(error) = record.set_service_job(job) {
                    let _ = host.service_cancel(job);
                    self.remove_operation(handle)?;
                    return Err(error);
                }
                Ok(handle)
            }
            Err(_) => {
                self.remove_operation(handle)?;
                Err(contract::MC_HOST_KERNEL_ERROR)
            }
        }
    }

    pub fn start_commit(&self, vm_handle: u64) -> Result<u64, u32> {
        let vm = self.vm(vm_handle)?;
        let mut host = vm.host.try_lock().map_err(|_| contract::MC_HOST_BUSY)?;
        let host = host.as_mut().ok_or(contract::MC_HOST_INVALID_STATE)?;
        let observed = vm.observed.lock().map_err(|_| contract::MC_HOST_INTERNAL)?;
        if observed.closing || observed.exit_code.is_some() {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        if observed.poisoned {
            return Err(contract::MC_HOST_POISONED);
        }
        drop(observed);
        if vm.live_operations()?.len() >= self.limits.max_operations_per_vm {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        if host
            .inflight_egress()
            .map_err(|_| contract::MC_HOST_KERNEL_ERROR)?
            != 0
            || host
                .pending_commits()
                .map_err(|_| contract::MC_HOST_KERNEL_ERROR)?
                != 0
        {
            return Err(contract::MC_HOST_NOT_QUIESCENT);
        }
        let record = Arc::new(OperationRecord::new(
            vm_handle,
            contract::MC_HOST_OP_COMMIT_LAYER,
            self.limits.max_operation_result_bytes,
        ));
        let handle = {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            resources
                .operations
                .insert(self.namespace, Arc::clone(&record))?
        };
        vm.operations
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .push(Arc::downgrade(&record));
        match host.commit_layer() {
            Ok((layer, digest)) => {
                let payload = contract::LayerCommitResult { digest, layer }.encode();
                record.complete(0, payload)?;
                Ok(handle)
            }
            Err(_) => {
                self.remove_operation(handle)?;
                Err(contract::MC_HOST_KERNEL_ERROR)
            }
        }
    }

    pub fn start_mount(&self, vm_handle: u64, path: &str, action: MountAction) -> Result<u64, u32> {
        if path.is_empty() || !path.starts_with('/') || path.contains('\0') {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        let vm = self.vm(vm_handle)?;
        let mut host = vm.host.try_lock().map_err(|_| contract::MC_HOST_BUSY)?;
        let host = host.as_mut().ok_or(contract::MC_HOST_INVALID_STATE)?;
        let observed = vm.observed.lock().map_err(|_| contract::MC_HOST_INTERNAL)?;
        if observed.closing || observed.exit_code.is_some() {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        if observed.poisoned {
            return Err(contract::MC_HOST_POISONED);
        }
        drop(observed);
        if matches!(action, MountAction::Mount { .. })
            && !vm.relay.as_ref().is_some_and(|relay| relay.has_route(path))
        {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        if vm.live_operations()?.len() >= self.limits.max_operations_per_vm {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        let kind = match action {
            MountAction::Mount { .. } => contract::MC_HOST_OP_MOUNT,
            MountAction::Unmount => contract::MC_HOST_OP_UNMOUNT,
            MountAction::Invalidate => contract::MC_HOST_OP_MOUNT_INVALIDATE,
        };
        let record = Arc::new(OperationRecord::new(
            vm_handle,
            kind,
            self.limits.max_operation_result_bytes,
        ));
        let handle = {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            resources
                .operations
                .insert(self.namespace, Arc::clone(&record))?
        };
        vm.operations
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .push(Arc::downgrade(&record));
        let result = match action {
            MountAction::Mount {
                read_only,
                revalidate: false,
            } => host.mount(path, read_only),
            MountAction::Mount {
                read_only,
                revalidate: true,
            } => host.mount_revalidating(path, read_only),
            MountAction::Unmount => host.unmount(path),
            MountAction::Invalidate => host.mount_invalidate(path),
        };
        match result {
            Ok(()) => {
                record.complete(0, Vec::new())?;
                Ok(handle)
            }
            Err(_) => {
                self.remove_operation(handle)?;
                Err(contract::MC_HOST_KERNEL_ERROR)
            }
        }
    }

    pub fn start_retry(
        &self,
        vm_handle: u64,
        kind: u32,
        action: ControlRetryAction,
    ) -> Result<u64, u32> {
        let vm = self.vm(vm_handle)?;
        let host = vm.host.try_lock().map_err(|_| contract::MC_HOST_BUSY)?;
        if host.is_none() {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        let observed = vm.observed.lock().map_err(|_| contract::MC_HOST_INTERNAL)?;
        if observed.closing || observed.exit_code.is_some() {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        if observed.poisoned {
            return Err(contract::MC_HOST_POISONED);
        }
        drop(observed);
        if vm.live_operations()?.len() >= self.limits.max_operations_per_vm {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        let record = Arc::new(OperationRecord::new_retry(
            vm_handle,
            kind,
            action,
            self.limits.max_operation_result_bytes,
        ));
        let handle = {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            resources
                .operations
                .insert(self.namespace, Arc::clone(&record))?
        };
        vm.operations
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .push(Arc::downgrade(&record));
        Ok(handle)
    }

    pub fn start_catalog(&self, vm_handle: u64, update: NativeCatalogUpdate) -> Result<u64, u32> {
        let vm = self.vm(vm_handle)?;
        let attachments = vm
            .attachments
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let host = vm.host.try_lock().map_err(|_| contract::MC_HOST_BUSY)?;
        if host.is_none() {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        let observed = vm.observed.lock().map_err(|_| contract::MC_HOST_INTERNAL)?;
        if observed.closing || observed.exit_code.is_some() {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        if observed.poisoned {
            return Err(contract::MC_HOST_POISONED);
        }
        drop(observed);
        if update
            .binding_names
            .iter()
            .any(|name| !vm.relay.as_ref().is_some_and(|relay| relay.has_route(name)))
            || update.connection_refs.iter().any(|reference| {
                !attachments
                    .as_ref()
                    .is_some_and(|plan| plan.connection_identities.contains_key(reference))
            })
        {
            return Err(contract::MC_HOST_INVALID_ARGUMENT);
        }
        if vm.live_operations()?.len() >= self.limits.max_operations_per_vm {
            return Err(contract::MC_HOST_RESOURCE_LIMIT);
        }
        let record = Arc::new(OperationRecord::new_catalog(
            vm_handle,
            update,
            self.limits.max_operation_result_bytes,
        ));
        let handle = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .operations
            .insert(self.namespace, Arc::clone(&record))?;
        vm.operations
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .push(Arc::downgrade(&record));
        Ok(handle)
    }

    fn remove_operation(&self, handle: u64) -> Result<(), u32> {
        let record = {
            let mut resources = self
                .resources
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?;
            resources.operations.remove(self.namespace, handle)?
        };
        let vm = self.vm(record.vm)?;
        vm.operations
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .retain(|weak| {
                weak.upgrade()
                    .is_some_and(|active| !Arc::ptr_eq(&active, &record))
            });
        Ok(())
    }

    pub fn operation(&self, handle: u64) -> Result<Arc<OperationRecord>, u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        Ok(Arc::clone(
            resources.operations.get(self.namespace, handle)?,
        ))
    }

    pub fn operation_peek(&self, handle: u64) -> Result<Vec<u8>, u32> {
        let record = self.operation(handle)?;
        let vm = self.vm(record.vm)?;
        let mut host = vm.host.try_lock().map_err(|_| contract::MC_HOST_BUSY)?;
        let host = host.as_mut().ok_or(contract::MC_HOST_INVALID_STATE)?;
        record.peek_stdout(host)
    }

    pub fn operation_cancel(&self, handle: u64) -> Result<(), u32> {
        let record = self.operation(handle)?;
        self.vm(record.vm)?.cancel_operation(&record)
    }

    /// Give a started operation its place in its VM's order and record the
    /// request that started it.
    pub fn record_operation_start(
        &self,
        vm_handle: u64,
        operation: u64,
        frame: &[u8],
    ) -> Result<(), u32> {
        let vm = self.vm(vm_handle)?;
        let Some(relay) = vm.relay.as_ref().filter(|relay| relay.deterministic()) else {
            return Ok(());
        };
        let record = self.operation(operation)?;
        let ordinal = relay.next_operation()?;
        record.set_ordinal(ordinal);
        relay.record(
            contract::MC_HOST_TRANSCRIPT_OPERATION_START,
            record.kind,
            ordinal,
            &[],
            frame,
        )
    }

    /// Apply one recorded entry: drive the VM to the entry's tick, then let the
    /// entry take effect there. Returns the operation an OPERATION_START entry
    /// started, and zero otherwise.
    pub fn replay_apply(&self, vm_handle: u64, frame: &[u8]) -> Result<u64, u32> {
        let entry =
            EffectTranscriptEntry::decode(frame).map_err(|_| contract::MC_HOST_INVALID_ARGUMENT)?;
        let vm = self.vm(vm_handle)?;
        let relay = vm
            .relay
            .as_ref()
            .filter(|relay| relay.deterministic())
            .ok_or(contract::MC_HOST_UNSUPPORTED)?;
        let target = u64::try_from(entry.tick).map_err(|_| contract::MC_HOST_INVALID_ARGUMENT)?;
        let identity =
            u64::try_from(entry.event_id).map_err(|_| contract::MC_HOST_INVALID_ARGUMENT)?;
        loop {
            let now = relay.ticks();
            if now == target {
                break;
            }
            if now > target {
                return Err(contract::MC_HOST_REPLAY_DIVERGED);
            }
            let step = u32::try_from(target - now)
                .unwrap_or(u32::MAX)
                .min(vm.max_drive_ticks);
            let driven = vm.drive(step, 0, None)?;
            if driven.ticks == 0 {
                return Err(
                    if driven.stop_reason == contract::MC_HOST_DRIVE_STOP_EXITED {
                        contract::MC_HOST_REPLAY_DIVERGED
                    } else {
                        contract::MC_HOST_WOULD_BLOCK
                    },
                );
            }
        }
        match entry.direction {
            contract::MC_HOST_TRANSCRIPT_REQUEST => {
                let (event_id, bridge_handle) =
                    relay.replay_request(entry.kind, identity, &entry.head, &entry.body)?;
                // The recorded handle belongs to the runtime that recorded it.
                // Give the lease one of this runtime's, so that a caller who
                // stops replaying here can answer it like any other.
                let mut resources = self
                    .resources
                    .lock()
                    .map_err(|_| contract::MC_HOST_INTERNAL)?;
                let socket = match bridge_handle {
                    Some(bridge_handle) if entry.kind == contract::MC_HOST_EVENT_WS_CONNECT => {
                        Some(resources.sockets.insert(
                            self.namespace,
                            SocketRecord {
                                vm: vm_handle,
                                bridge_handle,
                            },
                        )?)
                    }
                    Some(bridge_handle) => resources.sockets.find(self.namespace, |record| {
                        record.vm == vm_handle && record.bridge_handle == bridge_handle
                    }),
                    None => None,
                };
                return resources.effects.insert(
                    self.namespace,
                    EffectRecord {
                        vm: vm_handle,
                        event_id,
                        kind: entry.kind,
                        socket,
                        identity: Some(identity),
                    },
                );
            }
            contract::MC_HOST_TRANSCRIPT_RESPONSE => {
                relay.replay_response(
                    entry.kind,
                    identity,
                    entry.failed,
                    &entry.head,
                    &entry.body,
                )?;
                self.forget_replayed(vm_handle, identity, false)?
            }
            contract::MC_HOST_TRANSCRIPT_WS_INBOUND => {
                relay.replay_socket_push(identity, &entry.body)?
            }
            contract::MC_HOST_TRANSCRIPT_WS_CLOSE => relay.replay_socket_close(identity)?,
            contract::MC_HOST_TRANSCRIPT_ACK => {
                let original = relay.replay_ack(entry.kind, identity)?;
                self.forget_replayed(
                    vm_handle,
                    identity,
                    entry.kind == contract::MC_HOST_EVENT_WS_CLOSE,
                )?;
                if let Some(original) = original {
                    self.forget_replayed(vm_handle, original, false)?;
                }
            }
            contract::MC_HOST_TRANSCRIPT_RELEASE => {
                relay.replay_release(identity)?;
                self.forget_replayed(vm_handle, identity, false)?
            }
            contract::MC_HOST_TRANSCRIPT_AMBIENT => {
                let head: [u8; 24] = entry
                    .head
                    .as_slice()
                    .try_into()
                    .map_err(|_| contract::MC_HOST_INVALID_ARGUMENT)?;
                vm.set_ambient(AmbientInputs {
                    wall_ms: i64::from_le_bytes(head[..8].try_into().expect("eight bytes")),
                    monotonic_ms: i64::from_le_bytes(head[8..16].try_into().expect("eight bytes")),
                    entropy_seed: u64::from_le_bytes(head[16..].try_into().expect("eight bytes")),
                })?
            }
            contract::MC_HOST_TRANSCRIPT_TERMINAL_INPUT => vm.input(&entry.body)?,
            contract::MC_HOST_TRANSCRIPT_TERMINAL_RESIZE => {
                let head: [u8; 8] = entry
                    .head
                    .as_slice()
                    .try_into()
                    .map_err(|_| contract::MC_HOST_INVALID_ARGUMENT)?;
                vm.resize(
                    i32::from_le_bytes(head[..4].try_into().expect("four bytes")),
                    i32::from_le_bytes(head[4..].try_into().expect("four bytes")),
                )?
            }
            contract::MC_HOST_TRANSCRIPT_OPERATION_START => {
                return super::operation_api::start_frame(self, vm_handle, &entry.body);
            }
            contract::MC_HOST_TRANSCRIPT_OPERATION_CANCEL => {
                let record = vm
                    .live_operations()?
                    .into_iter()
                    .find(|record| record.ordinal() == identity)
                    .ok_or(contract::MC_HOST_REPLAY_DIVERGED)?;
                vm.cancel_operation(&record)?
            }
            contract::MC_HOST_TRANSCRIPT_SNAPSHOT => relay.mark_snapshot(&entry.head)?,
            // A plan holds host objects, so the caller repeats the update itself;
            // the entry only names the tick to do it at.
            contract::MC_HOST_TRANSCRIPT_ATTACH_UPDATE => {}
            _ => return Err(contract::MC_HOST_INVALID_ARGUMENT),
        }
        Ok(0)
    }

    /// Drop this runtime's handle for a lease a replay took, now that the
    /// recording has settled it, and with it the socket the lease closed.
    fn forget_replayed(&self, vm_handle: u64, identity: u64, with_socket: bool) -> Result<(), u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let Some(handle) = resources.effects.find(self.namespace, |record| {
            record.vm == vm_handle && record.identity == Some(identity)
        }) else {
            return Ok(());
        };
        let socket = resources.effects.get(self.namespace, handle)?.socket;
        resources.effects.remove(self.namespace, handle)?;
        if let (true, Some(socket)) = (with_socket, socket) {
            resources.sockets.remove(self.namespace, socket)?;
        }
        Ok(())
    }

    pub fn operation_close(&self, handle: u64) -> Result<(), u32> {
        let record = self.operation(handle)?;
        if record.pending()? {
            return Err(contract::MC_HOST_BUSY);
        }
        self.remove_operation(handle)
    }

    pub fn output_next(&self, vm_handle: u64) -> Result<Option<(u64, OutputRecord)>, u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let vm = Arc::clone(resources.vms.get(self.namespace, vm_handle)?);
        if vm
            .observed
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .closing
        {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        let Some(record) = vm.output.next() else {
            return Ok(None);
        };
        let lease = OutputLease {
            vm: vm_handle,
            queue: Arc::clone(&vm.output),
            record: record.clone(),
        };
        match resources.outputs.insert(self.namespace, lease) {
            Ok(handle) => Ok(Some((handle, record))),
            Err(error) => {
                vm.output.release(record.sequence());
                Err(error)
            }
        }
    }

    pub fn output_record(&self, handle: u64) -> Result<OutputRecord, u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        Ok(resources
            .outputs
            .get(self.namespace, handle)?
            .record
            .clone())
    }

    pub fn output_complete(&self, handle: u64, ack: bool) -> Result<(), u32> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let (vm_handle, queue, sequence) = {
            let lease = resources.outputs.get(self.namespace, handle)?;
            (lease.vm, Arc::clone(&lease.queue), lease.record.sequence())
        };
        if !ack
            && resources
                .vms
                .get(self.namespace, vm_handle)?
                .observed
                .lock()
                .map_err(|_| contract::MC_HOST_INTERNAL)?
                .closing
        {
            return Err(contract::MC_HOST_INVALID_STATE);
        }
        let done = if ack {
            queue.ack(sequence)
        } else {
            queue.release(sequence)
        };
        if !done {
            return Err(contract::MC_HOST_INTERNAL);
        }
        resources.outputs.remove(self.namespace, handle)?;
        Ok(())
    }

    /// An open VM closes only without children. A CLOSING VM closes once every
    /// cancellation notice is acknowledged; its remaining child handles retire.
    pub fn close_vm(&self, handle: u64) -> Result<(), u32> {
        let vm = self.vm(handle)?;
        let host_guard = match vm.host.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return Err(contract::MC_HOST_BUSY),
        };
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?;
        let closing = vm
            .observed
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .closing;
        let has_effect_children = |resources: &Resources| {
            resources.effects.slots.iter().any(|slot| {
                slot.value
                    .as_ref()
                    .is_some_and(|effect| effect.vm == handle)
            }) || resources.sockets.slots.iter().any(|slot| {
                slot.value
                    .as_ref()
                    .is_some_and(|socket| socket.vm == handle)
            })
        };
        if vm
            .relay
            .as_ref()
            .is_some_and(|relay| relay.has_live_events())
            || (!closing
                && (vm.output.stats().leased_records != 0
                    || !vm.live_operations()?.is_empty()
                    || has_effect_children(&*resources)))
        {
            return Err(contract::MC_HOST_BUSY);
        }
        vm.observed
            .lock()
            .map_err(|_| contract::MC_HOST_INTERNAL)?
            .closing = true;
        resources.outputs.retire_where(|lease| lease.vm == handle);
        resources
            .operations
            .retire_where(|operation| operation.vm == handle);
        resources.effects.retire_where(|effect| effect.vm == handle);
        resources.sockets.retire_where(|socket| socket.vm == handle);
        resources.vms.remove(self.namespace, handle)?;
        let kernel = resources
            .kernels
            .get_mut(self.namespace, vm.kernel_handle)?;
        kernel.pins = kernel
            .pins
            .checked_sub(1)
            .ok_or(contract::MC_HOST_INTERNAL)?;
        if let Some(anchor) = &vm._snapshot_anchor {
            resources.snapshot_bytes = resources
                .snapshot_bytes
                .checked_sub(anchor.len())
                .ok_or(contract::MC_HOST_INTERNAL)?;
        }
        drop(host_guard);
        Ok(())
    }

    /// First phase of two-phase close. The VM stays in CLOSING until `close_vm`
    /// observes that every cancellation notice has been acknowledged.
    pub fn cancel_and_close_vm(&self, handle: u64) -> Result<(), u32> {
        let vm = self.vm(handle)?;
        let mut host = match vm.host.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return Err(contract::MC_HOST_BUSY),
        };
        {
            let mut observed = vm.observed.lock().map_err(|_| contract::MC_HOST_INTERNAL)?;
            observed.closing = true;
        }
        host.take();
        if let Some(relay) = &vm.relay {
            relay.cancel_all();
        }
        for operation in vm.live_operations()? {
            operation.cancel_after_store_drop()?;
        }
        Ok(())
    }
}
