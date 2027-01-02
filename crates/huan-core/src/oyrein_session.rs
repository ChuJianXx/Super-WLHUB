//! The single owner of the Oyrein PONG ZERO configuration interface.
//!
//! Both the pinned browser page and the background/automatic profile paths
//! acquire this manager. There is never a second device handle or a second
//! write path. A manual selection observed from the original page updates the
//! same active slot and manual epoch consumed by the auto controller.

use crate::oyrein::{
    list_interfaces, open_interface, read_active_profile_for, read_product_version_for,
    read_profile_count_for, read_profile_reply, switch_active_profile_acked_for, wait_ms,
    OyreinEndpoint, OyreinError, OyreinInterface, OyreinReport, OyreinTransport, ProfileReply,
    OYREIN_REPORT_LEN,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

const AUTO_QUIET_MS: u64 = 300;
const BRIDGE_RECEIVE_BUDGET_MS: u64 = 140;
/// The pinned page owns a 10 s exchange deadline for a profile write. Keep
/// background switching from interleaving with that write until the page has
/// either seen its acknowledgement or certainly timed out.
const BRIDGE_WRITE_GRACE: Duration = Duration::from_secs(11);
/// Real SUPER 0.4.11 receiver: after an accepted SET echo, the first `0x85`
/// readbacks can answer `0xA4` (not linked) for roughly half a second while
/// the selected profile settles. During this bounded window, hide that
/// transitional reply from the page's pending readback and keep polling;
/// re-send the read once the window has aged. Never re-sends the SET.
const BRIDGE_SWITCH_SETTLE: Duration = Duration::from_millis(1200);
const BRIDGE_SETTLE_RESEND_AFTER: Duration = Duration::from_millis(350);

struct TransportIo<'a>(&'a mut dyn OyreinTransport);
impl crate::oyrein::FeatureIo for TransportIo<'_> {
    fn send_report(&mut self, frame: &OyreinReport) -> Result<(), OyreinError> {
        self.0.send_raw(frame)
    }
    fn read_report(&mut self) -> Result<OyreinReport, OyreinError> {
        self.0.receive_raw()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OyreinAvailability {
    Absent,
    Unreachable,
    Online,
}

#[derive(Clone, Debug)]
pub struct OyreinSnapshot {
    pub availability: OyreinAvailability,
    pub interface: Option<OyreinInterface>,
    pub active_profile: Option<u8>,
    /// Device-reported onboard capacity (command 0x86, payload 1..3). The
    /// typed write path keeps its own 1..3 enforcement. The footer's
    /// "01 / 05" in SUPER mode counts navigation pages, not onboard slots;
    /// the real SUPER receiver still reports 3 profiles on command 0x86.
    pub profile_count: Option<u8>,
    pub firmware: Option<String>,
    pub error: Option<String>,
    pub revision: u64,
    pub presence_revision: u64,
    pub manual_epoch: u64,
    pub manual_slot: Option<u8>,
}

#[derive(Clone, Debug)]
struct ManagerMeta {
    availability: OyreinAvailability,
    interface: Option<OyreinInterface>,
    active_profile: Option<u8>,
    profile_count: Option<u8>,
    firmware: Option<String>,
    error: Option<String>,
    revision: u64,
    presence_revision: u64,
    manual_epoch: u64,
    manual_slot: Option<u8>,
    consecutive_failures: u8,
    /// When set, the last firmware read was unavailable / invalid for this
    /// interface; do not hammer the device on every 900 ms presence poll.
    firmware_unavailable_for: Option<String>,
    /// A typed or page switch was acknowledged but the receiver may still
    /// answer `0x85` readbacks with transitional `0xA4` for a short window.
    /// Background reads return the acknowledged slot until this expires.
    recent_switch_until: Option<Instant>,
}

impl Default for ManagerMeta {
    fn default() -> Self {
        Self {
            availability: OyreinAvailability::Absent,
            interface: None,
            active_profile: None,
            profile_count: None,
            firmware: None,
            error: None,
            revision: 0,
            presence_revision: 0,
            manual_epoch: 0,
            manual_slot: None,
            consecutive_failures: 0,
            firmware_unavailable_for: None,
            recent_switch_until: None,
        }
    }
}

impl ManagerMeta {
    fn snapshot(&self) -> OyreinSnapshot {
        OyreinSnapshot {
            availability: self.availability,
            interface: self.interface.clone(),
            active_profile: self.active_profile,
            profile_count: self.profile_count,
            firmware: self.firmware.clone(),
            error: self.error.clone(),
            revision: self.revision,
            presence_revision: self.presence_revision,
            manual_epoch: self.manual_epoch,
            manual_slot: self.manual_slot,
        }
    }

    fn note_presence(
        &mut self,
        availability: OyreinAvailability,
        interface: Option<OyreinInterface>,
    ) {
        if self.availability != availability || self.interface != interface {
            self.availability = availability;
            self.interface = interface;
            self.revision = self.revision.wrapping_add(1);
            self.presence_revision = self.presence_revision.wrapping_add(1);
        }
    }
}

struct BridgeLease {
    token: u64,
    cancel: Arc<AtomicBool>,
    last_activity: Instant,
    in_flight: u32,
    pending_read: Option<OyreinReport>,
    pending_switch: Option<(OyreinEndpoint, u8, Instant)>,
    switch_settle_until: Option<Instant>,
    settle_resend_at: Option<Instant>,
}

/// Whether the cached metadata still lacks a device-reported profile count.
/// Reading it again after a reconnect keeps the projection honest without an
/// extra transfer on every poll.
fn meta_profile_count_missing(meta: &Mutex<ManagerMeta>) -> bool {
    meta.lock()
        .unwrap_or_else(|err| err.into_inner())
        .profile_count
        .is_none()
}

#[derive(Default)]
struct BridgeLeases {
    next_token: u64,
    lease: Option<BridgeLease>,
}

type ListFn = Arc<dyn Fn() -> Result<Vec<OyreinInterface>, OyreinError> + Send + Sync>;
type OpenFn = Arc<dyn Fn(&str) -> Result<Box<dyn OyreinTransport>, OyreinError> + Send + Sync>;

pub struct OyreinManager {
    list: ListFn,
    open: OpenFn,
    gate: Mutex<Option<Box<dyn OyreinTransport>>>,
    leases: Mutex<BridgeLeases>,
    meta: Mutex<ManagerMeta>,
    /// True while the original page is visible (parent sends active:true /
    /// false on navigation); background probe yields the HID lane so it
    /// cannot read and discard the page's pending acknowledgement.
    page_active: AtomicBool,
    /// Whether the native window is visible and page_active was requested by
    /// the React shell. Effective gating is the conjunction of both.
    window_visible: AtomicBool,
}

impl OyreinManager {
    pub fn production() -> Self {
        Self::with_transport(
            Arc::new(list_interfaces),
            Arc::new(|id: &str| {
                open_interface(id).map(|handle| Box::new(handle) as Box<dyn OyreinTransport>)
            }),
        )
    }

    pub fn with_transport(list: ListFn, open: OpenFn) -> Self {
        Self {
            list,
            open,
            gate: Mutex::new(None),
            leases: Mutex::new(BridgeLeases::default()),
            meta: Mutex::new(ManagerMeta::default()),
            page_active: AtomicBool::new(false),
            window_visible: AtomicBool::new(true),
        }
    }

    /// Tell the manager whether the embedded original page currently owns
    /// the exchange lane. While active, background probe() returns the cached
    /// snapshot without touching HID, and typed auto/manual actions report
    /// Busy instead of interleaving with the page's own exchange.
    ///
    /// Yielding the lane is not the end of the page's bridge session. The
    /// parent keeps the iframe mounted (hidden) across Hub view switches,
    /// window minimize and tray hide; the original page keeps its opened
    /// device and token and re-probes with it when it becomes foreground
    /// again. The bridge lease therefore stays alive here. Background work
    /// still takes the lane once the lease is quiet (lock_for_auto /
    /// lock_for_manual), and the token stays valid on return. Only an
    /// explicit bridge_close, a page-instance reset (iframe remount/unmount)
    /// or demo isolation drops the lease.
    pub fn set_page_active(&self, active: bool) {
        self.page_active.store(active, Ordering::SeqCst);
    }

    pub fn is_page_active(&self) -> bool {
        self.effective_page_active()
    }

    fn effective_page_active(&self) -> bool {
        self.page_active.load(Ordering::SeqCst) && self.window_visible.load(Ordering::SeqCst)
    }

    /// Set native window visibility. Returns true only when the value changed.
    /// Hiding withdraws the page's lane ownership but keeps the live bridge
    /// token: the WebView keeps the iframe and its opened device, so the
    /// original page must be able to resume after the window is restored.
    /// Background probes take over through the quiet-lease guard.
    pub fn set_window_visible(&self, visible: bool) -> bool {
        let was_visible = self.window_visible.swap(visible, Ordering::SeqCst);
        was_visible != visible
    }

    pub fn is_window_visible(&self) -> bool {
        self.window_visible.load(Ordering::SeqCst)
    }

    pub fn snapshot(&self) -> OyreinSnapshot {
        self.meta
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .snapshot()
    }

    pub fn interfaces(&self) -> Result<Vec<OyreinInterface>, OyreinError> {
        (self.list)()
    }

    /// Drop every authority of an open page session, e.g. when entering the
    /// offline demo mode. A late native operation sees cancellation instead of
    /// touching a real mouse for the virtual demo.
    pub fn disconnect_bridge(&self) {
        let mut leases = self.leases.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(lease) = leases.lease.take() {
            lease.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// Forget all transport observations when entering the isolated demo mode.
    /// The next real probe opens a fresh handle and rebuilds identity.
    pub fn reset_for_demo(&self) {
        self.disconnect_bridge();
        {
            let mut gate = self.gate.lock().unwrap_or_else(|err| err.into_inner());
            *gate = None;
        }
        let mut meta = self.meta.lock().unwrap_or_else(|err| err.into_inner());
        let old_presence = meta.presence_revision;
        *meta = ManagerMeta {
            presence_revision: old_presence.wrapping_add(1),
            revision: old_presence.wrapping_add(1),
            ..ManagerMeta::default()
        };
    }

    fn lock_for_auto(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, Option<Box<dyn OyreinTransport>>>, OyreinError> {
        let guard = self.gate.try_lock().map_err(|_| OyreinError::Busy)?;
        let leases = self.leases.lock().unwrap_or_else(|err| err.into_inner());
        if self.effective_page_active() {
            return Err(OyreinError::Busy);
        }
        if let Some(lease) = &leases.lease {
            if lease.in_flight > 0
                || lease.last_activity.elapsed() < Duration::from_millis(AUTO_QUIET_MS)
            {
                return Err(OyreinError::Busy);
            }
            if lease
                .pending_switch
                .is_some_and(|(_, _, at)| at.elapsed() < BRIDGE_WRITE_GRACE)
            {
                return Err(OyreinError::Busy);
            }
        }
        Ok(guard)
    }

    fn lock_for_manual(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, Option<Box<dyn OyreinTransport>>>, OyreinError> {
        // A hub button may wait briefly behind an automatic probe on the same
        // owned handle. It must still refuse to interleave with an open page.
        let guard = self.gate.lock().unwrap_or_else(|err| err.into_inner());
        let leases = self.leases.lock().unwrap_or_else(|err| err.into_inner());
        if self.effective_page_active() {
            return Err(OyreinError::Busy);
        }
        if let Some(lease) = &leases.lease {
            if lease.in_flight > 0
                || lease.last_activity.elapsed() < Duration::from_millis(AUTO_QUIET_MS)
            {
                return Err(OyreinError::Busy);
            }
            if lease
                .pending_switch
                .is_some_and(|(_, _, at)| at.elapsed() < BRIDGE_WRITE_GRACE)
            {
                return Err(OyreinError::Busy);
            }
        }
        drop(leases);
        Ok(guard)
    }

    fn ensure_transport(
        &self,
        gate: &mut Option<Box<dyn OyreinTransport>>,
        requested: Option<&OyreinInterface>,
    ) -> Result<Option<OyreinInterface>, OyreinError> {
        if let Some(wanted) = requested {
            if gate
                .as_ref()
                .is_some_and(|handle| handle.interface().id == wanted.id)
            {
                return Ok(Some(wanted.clone()));
            }
            *gate = None;
            let handle = (self.open)(&wanted.id)?;
            let current = handle.interface().clone();
            *gate = Some(handle);
            return Ok(Some(current));
        }
        let mut available = (self.list)()?;
        available.sort_by_key(|item| (item.endpoint != OyreinEndpoint::Mouse, item.id.clone()));
        let Some(preferred) = available.first().cloned() else {
            *gate = None;
            return Ok(None);
        };
        // Keep the existing handle when that interface still exists. Opening a
        // new handle for every status poll can race with the page's session.
        let keep_current = gate.as_ref().is_some_and(|handle| {
            available
                .iter()
                .any(|item| item.id == handle.interface().id)
        });
        if keep_current {
            return Ok(gate.as_ref().map(|handle| handle.interface().clone()));
        }
        *gate = None;
        let handle = (self.open)(&preferred.id)?;
        let current = handle.interface().clone();
        *gate = Some(handle);
        Ok(Some(current))
    }

    fn mark_online(
        &self,
        interface: &OyreinInterface,
        active: u8,
        firmware: Option<String>,
        with_firmware: bool,
        profile_count: Option<u8>,
    ) {
        let mut meta = self.meta.lock().unwrap_or_else(|err| err.into_inner());
        let same_interface = meta
            .interface
            .as_ref()
            .is_some_and(|old| old.id == interface.id);
        if !same_interface {
            meta.firmware = None;
            meta.profile_count = None;
        }
        if with_firmware {
            if let Some(version) = firmware {
                meta.firmware = Some(version);
            }
        }
        if let Some(count) = profile_count {
            if meta.profile_count != Some(count) {
                meta.profile_count = Some(count);
                meta.revision = meta.revision.wrapping_add(1);
            }
        }
        meta.note_presence(OyreinAvailability::Online, Some(interface.clone()));
        if meta.active_profile != Some(active) {
            meta.active_profile = Some(active);
            meta.revision = meta.revision.wrapping_add(1);
        }
        meta.error = None;
        meta.consecutive_failures = 0;
    }

    fn mark_unavailable(&self, error: String, observed: Option<OyreinInterface>) {
        let mut meta = self.meta.lock().unwrap_or_else(|err| err.into_inner());
        // Nothing was enumerated for this attempt and no identity is known:
        // do not invent a device card for hardware that was never seen.
        if observed.is_none() && meta.interface.is_none() {
            meta.error = None;
            return;
        }
        meta.consecutive_failures = meta.consecutive_failures.saturating_add(1);
        // A single lost report while already online is not enough to flash the
        // device offline. Two consecutive failed probes are authoritative.
        if meta.availability == OyreinAvailability::Online && meta.consecutive_failures < 2 {
            return;
        }
        // Keep the identity of the interface that was actually enumerated for
        // this failed exchange. A transport failure that could not enumerate
        // anything keeps only a previously known identity.
        let known = observed.or_else(|| meta.interface.clone());
        if known.as_ref().is_some_and(|interface| {
            meta.interface
                .as_ref()
                .is_none_or(|old| old.id != interface.id)
        }) {
            meta.firmware = None;
            meta.profile_count = None;
            meta.firmware_unavailable_for = None;
        }
        meta.note_presence(OyreinAvailability::Unreachable, known);
        meta.error = Some(error);
        meta.active_profile = None;
        meta.recent_switch_until = None;
    }

    fn mark_absent(&self) {
        let mut meta = self.meta.lock().unwrap_or_else(|err| err.into_inner());
        meta.active_profile = None;
        meta.recent_switch_until = None;
        meta.profile_count = None;
        meta.firmware = None;
        meta.firmware_unavailable_for = None;
        meta.error = None;
        meta.consecutive_failures = 0;
        meta.note_presence(OyreinAvailability::Absent, None);
    }

    /// Probe the one logical device. If the original page is in the middle of
    /// a native exchange, return the unchanged snapshot and do not open or
    /// send anything. HID is touched by background code only here and on an
    /// automatic/manual action.
    pub fn probe(&self, with_firmware: bool) -> OyreinSnapshot {
        if self.effective_page_active() {
            // The page polls its own replies across a 10 s window and can
            // leave gaps longer than AUTO_QUIET_MS between a write and its
            // read. Any unsolicited probe in that gap consumes the page's
            // reply and shows a false read failure. Presence is re-checked
            // as soon as the parent tells us the page is no longer visible.
            return self.snapshot();
        }
        let mut gate = match self.lock_for_auto() {
            Ok(gate) => gate,
            Err(_) => return self.snapshot(),
        };
        if self
            .meta
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .recent_switch_until
            .is_some_and(|until| Instant::now() < until)
        {
            return self.snapshot();
        }
        let interface = match self.ensure_transport(&mut gate, None) {
            Ok(Some(interface)) => interface,
            Ok(None) => {
                self.mark_absent();
                return self.snapshot();
            }
            Err(OyreinError::Transport(error)) => {
                *gate = None;
                self.mark_unavailable(error, None);
                return self.snapshot();
            }
            Err(error) => {
                *gate = None;
                self.mark_unavailable(error.to_string(), None);
                return self.snapshot();
            }
        };
        let endpoint = interface.endpoint;
        let needs_firmware = with_firmware || {
            let meta = self.meta.lock().unwrap_or_else(|err| err.into_inner());
            let different_interface = meta
                .interface
                .as_ref()
                .map(|old| old.id != interface.id)
                .unwrap_or(true);
            different_interface
                || (meta.firmware.is_none()
                    && meta.firmware_unavailable_for.as_deref() != Some(interface.id.as_str()))
        };
        let needs_profile_count = meta_profile_count_missing(&self.meta);
        let outcome = {
            let Some(handle) = gate.as_mut() else {
                return self.snapshot();
            };
            let mut io = TransportIo(handle.as_mut());
            match read_active_profile_for(&mut io, endpoint, wait_ms) {
                Ok(active) => {
                    let firmware = if needs_firmware {
                        match read_product_version_for(&mut io, endpoint, wait_ms) {
                            Ok(version) => Ok(Some(version)),
                            Err(OyreinError::Unsupported) | Err(OyreinError::Invalid(_)) => {
                                Ok(None)
                            }
                            Err(error) => Err(error),
                        }
                    } else {
                        Ok(None)
                    };
                    let count = if needs_profile_count {
                        match read_profile_count_for(&mut io, endpoint, wait_ms) {
                            Ok(count) => Ok(Some(count)),
                            Err(OyreinError::Unsupported) | Err(OyreinError::Invalid(_)) => {
                                Ok(None)
                            }
                            Err(error) => Err(error),
                        }
                    } else {
                        Ok(None)
                    };
                    firmware.and_then(|version| match count {
                        Ok(count) => Ok((active, version, count)),
                        Err(error) => Err(error),
                    })
                }
                Err(error) => Err(error),
            }
        };
        match outcome {
            Ok((active, firmware, count)) => {
                {
                    let mut meta = self.meta.lock().unwrap_or_else(|err| err.into_inner());
                    // Record that the version read failed on this interface
                    // (unsupported/invalid) until it changes or the user
                    // explicitly refreshes; avoids a wasted probe every poll.
                    meta.firmware_unavailable_for = if firmware.is_none() && needs_firmware {
                        Some(interface.id.clone())
                    } else {
                        None
                    };
                }
                self.mark_online(&interface, active, firmware, needs_firmware, count)
            }
            Err(error) => {
                if matches!(error, OyreinError::Transport(_) | OyreinError::NotLinked) {
                    *gate = None;
                }
                self.mark_unavailable(error.to_string(), Some(interface));
            }
        }
        self.snapshot()
    }

    /// Drop a cached handle after a terminal transport failure before an
    /// explicit retry. It does not change the observed presence identity.
    pub fn forget_transport_after_failure(&self) {
        let mut gate = self.gate.lock().unwrap_or_else(|err| err.into_inner());
        *gate = None;
    }

    /// Authoritative typed read for auto and manual hub actions. Unlike
    /// `probe`, Busy is returned to the caller so a candidate evaluation can
    /// be retried without consuming either side's HID transaction.
    pub fn read_active(&self) -> Result<OyreinSnapshot, OyreinError> {
        let mut gate = self.lock_for_auto()?;
        if self
            .meta
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .recent_switch_until
            .is_some_and(|until| Instant::now() < until)
        {
            return Ok(self.snapshot());
        }
        let interface = self
            .ensure_transport(&mut gate, None)?
            .ok_or_else(|| OyreinError::Transport("未检测到由刃配置接口".into()))?;
        let endpoint = interface.endpoint;
        let active = {
            let handle = gate.as_mut().ok_or(OyreinError::Busy)?;
            read_active_profile_for(&mut TransportIo(handle.as_mut()), endpoint, wait_ms)
        };
        match active {
            Ok(active) => {
                self.mark_online(&interface, active, None, false, None);
                Ok(self.snapshot())
            }
            Err(error) => {
                if matches!(error, OyreinError::Transport(_)) {
                    *gate = None;
                }
                Err(error)
            }
        }
    }

    /// Typed switch for the hub's auto/manual controls. Submit one SET and
    /// return on the correlated acknowledgement. Subsequent background
    /// probes verify the slot after the receiver's short settling window;
    /// this endpoint never blocks the automatic loop on a transitional 0xA4.
    pub fn switch_active(&self, slot: u8, manual: bool) -> Result<OyreinSnapshot, OyreinError> {
        let mut gate = if manual {
            self.lock_for_manual()?
        } else {
            self.lock_for_auto()?
        };
        let interface = self
            .ensure_transport(&mut gate, None)?
            .ok_or_else(|| OyreinError::Transport("未检测到由刃配置接口".into()))?;
        let endpoint = interface.endpoint;
        let result = {
            let handle = gate.as_mut().ok_or(OyreinError::Busy)?;
            switch_active_profile_acked_for(
                &mut TransportIo(handle.as_mut()),
                endpoint,
                slot,
                wait_ms,
            )
        };
        match result {
            Ok(active) => {
                self.mark_online(&interface, active, None, false, None);
                {
                    let mut meta = self.meta.lock().unwrap_or_else(|err| err.into_inner());
                    meta.recent_switch_until = Some(Instant::now() + BRIDGE_SWITCH_SETTLE);
                }
                if manual {
                    let mut meta = self.meta.lock().unwrap_or_else(|err| err.into_inner());
                    meta.manual_epoch = meta.manual_epoch.wrapping_add(1);
                    meta.manual_slot = Some(active);
                    meta.revision = meta.revision.wrapping_add(1);
                }
                Ok(self.snapshot())
            }
            Err(error) => {
                if matches!(error, OyreinError::Transport(_)) {
                    *gate = None;
                }
                if matches!(error, OyreinError::Unconfirmed(_)) {
                    let mut meta = self.meta.lock().unwrap_or_else(|err| err.into_inner());
                    meta.error = Some(error.to_string());
                    meta.revision = meta.revision.wrapping_add(1);
                    if manual {
                        // Even an unconfirmed manual attempt is a takeover: it
                        // may have changed the mouse. Auto must not resend it
                        // in the same foreground application; the next fresh
                        // read establishes the actual slot.
                        meta.manual_epoch = meta.manual_epoch.wrapping_add(1);
                        meta.manual_slot = None;
                    }
                }
                Err(error)
            }
        }
    }

    pub fn bridge_open(&self, id: &str) -> Result<u64, OyreinError> {
        let interface = (self.list)()?
            .into_iter()
            .find(|item| item.id == id)
            .ok_or_else(|| OyreinError::Transport("由刃配置接口已不存在或身份不匹配".into()))?;
        let (token, cancel) = {
            let mut leases = self.leases.lock().unwrap_or_else(|err| err.into_inner());
            if leases.lease.is_some() {
                return Err(OyreinError::Busy);
            }
            leases.next_token = leases.next_token.wrapping_add(1);
            let token = leases.next_token;
            let cancel = Arc::new(AtomicBool::new(false));
            leases.lease = Some(BridgeLease {
                token,
                cancel: Arc::clone(&cancel),
                last_activity: Instant::now(),
                in_flight: 1,
                pending_read: None,
                pending_switch: None,
                switch_settle_until: None,
                settle_resend_at: None,
            });
            (token, cancel)
        };
        let mut gate = self.gate.lock().unwrap_or_else(|err| err.into_inner());
        let outcome = if cancel.load(Ordering::SeqCst) {
            Err(OyreinError::Transport("由刃连接在打开前已关闭".into()))
        } else {
            self.ensure_transport(&mut gate, Some(&interface))
                .map(|_| ())
        };
        let mut leases = self.leases.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(lease) = leases.lease.as_mut().filter(|lease| lease.token == token) {
            lease.in_flight = lease.in_flight.saturating_sub(1);
            lease.last_activity = Instant::now();
        }
        match outcome {
            Ok(()) => {
                if cancel.load(Ordering::SeqCst) {
                    if leases
                        .lease
                        .as_ref()
                        .is_some_and(|lease| lease.token == token)
                    {
                        leases.lease = None;
                    }
                    return Err(OyreinError::Transport("由刃连接在打开时已关闭".into()));
                }
                Ok(token)
            }
            Err(error) => {
                if leases
                    .lease
                    .as_ref()
                    .is_some_and(|lease| lease.token == token)
                {
                    leases.lease = None;
                }
                Err(error)
            }
        }
    }

    pub fn bridge_close(&self, token: u64) {
        let mut leases = self.leases.lock().unwrap_or_else(|err| err.into_inner());
        if leases
            .lease
            .as_ref()
            .is_some_and(|lease| lease.token == token)
        {
            if let Some(lease) = leases.lease.take() {
                lease.cancel.store(true, Ordering::SeqCst);
            }
        }
    }

    fn start_bridge_call(
        &self,
        token: u64,
    ) -> Result<(Arc<AtomicBool>, BridgeCallGuard<'_>), OyreinError> {
        let mut leases = self.leases.lock().unwrap_or_else(|err| err.into_inner());
        let lease = leases
            .lease
            .as_mut()
            .filter(|lease| lease.token == token)
            .ok_or_else(|| OyreinError::Transport("由刃会话已关闭".into()))?;
        lease.last_activity = Instant::now();
        lease.in_flight = lease.in_flight.saturating_add(1);
        let cancel = Arc::clone(&lease.cancel);
        Ok((
            cancel,
            BridgeCallGuard {
                manager: self,
                token,
                done: false,
            },
        ))
    }

    fn end_bridge_call(&self, token: u64) {
        let mut leases = self.leases.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(lease) = leases.lease.as_mut().filter(|lease| lease.token == token) {
            lease.in_flight = lease.in_flight.saturating_sub(1);
            lease.last_activity = Instant::now();
        }
    }

    pub fn bridge_send(&self, token: u64, report: &[u8]) -> Result<(), OyreinError> {
        if report.len() != OYREIN_REPORT_LEN {
            return Err(OyreinError::Invalid("由刃桥仅接受 64 字节特征报告"));
        }
        let mut frame = [0u8; OYREIN_REPORT_LEN];
        frame.copy_from_slice(report);
        if frame[2] > 2 || frame[3] > 58 {
            return Err(OyreinError::Invalid("由刃报告头无效"));
        }
        let (cancel, mut guard) = self.start_bridge_call(token)?;
        let mut gate = self.gate.lock().unwrap_or_else(|err| err.into_inner());
        if cancel.load(Ordering::SeqCst) {
            return Err(OyreinError::Transport("由刃会话已关闭".into()));
        }
        let endpoint = gate
            .as_ref()
            .map(|handle| handle.interface().endpoint)
            .ok_or_else(|| OyreinError::Transport("由刃接口未打开".into()))?;
        let result = gate.as_mut().ok_or(OyreinError::Busy)?.send_raw(&frame);
        match result {
            Ok(()) => {
                let mut leases = self.leases.lock().unwrap_or_else(|err| err.into_inner());
                if let Some(lease) = leases.lease.as_mut().filter(|lease| lease.token == token) {
                    if frame[4] == 0 && frame[5] == 0x85 && frame[2] == endpoint.target() {
                        lease.pending_read = Some(frame);
                    } else if frame[4] != 0 || frame[5] != 0x05 {
                        lease.pending_read = None;
                    }
                    if frame[2] == endpoint.target()
                        && frame[4] == 0
                        && frame[5] == 0x05
                        && (1..=3).contains(&frame[6])
                    {
                        lease.pending_switch = Some((endpoint, frame[6], Instant::now()));
                        lease.pending_read = None;
                        lease.switch_settle_until = None;
                        lease.settle_resend_at = None;
                    }
                }
                drop(leases);
                guard.finish();
                Ok(())
            }
            Err(error) => {
                if matches!(error, OyreinError::Transport(_)) {
                    *gate = None;
                }
                Err(error)
            }
        }
    }

    /// Return one complete 64-byte Feature report to the original page. The
    /// kernel transfer is bounded at 120 ms; this function polls within an
    /// overall 1.8 s window and cancels promptly on close. If no report is
    /// present it returns an all-zero pending frame so the pinned frontend's
    /// own stale/timeout transaction semantics decide what happens next.
    pub fn bridge_receive(&self, token: u64) -> Result<OyreinReport, OyreinError> {
        self.bridge_receive_for(token, Duration::from_millis(BRIDGE_RECEIVE_BUDGET_MS))
    }

    fn bridge_receive_for(
        &self,
        token: u64,
        budget: Duration,
    ) -> Result<OyreinReport, OyreinError> {
        let (cancel, mut guard) = self.start_bridge_call(token)?;
        let mut gate = self.gate.lock().unwrap_or_else(|err| err.into_inner());
        let deadline = Instant::now() + budget;
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err(OyreinError::Transport("由刃会话已关闭".into()));
            }
            let Some(handle) = gate.as_mut() else {
                return Err(OyreinError::Transport("由刃接口已关闭".into()));
            };
            let endpoint = handle.interface().endpoint;
            match handle.receive_raw() {
                Ok(reply) => {
                    let (shield, resend) = {
                        let mut leases =
                            self.leases.lock().unwrap_or_else(|err| err.into_inner());
                        if let Some(lease) = leases.lease.as_mut().filter(|lease| lease.token == token)
                        {
                            let now = Instant::now();
                            let settling = lease.pending_read.is_some()
                                && lease
                                    .switch_settle_until
                                    .is_some_and(|until| now < until);
                            if settling && reply[0] == 0xA4 && reply[2] == endpoint.target() {
                                let resend = if lease.settle_resend_at.is_some_and(|at| now >= at) {
                                    lease.settle_resend_at = Some(now + BRIDGE_SETTLE_RESEND_AFTER);
                                    lease.pending_read
                                } else {
                                    None
                                };
                                (true, resend)
                            } else {
                                (false, None)
                            }
                        } else {
                            (false, None)
                        }
                    };
                    if shield {
                        if let (Some(request), Some(handle)) = (resend, gate.as_mut()) {
                            let _ = handle.send_raw(&request);
                        }
                        if Instant::now() >= deadline {
                            guard.finish();
                            return Ok([0u8; OYREIN_REPORT_LEN]);
                        }
                        sleep(Duration::from_millis(15));
                        continue;
                    }
                    self.observe_bridge_reply(token, endpoint, &reply);
                    guard.finish();
                    return Ok(reply);
                }
                Err(OyreinError::Timeout(_)) => {
                    if Instant::now() >= deadline {
                        guard.finish();
                        return Ok([0u8; OYREIN_REPORT_LEN]);
                    }
                    sleep(Duration::from_millis(15));
                }
                Err(error) => {
                    *gate = None;
                    return Err(error);
                }
            }
        }
    }

    fn observe_bridge_reply(&self, token: u64, endpoint: OyreinEndpoint, reply: &OyreinReport) {
        let mut slot = None;
        let mut manual = false;
        {
            let mut leases = self.leases.lock().unwrap_or_else(|err| err.into_inner());
            let Some(lease) = leases.lease.as_mut().filter(|lease| lease.token == token) else {
                return;
            };
            lease.last_activity = Instant::now();
            // A profile selection is acknowledged either by the direct echo of
            // the SET (A1, same target, group 0, command 0x05, 1-byte slot) or
            // by the special 0x85 readback ack through the same slot. This
            // mirrors the pinned site's `Ql` special write ack; hardware was
            // observed using the direct 0x05 echo, which the previous 0x85-only
            // check treated as a timeout after the profile had already changed.
            if let Some((intended_endpoint, intended_slot, _)) = lease.pending_switch {
                let accepted = endpoint == intended_endpoint
                    && reply[0] == 0xA1
                    && reply[2] == intended_endpoint.target()
                    && reply[3] == 1
                    && reply[4] == 0
                    && reply[6] == intended_slot
                    && (reply[5] == 0x05 || reply[5] == 0x85);
                if accepted {
                    slot = Some(intended_slot);
                    manual = true;
                    lease.pending_switch = None;
                    let now = Instant::now();
                    lease.switch_settle_until = Some(now + BRIDGE_SWITCH_SETTLE);
                    lease.settle_resend_at = Some(now + BRIDGE_SETTLE_RESEND_AFTER);
                } else if matches!(reply[0], 0xA2 | 0xA3 | 0xA4)
                    && reply[2] == intended_endpoint.target()
                {
                    lease.pending_switch = None;
                }
            }
            if slot.is_none() {
                if let Some(request) = lease.pending_read {
                    if request[2] == endpoint.target() {
                        if let Ok(ProfileReply::Active(active)) =
                            read_profile_reply(&request, reply)
                        {
                            slot = Some(active);
                            lease.pending_read = None;
                        }
                    }
                }
            }
        }
        if let Some(slot) = slot {
            self.update_bridge_active(&endpoint, slot, manual);
        }
    }

    fn update_bridge_active(&self, endpoint: &OyreinEndpoint, slot: u8, manual: bool) {
        let mut meta = self.meta.lock().unwrap_or_else(|err| err.into_inner());
        let mut changed = false;
        if meta.active_profile != Some(slot) {
            meta.active_profile = Some(slot);
            changed = true;
        }
        if let Some(interface) = meta.interface.clone() {
            if interface.endpoint == *endpoint {
                meta.error = None;
                meta.consecutive_failures = 0;
                meta.availability = OyreinAvailability::Online;
            }
        }
        if manual {
            meta.manual_epoch = meta.manual_epoch.wrapping_add(1);
            meta.manual_slot = Some(slot);
            meta.recent_switch_until = Some(Instant::now() + BRIDGE_SWITCH_SETTLE);
            changed = true;
        }
        if changed {
            meta.revision = meta.revision.wrapping_add(1);
        }
    }
}

struct BridgeCallGuard<'a> {
    manager: &'a OyreinManager,
    token: u64,
    done: bool,
}

impl BridgeCallGuard<'_> {
    fn finish(&mut self) {
        if !self.done {
            self.manager.end_bridge_call(self.token);
            self.done = true;
        }
    }
}

impl Drop for BridgeCallGuard<'_> {
    fn drop(&mut self) {
        self.finish();
    }
}

pub fn oyrein_model_capabilities() -> crate::catalog::ModelCapabilities {
    crate::catalog::ModelCapabilities {
        profile_count: crate::oyrein::OYREIN_PROFILE_COUNT,
        dpi_min: 50,
        dpi_max: 30_000,
        dpi_step: 50,
        dpi_stages: 6,
        // The pinned frontend's accepted lift-off presets.
        lod_values: vec![
            0.7, 0.8, 0.9, 1.0, 1.1, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 2.0,
        ],
        // Reported by the original page; the bridge itself is value-agnostic.
        polling_rates_wired: vec![125, 250, 500, 1000, 2000, 4000, 8000],
        polling_rates_wireless: vec![125, 250, 500, 1000, 2000, 4000, 8000],
        light_device_id: 0,
        light_effects: Vec::new(),
        key_sequence_wired: Vec::new(),
        key_sequence_receiver: Vec::new(),
        receiver_key_device_id: 0,
        profile_names: false,
        dpi_stage_colors: false,
        dpi_indicator: false,
        button_remap: false,
        receiver_state: false,
    }
}

/// Provider data only: no I/O occurs here. Complex manual configuration is
/// always projected by the pinned frontend; the hub only needs the logical
/// device identity and the three active-profile slots for rule evaluation.
pub fn oyrein_device_info(snapshot: &OyreinSnapshot) -> crate::models::DeviceInfo {
    let interface = snapshot.interface.as_ref();
    let endpoint = interface
        .map(|item| item.endpoint)
        .unwrap_or(OyreinEndpoint::Receiver);
    crate::models::DeviceInfo {
        id: crate::oyrein::OYREIN_DEVICE_ID.into(),
        model_key: crate::oyrein::OYREIN_MODEL_KEY.into(),
        model_name: "由刃 PONG ZERO".into(),
        model_name_en: "Oyrein PONG ZERO".into(),
        display_name: "由刃 PONG ZERO".into(),
        demo: false,
        support_level: "provider".into(),
        ui_folder: "oyrein".into(),
        capabilities: oyrein_model_capabilities(),
        connected: snapshot.availability == OyreinAvailability::Online,
        sleeping: false,
        connection_label: endpoint.label().into(),
        firmware: snapshot.firmware.clone().unwrap_or_else(|| "—".into()),
        battery_percent: None,
        charging: false,
        active_profile: snapshot.active_profile.unwrap_or(1).clamp(1, 3),
        profile_count: snapshot
            .profile_count
            .unwrap_or(crate::oyrein::OYREIN_PROFILE_COUNT),
        fallback: crate::models::TargetSpec::Keep,
        default_target: crate::models::TargetSpec::Keep,
        error: snapshot.error.clone(),
        active_local_profile_id: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oyrein::{OYREIN_MOUSE_PID, OYREIN_RECEIVER_PID};
    use std::collections::VecDeque;

    struct FakeDevice {
        interface: OyreinInterface,
        active: u8,
        profile_count: u8,
        writes: Arc<Mutex<Vec<[u8; 64]>>>,
        opens: Arc<Mutex<usize>>,
        reply: VecDeque<Result<OyreinReport, OyreinError>>,
        unlinked: bool,
        /// When set, the device accepts reports but never answers: every
        /// bounded read expires, like a real interface that stays silent.
        silent: Option<Arc<Mutex<bool>>>,
    }

    impl OyreinTransport for FakeDevice {
        fn send_raw(&mut self, report: &[u8]) -> Result<(), OyreinError> {
            let mut frame = [0; 64];
            frame.copy_from_slice(report);
            self.writes.lock().unwrap().push(frame);
            if self
                .silent
                .as_ref()
                .is_some_and(|flag| *flag.lock().unwrap())
            {
                return Ok(());
            }
            let target = self.interface.endpoint.target();
            if frame[2] == target && frame[4] == 0 && frame[5] == 0x05 {
                self.active = frame[6];
                self.reply.push_back(Ok(ack(target, 0x85, self.active)));
            } else if frame[4] == 0 && frame[5] == 0x85 {
                self.reply.push_back(Ok(ack(frame[2], 0x85, self.active)));
            } else if frame[4] == 0 && frame[5] == 0x81 {
                let pid = self.interface.product_id;
                // The local endpoint's own production version is on target
                // 0. Its identity bytes are its own PID (mouse 0085, receiver
                // 0086); the receiver answer has a seventh runtime status byte.
                let payload =
                    if frame[2] == 0 && self.interface.endpoint == OyreinEndpoint::Receiver {
                        vec![0, 0, 4, 11, (pid >> 8) as u8, pid as u8, 1]
                    } else if frame[2] == 0 {
                        vec![0, 0, 4, 11, (pid >> 8) as u8, pid as u8]
                    } else {
                        vec![0, 0, 4, 11, 0x00, 0x85]
                    };
                self.reply
                    .push_back(Ok(status_payload(0xA1, frame[2], 0, frame[5], &payload)));
            } else if frame[4] == 0 && frame[5] == 0x86 {
                self.reply
                    .push_back(Ok(ack(frame[2], 0x86, self.profile_count)));
            }
            Ok(())
        }
        fn receive_raw(&mut self) -> Result<OyreinReport, OyreinError> {
            self.reply
                .pop_front()
                .unwrap_or(Err(OyreinError::Timeout("测试悬停")))
        }
        fn interface(&self) -> &OyreinInterface {
            &self.interface
        }
    }

    fn status_payload(
        status: u8,
        target: u8,
        group: u8,
        command: u8,
        payload: &[u8],
    ) -> OyreinReport {
        let mut out = [0; 64];
        out[0] = status;
        out[2] = target;
        out[3] = payload.len() as u8;
        out[4] = group;
        out[5] = command;
        out[6..6 + payload.len()].copy_from_slice(payload);
        out
    }
    fn ack(target: u8, command: u8, slot: u8) -> OyreinReport {
        status_payload(0xA1, target, 0, command, &[slot])
    }

    fn fixture(pid: u16) -> (OyreinManager, Arc<Mutex<Vec<[u8; 64]>>>, Arc<Mutex<usize>>) {
        let iface = OyreinInterface {
            id: format!("373e:{pid:04x}:test"),
            vendor_id: 0x373E,
            product_id: pid,
            endpoint: if pid == OYREIN_MOUSE_PID {
                OyreinEndpoint::Mouse
            } else {
                OyreinEndpoint::Receiver
            },
        };
        let writes = Arc::new(Mutex::new(Vec::new()));
        let opens = Arc::new(Mutex::new(0usize));
        let list_iface = iface.clone();
        let list = Arc::new(move || Ok(vec![list_iface.clone()]));
        let open_writes = Arc::clone(&writes);
        let open_opens = Arc::clone(&opens);
        let open = Arc::new(move |id: &str| {
            *open_opens.lock().unwrap() += 1;
            Ok(Box::new(FakeDevice {
                interface: OyreinInterface {
                    id: id.into(),
                    ..iface.clone()
                },
                active: 2,
                profile_count: 3,
                writes: Arc::clone(&open_writes),
                opens: Arc::clone(&open_opens),
                reply: VecDeque::new(),
                unlinked: false,
                silent: None,
            }) as Box<dyn OyreinTransport>)
        });
        (OyreinManager::with_transport(list, open), writes, opens)
    }

    #[test]
    fn probe_reuses_one_handle_reads_active_and_identifies_receiver_firmware() {
        let (manager, writes, opens) = fixture(OYREIN_RECEIVER_PID);
        let first = manager.probe(true);
        assert_eq!(first.availability, OyreinAvailability::Online);
        assert_eq!(first.active_profile, Some(2));
        assert_eq!(first.profile_count, Some(3));
        assert_eq!(first.firmware.as_deref(), Some("0.0.4.11"));
        assert_eq!(oyrein_device_info(&first).profile_count, 3);
        let mut capacity = first.clone();
        capacity.profile_count = Some(2);
        assert_eq!(oyrein_device_info(&capacity).profile_count, 2);
        let r2 = first.revision;
        assert_eq!(manager.probe(false).revision, r2);
        assert_eq!(*opens.lock().unwrap(), 1);
        assert_eq!(
            writes
                .lock()
                .unwrap()
                .iter()
                .filter(|f| f[5] == 0x85)
                .count(),
            2
        );
        assert_eq!(
            writes
                .lock()
                .unwrap()
                .iter()
                .filter(|f| f[5] == 0x86)
                .count(),
            1,
            "the device-reported profile count is cached instead of re-read on every probe"
        );
        assert_eq!(
            writes
                .lock()
                .unwrap()
                .iter()
                .filter(|f| f[5] == 0x81)
                .count(),
            1,
            "the device-reported firmware is cached instead of re-read on every probe"
        );
    }

    #[test]
    fn page_visible_yields_background_probe_and_blocks_typed_lane_actions() {
        let (manager, writes, _) = fixture(OYREIN_RECEIVER_PID);
        manager.set_page_active(true);
        // Presence poll is skipped without touching HID.
        let skipped = manager.probe(true);
        assert_eq!(writes.lock().unwrap().len(), 0);
        assert_eq!(skipped.availability, OyreinAvailability::Absent);
        // Typed auto/manual access also refuses to interleave with the page lane.
        assert_eq!(manager.read_active().unwrap_err(), OyreinError::Busy);
        assert_eq!(
            manager.switch_active(2, true).unwrap_err(),
            OyreinError::Busy
        );
        assert_eq!(writes.lock().unwrap().len(), 0);
        // Hidden: presence poll resumes immediately.
        manager.set_page_active(false);
        let resumed = manager.probe(true);
        assert_eq!(resumed.availability, OyreinAvailability::Online);
        assert_eq!(resumed.firmware.as_deref(), Some("0.0.4.11"));
        assert!(writes.lock().unwrap().iter().any(|f| f[5] == 0x81));
    }

    #[test]
    fn hidden_native_window_never_lets_page_gate_background_and_releases_stale_lease() {
        let (manager, writes, _) = fixture(OYREIN_RECEIVER_PID);
        // Startup-to-tray/ minimized: React can still mark the page active
        // while the native window is hidden.
        manager.set_window_visible(false);
        manager.set_page_active(true);
        assert!(!manager.is_page_active());
        let probed = manager.probe(true);
        assert_eq!(probed.availability, OyreinAvailability::Online);
        assert!(writes.lock().unwrap().iter().any(|f| f[5] == 0x81));

        // Showing the window with React still on the device view hands the
        // lane to the page; hiding releases it again and permits probing.
        assert!(manager.set_window_visible(true));
        assert!(manager.is_page_active());
        let before_hide = writes.lock().unwrap().len();
        assert_eq!(manager.probe(true).availability, OyreinAvailability::Online);
        assert_eq!(writes.lock().unwrap().len(), before_hide);
        manager.set_window_visible(false);
        assert!(!manager.is_page_active());
        manager.probe(true);
        assert!(writes.lock().unwrap().len() > before_hide);
    }

    #[test]
    fn hiding_window_yields_lane_but_keeps_live_bridge_session_resumable() {
        let (manager, writes, _) = fixture(OYREIN_RECEIVER_PID);
        manager.set_window_visible(true);
        let iface = manager.probe(false).interface.unwrap();
        manager.set_page_active(true);
        let token = manager.bridge_open(&iface.id).unwrap();
        // Minimize / hide to tray: the page is blurred but the iframe and its
        // opened device are still alive in the WebView.
        manager.set_window_visible(false);
        assert!(!manager.is_page_active());
        let pending = manager
            .bridge_receive_for(token, Duration::from_millis(20))
            .expect("hiding the window must not revoke the live page session");
        assert!(pending.iter().all(|byte| *byte == 0));
        // Background probe takes the quiet lane; the bridge stays usable.
        sleep(Duration::from_millis(AUTO_QUIET_MS + 60));
        let before = writes.lock().unwrap().len();
        assert_eq!(manager.probe(true).availability, OyreinAvailability::Online);
        assert!(writes.lock().unwrap().len() > before);
        // Restore: the page owns the lane again; the same token still works.
        assert!(manager.set_window_visible(true));
        assert!(manager.is_page_active());
        let before = writes.lock().unwrap().len();
        manager.probe(true);
        assert_eq!(writes.lock().unwrap().len(), before);
        let mut read = [0u8; 64];
        read[..7].copy_from_slice(&[0, 0, 2, 1, 0, 0x85, 2]);
        manager.bridge_send(token, &read).unwrap();
        let reply = manager
            .bridge_receive_for(token, Duration::from_millis(30))
            .unwrap();
        assert_eq!(reply[0], 0xA1);
        assert_eq!(reply[5], 0x85);
        manager.bridge_close(token);
    }

    #[test]
    fn view_switch_keeps_live_bridge_token_and_auto_lane_resumes_on_return() {
        let (manager, writes, _) = fixture(OYREIN_RECEIVER_PID);
        manager.set_window_visible(true);
        let iface = manager.probe(false).interface.unwrap();
        manager.set_page_active(true);
        let token = manager.bridge_open(&iface.id).unwrap();
        // Device/config -> Auto switch page: the iframe stays mounted and its
        // opened device/token is untouched; only lane ownership is yielded.
        manager.set_page_active(false);
        assert!(!manager.is_page_active());
        let pending = manager
            .bridge_receive_for(token, Duration::from_millis(20))
            .expect("a Hub view switch must not close the page's bridge session");
        assert!(pending.iter().all(|byte| *byte == 0));
        // Background auto/manual access can use the lane once the page is quiet.
        sleep(Duration::from_millis(AUTO_QUIET_MS + 60));
        assert_eq!(
            manager.read_active().unwrap().availability,
            OyreinAvailability::Online
        );
        assert_eq!(manager.switch_active(3, true).unwrap().active_profile, Some(3));
        // Back to device/config: background yields again and the original
        // page can re-probe through the same token (used to fail with
        // “由刃会话已关闭”, leaving the original page stuck on 读取失败).
        manager.set_page_active(true);
        let before = writes.lock().unwrap().len();
        manager.probe(true);
        assert_eq!(writes.lock().unwrap().len(), before);
        let mut read = [0u8; 64];
        read[..7].copy_from_slice(&[0, 0, 2, 1, 0, 0x85, 3]);
        manager.bridge_send(token, &read).unwrap();
        let reply = manager
            .bridge_receive_for(token, Duration::from_millis(30))
            .unwrap();
        assert_eq!(reply[0], 0xA1);
        assert_eq!(reply[5], 0x85);
        assert_eq!(manager.snapshot().active_profile, Some(3));
        manager.bridge_close(token);
    }

    #[test]
    fn page_instance_reset_releases_only_the_old_iframe_session() {
        let (manager, _, _) = fixture(OYREIN_RECEIVER_PID);
        let iface = manager.probe(false).interface.unwrap();
        let token = manager.bridge_open(&iface.id).unwrap();
        // A still-mounted page's view switch keeps its token...
        manager.set_page_active(false);
        manager.set_page_active(true);
        assert!(manager
            .bridge_receive_for(token, Duration::from_millis(20))
            .is_ok());
        // ...but an iframe unmount/reload drops the old lease so a fresh page
        // instance can open the device again.
        manager.disconnect_bridge();
        assert_eq!(
            manager.bridge_send(token, &[0u8; 64]),
            Err(OyreinError::Transport("由刃会话已关闭".into()))
        );
        let reopened = manager.bridge_open(&iface.id).unwrap();
        assert_ne!(reopened, token);
        manager.bridge_close(reopened);
    }

    #[test]
    fn bridge_readback_shields_transitional_not_linked_after_switch_ack() {
        struct SettlingDevice {
            interface: OyreinInterface,
            writes: Arc<Mutex<Vec<[u8; 64]>>>,
            replies: Arc<Mutex<VecDeque<Result<OyreinReport, OyreinError>>>>,
        }
        impl OyreinTransport for SettlingDevice {
            fn send_raw(&mut self, report: &[u8]) -> Result<(), OyreinError> {
                let mut frame = [0u8; 64];
                frame.copy_from_slice(report);
                self.writes.lock().unwrap().push(frame);
                Ok(())
            }
            fn receive_raw(&mut self) -> Result<OyreinReport, OyreinError> {
                self.replies
                    .lock()
                    .unwrap()
                    .pop_front()
                    .unwrap_or(Err(OyreinError::Timeout("settling fixture")))
            }
            fn interface(&self) -> &OyreinInterface {
                &self.interface
            }
        }
        let iface = OyreinInterface {
            id: "373e:0086:settling".into(),
            vendor_id: 0x373E,
            product_id: OYREIN_RECEIVER_PID,
            endpoint: OyreinEndpoint::Receiver,
        };
        let writes = Arc::new(Mutex::new(Vec::new()));
        let replies: Arc<Mutex<VecDeque<Result<OyreinReport, OyreinError>>>> =
            Arc::new(Mutex::new(VecDeque::from([
                Ok(ack(2, 0x05, 3)),
                Ok(status_payload(0xA4, 2, 0, 0x85, &[0])),
                Ok(ack(2, 0x85, 3)),
            ])));
        let list_iface = iface.clone();
        let open_iface = iface.clone();
        let open_writes = Arc::clone(&writes);
        let open_replies = Arc::clone(&replies);
        let manager = OyreinManager::with_transport(
            Arc::new(move || Ok(vec![list_iface.clone()])),
            Arc::new(move |id: &str| {
                Ok(Box::new(SettlingDevice {
                    interface: OyreinInterface {
                        id: id.into(),
                        ..open_iface.clone()
                    },
                    writes: Arc::clone(&open_writes),
                    replies: Arc::clone(&open_replies),
                }) as Box<dyn OyreinTransport>)
            }),
        );
        let token = manager.bridge_open(&iface.id).unwrap();
        let mut set = [0u8; 64];
        set[..7].copy_from_slice(&[0, 0, 2, 1, 0, 0x05, 3]);
        manager.bridge_send(token, &set).unwrap();
        let echo = manager
            .bridge_receive_for(token, Duration::from_millis(80))
            .unwrap();
        assert_eq!(&echo[..7], &[0xA1, 0, 2, 1, 0, 0x05, 3]);
        assert_eq!(manager.snapshot().active_profile, Some(3));
        // The page now reads back the active profile (0x85). The first reply
        // is the real-hardware transitional 0xA4; the bridge must hide it
        // from the page and keep polling instead of letting Ql throw.
        let mut read = [0u8; 64];
        read[..7].copy_from_slice(&[0, 0, 2, 1, 0, 0x85, 3]);
        manager.bridge_send(token, &read).unwrap();
        let reply = manager
            .bridge_receive_for(token, Duration::from_millis(90))
            .unwrap();
        assert_eq!(reply[0], 0xA1);
        assert_eq!(reply[5], 0x85);
        assert_eq!(reply[6], 3);
        assert_eq!(
            writes
                .lock()
                .unwrap()
                .iter()
                .filter(|frame| frame[5] == 0x05)
                .count(),
            1,
            "the shield must never re-send the SET"
        );
        manager.bridge_close(token);
    }

    #[test]
    fn display_ack_echo_marks_manual_takeover_and_consumes_repeated_echoes() {
        let (manager, _, _) = fixture(OYREIN_RECEIVER_PID);
        let iface = manager.probe(false).interface.unwrap();
        let token = manager.bridge_open(&iface.id).unwrap();
        let mut set = [0u8; 64];
        set[..7].copy_from_slice(&[0, 0, 2, 1, 0, 0x05, 3]);
        manager.bridge_send(token, &set).unwrap();
        // The receiver echoes A1/0x05/slot (observed on SUPER 0.4.11) rather
        // than the old 0x85 special form. It must still record manual takeover.
        manager.observe_bridge_reply(
            token,
            OyreinEndpoint::Receiver,
            &status_payload(0xA1, 2, 0, 0x05, &[3]),
        );
        let snapshot = manager.snapshot();
        assert_eq!(snapshot.active_profile, Some(3));
        assert_eq!(snapshot.manual_epoch, 1);
        assert_eq!(snapshot.manual_slot, Some(3));
        manager.bridge_close(token);
    }

    #[test]
    fn first_enumerated_probe_timeout_is_unreachable_with_visible_error() {
        // Enumerated and opened, but the device failed to answer the initial
        // read. That is not the same as no interface being present.
        let iface = OyreinInterface {
            id: "configured-but-silent".into(),
            vendor_id: 0x373E,
            product_id: OYREIN_MOUSE_PID,
            endpoint: OyreinEndpoint::Mouse,
        };
        let listed = iface.clone();
        let silent: Arc<Mutex<bool>> = Arc::new(Mutex::new(true));
        let device_silent = Arc::clone(&silent);
        let manager = OyreinManager::with_transport(
            Arc::new(move || Ok(vec![listed.clone()])),
            Arc::new(move |_id: &str| {
                Ok(Box::new(FakeDevice {
                    interface: iface.clone(),
                    active: 1,
                    writes: Arc::new(Mutex::new(Vec::new())),
                    opens: Arc::new(Mutex::new(0)),
                    reply: VecDeque::new(),
                    unlinked: false,
                    silent: Some(Arc::clone(&device_silent)),
                    profile_count: 3,
                }) as Box<dyn OyreinTransport>)
            }),
        );
        let first = manager.probe(false);
        assert_eq!(first.availability, OyreinAvailability::Unreachable);
        assert!(first
            .error
            .as_deref()
            .is_some_and(|error| error.contains("读取活动配置")));
        assert!(!first
            .error
            .as_deref()
            .unwrap_or("")
            .contains("未检测到由刃配置接口"));
        assert_eq!(
            first.interface.as_ref().map(|i| i.id.as_str()),
            Some("configured-but-silent")
        );
        assert_eq!(first.active_profile, None);
        // Still enumerated but silent: remain visibly unreachable.
        let second = manager.probe(false);
        assert_eq!(second.availability, OyreinAvailability::Unreachable);
        assert!(second.error.is_some());
        // A later successful read recovers the same identity without having
        // been reported as absent in between.
        *silent.lock().unwrap() = false;
        let recovered = manager.probe(false);
        assert_eq!(recovered.availability, OyreinAvailability::Online);
        assert_eq!(recovered.active_profile, Some(1));
        assert!(recovered.error.is_none());
        assert_eq!(
            recovered.interface.as_ref().map(|i| i.id.as_str()),
            Some("configured-but-silent")
        );
    }

    #[test]
    fn a_single_lost_probe_while_online_does_not_flicker_offline() {
        let (manager, _writes, _opens) = fixture(OYREIN_MOUSE_PID);
        assert_eq!(
            manager.probe(false).availability,
            OyreinAvailability::Online
        );
        manager.mark_unavailable("temporary timeout".into(), None);
        let held = manager.snapshot();
        assert_eq!(held.availability, OyreinAvailability::Online);
        assert!(held.error.is_none());
        assert_eq!(held.active_profile, Some(2));
        manager.mark_unavailable("second timeout".into(), None);
        let offline = manager.snapshot();
        assert_eq!(offline.availability, OyreinAvailability::Unreachable);
        assert_eq!(offline.error.as_deref(), Some("second timeout"));
        assert_eq!(offline.active_profile, None);
    }

    #[test]
    fn typed_manual_switch_returns_on_ack_then_increments_epoch_and_reports_active() {
        let (manager, writes, _) = fixture(OYREIN_MOUSE_PID);
        assert!(manager.probe(false).availability == OyreinAvailability::Online);
        writes.lock().unwrap().clear();
        let result = manager.switch_active(3, true).unwrap();
        assert_eq!(result.active_profile, Some(3));
        assert_eq!(result.manual_epoch, 1);
        assert_eq!(result.manual_slot, Some(3));
        let sent = writes.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0][5], 0x05);
        assert_eq!(
            manager.switch_active(4, false).unwrap_err(),
            OyreinError::InvalidValue("由刃仅支持板载配置 1..3".into())
        );
    }

    #[test]
    fn bridge_owns_single_session_and_correlates_original_page_set_ack_as_manual() {
        let (manager, writes, _) = fixture(OYREIN_RECEIVER_PID);
        let iface = manager.probe(false).interface.unwrap();
        let token = manager.bridge_open(&iface.id).unwrap();
        assert_eq!(
            manager.bridge_open(&iface.id).unwrap_err(),
            OyreinError::Busy
        );
        let mut set = [0u8; 64];
        set[..7].copy_from_slice(&[0, 0, 2, 1, 0, 0x05, 3]);
        manager.bridge_send(token, &set).unwrap();
        // A background typed operation cannot steal the handle from the page.
        assert_eq!(manager.read_active().unwrap_err(), OyreinError::Busy);
        let ack = manager
            .bridge_receive_for(token, Duration::from_millis(30))
            .unwrap();
        assert_eq!(&ack[..7], &[0xA1, 0, 2, 1, 0, 0x85, 3]);
        let snapshot = manager.snapshot();
        assert_eq!(snapshot.active_profile, Some(3));
        assert_eq!(snapshot.manual_epoch, 1);
        assert_eq!(snapshot.manual_slot, Some(3));
        manager.bridge_close(token);
        assert_eq!(
            manager.bridge_send(token, &set),
            Err(OyreinError::Transport("由刃会话已关闭".into()))
        );
        let reopened = manager.bridge_open(&iface.id).unwrap();
        assert_ne!(reopened, token);
        assert_eq!(
            writes
                .lock()
                .unwrap()
                .iter()
                .filter(|f| f[5] == 0x05)
                .count(),
            1
        );
    }

    #[test]
    fn bridge_receive_returns_pending_zero_frame_after_bounded_window_and_never_invents_slot() {
        let (manager, _, _) = fixture(OYREIN_MOUSE_PID);
        let iface = manager.probe(false).interface.unwrap();
        let token = manager.bridge_open(&iface.id).unwrap();
        let before = manager.snapshot();
        let reply = manager
            .bridge_receive_for(token, Duration::from_millis(25))
            .unwrap();
        assert!(reply.iter().all(|byte| *byte == 0));
        let after = manager.snapshot();
        assert_eq!(after.active_profile, before.active_profile);
        assert_eq!(after.manual_epoch, before.manual_epoch);
        manager.bridge_close(token);
    }

    #[test]
    fn bridge_rejects_wrong_length_and_invalid_report_header() {
        let (manager, writes, _) = fixture(OYREIN_MOUSE_PID);
        let iface = manager.probe(false).interface.unwrap();
        let token = manager.bridge_open(&iface.id).unwrap();
        assert!(matches!(
            manager.bridge_send(token, &[0u8; 63]),
            Err(OyreinError::Invalid(_))
        ));
        let mut bad = [0u8; 64];
        bad[2] = 3;
        assert!(matches!(
            manager.bridge_send(token, &bad),
            Err(OyreinError::Invalid(_))
        ));
        assert!(matches!(manager.bridge_send(token, &[0u8; 64]), Ok(())));
        // Empty request has target 0 / cmd0, valid raw bytes on the physical
        // mouse handle. The bridge is a report transport; original higher
        // layers validate group/command semantics.
        assert_eq!(writes.lock().unwrap().last().unwrap().len(), 64);
    }

    #[test]
    fn bridge_receive_window_is_bounded_and_close_cancels_wait() {
        let (manager, _, _) = fixture(OYREIN_MOUSE_PID);
        let iface = manager.probe(false).interface.unwrap();
        let token = manager.bridge_open(&iface.id).unwrap();
        let receipt = manager
            .bridge_receive_for(token, Duration::from_millis(350))
            .unwrap();
        assert!(receipt.iter().all(|b| *b == 0));
        manager.bridge_close(token);

        let (manager, _, _) = fixture(OYREIN_MOUSE_PID);
        let iface = manager.probe(false).interface.unwrap();
        let clone = Arc::new(manager);
        let waiter = Arc::clone(&clone);
        let token = waiter.bridge_open(&iface.id).unwrap();
        let started = Instant::now();
        let handle =
            std::thread::spawn(move || waiter.bridge_receive_for(token, Duration::from_secs(5)));
        sleep(Duration::from_millis(40));
        clone.bridge_close(token);
        let result = handle.join().unwrap();
        assert!(result.is_err());
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(clone.bridge_send(token, &[0; 64]).is_err());
    }
}
