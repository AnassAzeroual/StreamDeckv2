//! Pairing PIN lifecycle, console approval, and bearer-token generation.
//!
//! # PIN rules
//!
//! * By default the six-digit PIN is generated in memory only, shown on the PC
//!   console, and never written to logs, files, mDNS, or error messages. It
//!   rotates every `pairing_pin_ttl_secs`, after a successful pairing, and after
//!   `max_pairing_attempts` wrong guesses.
//! * When the operator configures a fixed `pairing_pin` (or passes
//!   `--pairing-pin`), that PIN never rotates or expires. It is still printed
//!   on the startup console, and `pairing_pin_ttl_secs` becomes the wrong-attempt
//!   lockout window instead. This is an explicit convenience/security tradeoff.
//! * The PIN comparison is constant-time (`subtle`), even though the PIN is
//!   short-lived and attempt-limited.
//! * Only one pairing may be in progress at a time: a correct PIN is *claimed*
//!   before approval starts; concurrent `Pair` requests receive `rate_limited`.
//!   A denied/timed-out approval releases the PIN; a successful pairing with a
//!   rotating PIN rotates it (a fixed PIN stays the same).
//!
//! # Approval
//!
//! With `pairing_approval = "console"` the operator sees the client's name,
//! platform, app version, and client-ID prefix and must answer `y`/`yes` within
//! `pairing_approval_timeout_secs`; anything else, a timeout, or closed stdin
//! denies the request. With `"auto"` a matching PIN issues a token immediately.
//!
//! # Tokens
//!
//! Tokens are 256 bits from the OS-backed thread RNG, encoded as unpadded
//! base64url (43 characters). Only their SHA-256 is persisted (see
//! [`crate::data`]); the plaintext token is returned to the client exactly once
//! in `pair_accepted`.

use std::{
    io::{self, BufRead as _, Write as _},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use base64::Engine as _;
use streamdeck_protocol::{ClientToken, PairingMode, PairingPin};
use subtle::ConstantTimeEq;
use thiserror::Error;
use tokio::sync::{Mutex, mpsc, oneshot};

use crate::config::PairingApproval;

/// Number of random bytes in a client token (256 bits).
pub const TOKEN_BYTES: usize = 32;

/// Error returned when a token cannot be generated or validated.
#[derive(Debug, Error)]
#[error("could not generate a client token: {0}")]
pub struct TokenError(String);

/// Generate a fresh 256-bit client token (unpadded base64url, 43 chars).
pub fn generate_token() -> Result<ClientToken, TokenError> {
    let bytes: [u8; TOKEN_BYTES] = rand::random();
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    ClientToken::new(encoded).map_err(|err| TokenError(err.to_string()))
}

/// A current six-digit PIN plus its expiry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinAnnouncement {
    /// The PIN digits. Never log, persist, or send this value.
    pub pin: String,
    /// When a rotating PIN stops being accepted (or is rotated on the next
    /// tick). For a fixed PIN this is informational only; the PIN does not
    /// expire.
    pub expires_at: Instant,
    /// Configured rotation interval (also the fixed-PIN lockout window).
    pub ttl: Duration,
    /// Whether this PIN is fixed by configuration/CLI rather than generated.
    pub fixed: bool,
}

impl PinAnnouncement {
    /// Time left before the PIN expires.
    #[must_use]
    pub fn remaining(&self, now: Instant) -> Duration {
        self.expires_at.saturating_duration_since(now)
    }
}

/// Why a `Pair` attempt did not get past PIN validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PinFailure {
    /// Pairing is disabled; no PIN exists.
    Disabled,
    /// The PIN's TTL elapsed; a new PIN was generated (print it).
    Expired {
        /// The freshly rotated PIN, if pairing is enabled.
        new_pin: Option<PinAnnouncement>,
    },
    /// Wrong PIN; the PIN remains valid for the remaining attempts.
    Incorrect {
        /// Attempts left before the PIN rotates.
        remaining_attempts: u32,
    },
    /// Too many wrong attempts; the PIN was rotated (print the new one).
    Exhausted {
        /// The freshly rotated PIN, if pairing is enabled.
        new_pin: Option<PinAnnouncement>,
    },
    /// Another pairing attempt already claimed the current PIN.
    Busy,
    /// A fixed PIN is temporarily locked after too many wrong attempts.
    Locked {
        /// Seconds until another PIN attempt is accepted.
        retry_after_secs: u64,
    },
}

#[derive(Clone, Debug)]
struct PinEntry {
    value: String,
    expires_at: Instant,
    remaining_attempts: u32,
    claimed: bool,
    /// Fixed PINs never expire or rotate, and use `pin_ttl` as a lockout window.
    fixed: bool,
    locked_until: Option<Instant>,
}

/// In-memory pairing PIN state machine.
#[derive(Debug)]
pub struct PairingManager {
    mode: PairingMode,
    pin_ttl: Duration,
    max_attempts: u32,
    inner: Mutex<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    pin: Option<PinEntry>,
}

impl PairingManager {
    /// Create the manager and, when pairing is enabled, generate the first PIN.
    #[must_use]
    pub fn new(mode: PairingMode, pin_ttl: Duration, max_attempts: u32) -> Self {
        let max_attempts = max_attempts.max(1);
        let mut inner = Inner::default();
        if mode == PairingMode::Pin {
            inner.pin = Some(new_entry(pin_ttl, Instant::now(), None, max_attempts));
        }
        Self {
            mode,
            pin_ttl,
            max_attempts,
            inner: Mutex::new(inner),
        }
    }

    /// Create a manager with an operator-chosen fixed PIN.
    ///
    /// The PIN never rotates or expires. `pin_ttl` is used as the lockout
    /// window after `max_attempts` wrong guesses, matching the rotating PIN's
    /// TTL configuration knob.
    #[must_use]
    pub fn new_fixed(pin: &PairingPin, pin_ttl: Duration, max_attempts: u32) -> Self {
        let max_attempts = max_attempts.max(1);
        let inner = Inner {
            pin: Some(fixed_entry(pin, pin_ttl, Instant::now(), max_attempts)),
        };
        Self {
            mode: PairingMode::Pin,
            pin_ttl,
            max_attempts,
            inner: Mutex::new(inner),
        }
    }

    /// Configured pairing mode.
    #[must_use]
    pub const fn mode(&self) -> PairingMode {
        self.mode
    }

    /// Whether the current PIN was fixed by configuration/CLI.
    #[must_use]
    pub fn is_fixed(&self) -> bool {
        self.inner
            .try_lock()
            .ok()
            .and_then(|inner| inner.pin.as_ref().map(|pin| pin.fixed))
            .unwrap_or(false)
    }

    /// Configured PIN rotation interval.
    #[must_use]
    pub const fn pin_ttl(&self) -> Duration {
        self.pin_ttl
    }

    /// Configured wrong-attempt limit per PIN.
    #[must_use]
    pub const fn max_attempts(&self) -> u32 {
        self.max_attempts
    }

    /// Whether pairing with a PIN is enabled.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.mode == PairingMode::Pin
    }

    /// Force a new rotating PIN (manual reset).
    ///
    /// Returns `None` when pairing is disabled or when the PIN is fixed; a
    /// fixed PIN is only changed by configuration/CLI and restarting the server.
    pub async fn rotate(&self, now: Instant) -> Option<PinAnnouncement> {
        let mut inner = self.inner.lock().await;
        if self.mode != PairingMode::Pin || inner.pin.as_ref().is_some_and(|pin| pin.fixed) {
            return None;
        }
        let exclude = inner.pin.as_ref().map(|pin| pin.value.clone());
        Some(rotate_locked(
            &mut inner,
            self.pin_ttl,
            now,
            exclude,
            self.max_attempts,
        ))
    }

    /// Rotate the PIN if its TTL has elapsed; used by the maintenance task to
    /// print a fresh PIN. Returns the new announcement only when a rotation
    /// happened. Fixed PINs never rotate.
    pub async fn tick(&self, now: Instant) -> Option<PinAnnouncement> {
        let mut inner = self.inner.lock().await;
        if self.mode != PairingMode::Pin || inner.pin.as_ref().is_some_and(|pin| pin.fixed) {
            return None;
        }
        let expired = inner.pin.as_ref().is_none_or(|pin| now >= pin.expires_at);
        if expired {
            let exclude = inner.pin.as_ref().map(|pin| pin.value.clone());
            Some(rotate_locked(
                &mut inner,
                self.pin_ttl,
                now,
                exclude,
                self.max_attempts,
            ))
        } else {
            None
        }
    }

    /// Current PIN (rotating first if it has expired), for the startup banner.
    /// A fixed PIN is returned unchanged and never expires.
    pub async fn current_pin(&self, now: Instant) -> Option<PinAnnouncement> {
        if self.mode != PairingMode::Pin {
            return None;
        }
        {
            let inner = self.inner.lock().await;
            if let Some(pin) = &inner.pin
                && pin.fixed
            {
                return Some(announcement_of(pin, self.pin_ttl));
            }
        }
        self.tick(now).await.or_else(|| {
            let inner = self.inner.try_lock().ok()?;
            inner
                .pin
                .as_ref()
                .map(|pin| announcement_of(pin, self.pin_ttl))
        })
    }

    /// Validate a presented PIN and claim the pairing slot.
    ///
    /// On success the caller must follow up with [`Self::complete_pairing`] or
    /// [`Self::abort_pairing`]; while claimed, other attempts get
    /// [`PinFailure::Busy`].
    pub async fn begin_pairing(
        &self,
        presented: &PairingPin,
        now: Instant,
    ) -> Result<(), PinFailure> {
        let mut inner = self.inner.lock().await;
        if self.mode != PairingMode::Pin {
            return Err(PinFailure::Disabled);
        }
        let Some(pin) = inner.pin.as_mut() else {
            return Err(PinFailure::Disabled);
        };
        if pin.fixed {
            if let Some(locked_until) = pin.locked_until {
                if now < locked_until {
                    return Err(PinFailure::Locked {
                        retry_after_secs: remaining_secs(
                            locked_until.saturating_duration_since(now),
                        ),
                    });
                }
                pin.locked_until = None;
                pin.remaining_attempts = self.max_attempts;
            }
            if pin.claimed {
                return Err(PinFailure::Busy);
            }
            let matches: bool = presented
                .expose_secret()
                .as_bytes()
                .ct_eq(pin.value.as_bytes())
                .into();
            if matches {
                pin.claimed = true;
                return Ok(());
            }
            if pin.remaining_attempts > 1 {
                pin.remaining_attempts -= 1;
                let remaining_attempts = pin.remaining_attempts;
                return Err(PinFailure::Incorrect { remaining_attempts });
            }
            // Fixed PIN: never rotate or lock out forever. Reset the attempt
            // budget and impose a temporary lockout using the configured TTL.
            pin.locked_until = Some(now + self.pin_ttl);
            pin.remaining_attempts = self.max_attempts;
            return Err(PinFailure::Exhausted { new_pin: None });
        }
        if now >= pin.expires_at {
            let exclude = Some(pin.value.clone());
            let new_pin = Some(rotate_locked(
                &mut inner,
                self.pin_ttl,
                now,
                exclude,
                self.max_attempts,
            ));
            return Err(PinFailure::Expired { new_pin });
        }
        if pin.claimed {
            return Err(PinFailure::Busy);
        }
        let matches: bool = presented
            .expose_secret()
            .as_bytes()
            .ct_eq(pin.value.as_bytes())
            .into();
        if matches {
            pin.claimed = true;
            return Ok(());
        }
        if pin.remaining_attempts > 1 {
            pin.remaining_attempts -= 1;
            let remaining_attempts = pin.remaining_attempts;
            return Err(PinFailure::Incorrect { remaining_attempts });
        }
        let exclude = Some(pin.value.clone());
        let new_pin = Some(rotate_locked(
            &mut inner,
            self.pin_ttl,
            now,
            exclude,
            self.max_attempts,
        ));
        Err(PinFailure::Exhausted { new_pin })
    }

    /// Release a claimed PIN after a denied, timed-out, or failed pairing.
    ///
    /// The PIN stays valid (unless it expired or was rotated meanwhile).
    pub async fn abort_pairing(&self) {
        let mut inner = self.inner.lock().await;
        if let Some(pin) = inner.pin.as_mut() {
            pin.claimed = false;
        }
    }

    /// Consume a successfully paired PIN and rotate to a fresh one.
    ///
    /// Returns the new PIN to print, or `None` when pairing is disabled or the
    /// PIN is fixed (a fixed PIN is intentionally reusable for later re-pairing).
    pub async fn complete_pairing(&self, now: Instant) -> Option<PinAnnouncement> {
        let mut inner = self.inner.lock().await;
        if self.mode != PairingMode::Pin {
            return None;
        }
        if inner.pin.as_ref().is_some_and(|pin| pin.fixed) {
            // The fixed PIN is reusable; release the claim so the next client
            // (or a re-pairing after "remove pairing") can use it.
            if let Some(pin) = inner.pin.as_mut() {
                pin.claimed = false;
            }
            return None;
        }
        let exclude = inner.pin.as_ref().map(|pin| pin.value.clone());
        Some(rotate_locked(
            &mut inner,
            self.pin_ttl,
            now,
            exclude,
            self.max_attempts,
        ))
    }
}

fn new_entry(ttl: Duration, now: Instant, exclude: Option<&str>, max_attempts: u32) -> PinEntry {
    PinEntry {
        value: random_pin(exclude),
        expires_at: now + ttl,
        remaining_attempts: max_attempts,
        claimed: false,
        fixed: false,
        locked_until: None,
    }
}

fn fixed_entry(pin: &PairingPin, ttl: Duration, now: Instant, max_attempts: u32) -> PinEntry {
    PinEntry {
        value: pin.expose_secret().to_owned(),
        expires_at: now + ttl,
        remaining_attempts: max_attempts,
        claimed: false,
        fixed: true,
        locked_until: None,
    }
}

fn announcement_of(pin: &PinEntry, ttl: Duration) -> PinAnnouncement {
    PinAnnouncement {
        pin: pin.value.clone(),
        expires_at: pin.expires_at,
        ttl,
        fixed: pin.fixed,
    }
}

fn remaining_secs(duration: Duration) -> u64 {
    duration.as_secs() + u64::from(duration.subsec_nanos() > 0)
}

#[allow(clippy::needless_pass_by_value)] // callers build the excluded PIN from a borrow
fn rotate_locked(
    inner: &mut Inner,
    ttl: Duration,
    now: Instant,
    exclude: Option<String>,
    max_attempts: u32,
) -> PinAnnouncement {
    let entry = new_entry(ttl, now, exclude.as_deref(), max_attempts);
    let announcement = announcement_of(&entry, ttl);
    inner.pin = Some(entry);
    announcement
}

fn random_pin(exclude: Option<&str>) -> String {
    for _ in 0..8 {
        let value = rand::random_range(0..1_000_000_u32);
        let pin = format!("{value:06}");
        if exclude != Some(pin.as_str()) {
            return pin;
        }
    }
    format!("{:06}", rand::random_range(0..1_000_000_u32))
}

/// Print a PIN announcement to the PC console (never to the log file).
pub fn announce_pin(announcement: &PinAnnouncement) {
    if announcement.fixed {
        println!(
            "  Pairing PIN: {}   (fixed PIN; stays valid until the server stops)",
            announcement.pin
        );
    } else {
        println!(
            "  Pairing PIN: {}   (valid for {} s; rotates automatically)",
            announcement.pin,
            announcement.ttl.as_secs()
        );
    }
    let _ = io::stdout().flush();
}

/// Outcome of a console approval request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalOutcome {
    /// The operator (or auto mode) approved.
    Approved,
    /// The operator answered something other than y/yes.
    Denied,
    /// No answer within the approval timeout.
    TimedOut,
    /// Another approval prompt is already pending.
    Busy,
    /// Console input is closed/unavailable (EOF, non-interactive stdin).
    Unavailable,
}

/// Coordinates console approval prompts so only one pairing is pending at a
/// time.
#[derive(Debug)]
pub struct ApprovalCoordinator {
    approval: PairingApproval,
    timeout: Duration,
    pending: AtomicBool,
    backend: Mutex<ApprovalBackend>,
}

/// A request for an interactive approval shown by the server GUI.
#[derive(Debug)]
pub struct ApprovalPrompt {
    /// Human-readable description of the requesting client.
    pub summary: String,
    decision: Option<oneshot::Sender<ApprovalOutcome>>,
}

impl ApprovalPrompt {
    /// Approve the request (the prompt is consumed and cannot be answered twice).
    #[must_use]
    pub fn approve(self) -> bool {
        self.respond(ApprovalOutcome::Approved)
    }

    /// Deny the request.
    #[must_use]
    pub fn deny(self) -> bool {
        self.respond(ApprovalOutcome::Denied)
    }

    /// Send an explicit outcome; returns `false` if the request already timed
    /// out or was cancelled.
    #[must_use]
    pub fn respond(self, outcome: ApprovalOutcome) -> bool {
        self.decision
            .is_some_and(|decision| decision.send(outcome).is_ok())
    }
}

#[derive(Debug)]
enum ApprovalBackend {
    Auto,
    Console(Option<mpsc::UnboundedReceiver<String>>),
    Channel(mpsc::UnboundedSender<ApprovalPrompt>),
}

impl ApprovalCoordinator {
    /// Build a coordinator. `input` is the console line receiver (typically from
    /// [`spawn_console_reader`]); `None` means console input is unavailable.
    #[must_use]
    pub fn new(
        approval: PairingApproval,
        timeout: Duration,
        input: Option<mpsc::UnboundedReceiver<String>>,
    ) -> Self {
        let backend = if approval == PairingApproval::Auto {
            ApprovalBackend::Auto
        } else {
            ApprovalBackend::Console(input)
        };
        Self {
            approval,
            timeout,
            pending: AtomicBool::new(false),
            backend: Mutex::new(backend),
        }
    }

    /// Auto-approval coordinator (no console input needed).
    #[must_use]
    pub fn auto(timeout: Duration) -> Self {
        Self::new(PairingApproval::Auto, timeout, None)
    }

    /// Console-approval coordinator reading lines from `input`.
    #[must_use]
    pub fn console(timeout: Duration, input: mpsc::UnboundedReceiver<String>) -> Self {
        Self::new(PairingApproval::Console, timeout, Some(input))
    }

    /// Create an interactive GUI-backed coordinator.
    ///
    /// `approval` is the configured policy: `Auto` makes ordinary
    /// [`Self::request`] calls approve immediately, while
    /// [`Self::request_interactive`] still waits for the GUI operator (used by
    /// per-device PIN entries configured as "Ask on PC"). Returns the
    /// coordinator and the receiver of prompts for the UI event loop.
    #[must_use]
    pub fn channel(
        approval: PairingApproval,
        timeout: Duration,
    ) -> (Arc<Self>, mpsc::UnboundedReceiver<ApprovalPrompt>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        let coordinator = Arc::new(Self {
            approval,
            timeout,
            pending: AtomicBool::new(false),
            backend: Mutex::new(ApprovalBackend::Channel(sender)),
        });
        (coordinator, receiver)
    }

    /// Configured approval mode.
    #[must_use]
    pub const fn mode(&self) -> PairingApproval {
        self.approval
    }

    /// Configured approval timeout.
    #[must_use]
    pub const fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Ask the operator (or auto-approve) for one pairing request.
    ///
    /// `summary` describes the requesting client and server; it is printed to
    /// the console only.
    pub async fn request(&self, summary: &str) -> ApprovalOutcome {
        if self.approval == PairingApproval::Auto {
            return ApprovalOutcome::Approved;
        }
        self.request_interactive(summary).await
    }

    /// Ask the interactive operator, ignoring the configured automatic
    /// approval policy. Used for per-device PIN entries that ask on the PC.
    pub async fn request_interactive(&self, summary: &str) -> ApprovalOutcome {
        if self
            .pending
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return ApprovalOutcome::Busy;
        }
        let _guard = PendingGuard(&self.pending);
        let mut backend = self.backend.lock().await;
        match &mut *backend {
            ApprovalBackend::Auto => ApprovalOutcome::Unavailable,
            ApprovalBackend::Console(input) => {
                let Some(receiver) = input.as_mut() else {
                    println!("Pairing request from {summary}");
                    println!(
                        "  Console input is unavailable; denying. Use pairing_approval = \"auto\" for unattended pairing."
                    );
                    let _ = io::stdout().flush();
                    return ApprovalOutcome::Unavailable;
                };

                // Discard any line typed before this prompt appeared so a stale "yes"
                // cannot approve a later request.
                while receiver.try_recv().is_ok() {}

                println!();
                println!("==================== StreamDeck pairing request ====================");
                println!("  {summary}");
                println!(
                    "  Approve this pairing? Type y/yes and press Enter ({} s timeout; anything else denies).",
                    self.timeout.as_secs()
                );
                print!("> ");
                let _ = io::stdout().flush();

                let outcome = match tokio::time::timeout(self.timeout, receiver.recv()).await {
                    Ok(Some(line)) => {
                        let answer = line.trim().to_ascii_lowercase();
                        if answer == "y" || answer == "yes" {
                            ApprovalOutcome::Approved
                        } else {
                            ApprovalOutcome::Denied
                        }
                    }
                    Ok(None) => ApprovalOutcome::Unavailable,
                    Err(_) => ApprovalOutcome::TimedOut,
                };
                println!();
                let _ = io::stdout().flush();
                outcome
            }
            ApprovalBackend::Channel(receiver) => {
                let (decision, outcome) = oneshot::channel();
                if receiver
                    .send(ApprovalPrompt {
                        summary: summary.to_owned(),
                        decision: Some(decision),
                    })
                    .is_err()
                {
                    return ApprovalOutcome::Unavailable;
                }
                match tokio::time::timeout(self.timeout, outcome).await {
                    Ok(Ok(outcome)) => outcome,
                    Ok(Err(_)) => ApprovalOutcome::Unavailable,
                    Err(_) => ApprovalOutcome::TimedOut,
                }
            }
        }
    }
}

/// Resets the pending flag even if the approval future is dropped mid-prompt.
struct PendingGuard<'a>(&'a AtomicBool);

impl Drop for PendingGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Spawn the blocking stdin line reader used for console approval prompts.
///
/// Returns a receiver of trimmed lines. When stdin reaches EOF (for example a
/// non-interactive service), the channel closes and approval requests are
/// denied as [`ApprovalOutcome::Unavailable`].
#[must_use]
pub fn spawn_console_reader() -> mpsc::UnboundedReceiver<String> {
    let (sender, receiver) = mpsc::unbounded_channel();
    let spawn = std::thread::Builder::new()
        .name("streamdeck-console".to_owned())
        .spawn(move || {
            let stdin = io::stdin();
            let mut locked = stdin.lock();
            let mut line = String::new();
            loop {
                line.clear();
                match locked.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if sender.send(line.trim().to_owned()).is_err() {
                            break;
                        }
                    }
                }
            }
        });
    if let Err(error) = spawn {
        eprintln!("warning: console reader could not start: {error}");
    }
    receiver
}

/// Human-readable description of a pairing request for the console prompt.
#[must_use]
pub fn pairing_summary(
    client_name: &str,
    platform: &str,
    app_version: &str,
    client_id: &str,
    server_name: &str,
) -> String {
    let prefix: String = client_id.chars().take(8).collect();
    format!(
        "Client \"{client_name}\" (platform: {platform}, app: {app_version}, id: {prefix}…) wants to pair with \"{server_name}\"."
    )
}

/// Convenience wrapper: wrap a receiver in an [`Arc`] coordinator.
#[must_use]
pub fn coordinator(
    approval: PairingApproval,
    timeout: Duration,
    input: Option<mpsc::UnboundedReceiver<String>>,
) -> Arc<ApprovalCoordinator> {
    Arc::new(ApprovalCoordinator::new(approval, timeout, input))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn pin(value: &str) -> PairingPin {
        PairingPin::new(value).expect("valid pin")
    }

    #[tokio::test]
    async fn pin_matches_and_claim_blocks_concurrent_pairing() {
        let now = Instant::now();
        let manager = PairingManager::new(PairingMode::Pin, Duration::from_secs(120), 5);
        let current = manager.current_pin(now).await.expect("pin");
        assert_eq!(current.pin.len(), 6);
        assert!(current.pin.bytes().all(|b| b.is_ascii_digit()));
        let good = pin(&current.pin);

        assert!(manager.begin_pairing(&good, now).await.is_ok());
        // Second attempt while claimed: busy, even with the right PIN.
        assert_eq!(
            manager.begin_pairing(&good, now).await,
            Err(PinFailure::Busy)
        );

        manager.abort_pairing().await;
        assert!(manager.begin_pairing(&good, now).await.is_ok());
        let new_pin = manager.complete_pairing(now).await.expect("rotated pin");
        assert_ne!(new_pin.pin, current.pin, "PIN must rotate after pairing");
        // The old PIN is no longer accepted; the new one is.
        let old_failure = manager.begin_pairing(&good, now).await;
        assert!(matches!(old_failure, Err(PinFailure::Incorrect { .. })));
        assert!(manager.begin_pairing(&pin(&new_pin.pin), now).await.is_ok());
    }

    #[tokio::test]
    async fn wrong_pin_decrements_attempts_then_rotates() {
        let now = Instant::now();
        let manager = PairingManager::new(PairingMode::Pin, Duration::from_secs(120), 3);
        let current = manager.current_pin(now).await.expect("pin");
        let wrong = if current.pin == "000000" {
            "111111"
        } else {
            "000000"
        };
        let wrong = pin(wrong);

        assert_eq!(
            manager.begin_pairing(&wrong, now).await,
            Err(PinFailure::Incorrect {
                remaining_attempts: 2
            })
        );
        assert_eq!(
            manager.begin_pairing(&wrong, now).await,
            Err(PinFailure::Incorrect {
                remaining_attempts: 1
            })
        );
        match manager.begin_pairing(&wrong, now).await {
            Err(PinFailure::Exhausted {
                new_pin: Some(next),
            }) => {
                assert_ne!(next.pin, current.pin);
                assert_eq!(
                    manager.begin_pairing(&wrong, now).await,
                    Err(PinFailure::Incorrect {
                        remaining_attempts: 2
                    })
                );
                assert!(manager.begin_pairing(&pin(&next.pin), now).await.is_ok());
            }
            other => panic!("expected exhausted + rotation, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn expired_pin_is_rejected_and_rotated() {
        let start = Instant::now();
        let manager = PairingManager::new(PairingMode::Pin, Duration::from_millis(50), 5);
        let current = manager.current_pin(start).await.expect("pin");
        let later = start + Duration::from_millis(60);
        match manager.begin_pairing(&pin(&current.pin), later).await {
            Err(PinFailure::Expired {
                new_pin: Some(next),
            }) => {
                assert_ne!(next.pin, current.pin);
                assert!(manager.begin_pairing(&pin(&next.pin), later).await.is_ok());
            }
            other => panic!("expected expired + rotation, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn tick_rotates_only_when_due() {
        let start = Instant::now();
        let manager = PairingManager::new(PairingMode::Pin, Duration::from_millis(40), 5);
        let first = manager.current_pin(start).await.expect("pin");
        assert!(manager.tick(start).await.is_none(), "not due yet");
        let rotated = manager
            .tick(start + Duration::from_millis(50))
            .await
            .expect("rotation due");
        assert_ne!(rotated.pin, first.pin);
        assert_eq!(
            manager.current_pin(start + Duration::from_millis(51)).await,
            Some(rotated)
        );
    }

    #[tokio::test]
    async fn disabled_pairing_has_no_pin_and_rejects_begin() {
        let manager = PairingManager::new(PairingMode::Disabled, Duration::from_secs(120), 5);
        let now = Instant::now();
        assert!(!manager.is_enabled());
        assert!(manager.current_pin(now).await.is_none());
        assert!(manager.rotate(now).await.is_none());
        assert!(
            manager
                .tick(now + Duration::from_secs(1000))
                .await
                .is_none()
        );
        assert_eq!(
            manager.begin_pairing(&pin("123456"), now).await,
            Err(PinFailure::Disabled)
        );
        assert!(manager.complete_pairing(now).await.is_none());
    }

    #[tokio::test]
    async fn fixed_pin_matches_reuses_and_never_rotates() {
        let now = Instant::now();
        let manager = PairingManager::new_fixed(&pin("246810"), Duration::from_secs(30), 3);
        let current = manager.current_pin(now).await.expect("pin");
        assert!(current.fixed);
        assert_eq!(current.pin, "246810");
        assert!(manager.is_fixed());

        assert!(manager.begin_pairing(&pin("246810"), now).await.is_ok());
        assert_eq!(
            manager.complete_pairing(now).await,
            None,
            "fixed PIN must not rotate after pairing"
        );

        // The same PIN still works much later and is never rotated by tick/rotate.
        let later = now + Duration::from_secs(3600);
        assert!(manager.tick(later).await.is_none());
        assert!(manager.rotate(later).await.is_none());
        assert_eq!(manager.current_pin(later).await.expect("pin").pin, "246810");
        assert!(manager.begin_pairing(&pin("246810"), later).await.is_ok());

        // A claimed PIN is busy, then released by abort.
        assert_eq!(
            manager.begin_pairing(&pin("246810"), later).await,
            Err(PinFailure::Busy)
        );
        manager.abort_pairing().await;
        assert!(manager.begin_pairing(&pin("246810"), later).await.is_ok());
    }

    #[tokio::test]
    async fn fixed_pin_locks_after_wrong_attempts_then_recovers() {
        let start = Instant::now();
        let lockout = Duration::from_secs(10);
        let manager = PairingManager::new_fixed(&pin("246810"), lockout, 3);
        let wrong = pin("000000");
        let good = pin("246810");

        assert_eq!(
            manager.begin_pairing(&wrong, start).await,
            Err(PinFailure::Incorrect {
                remaining_attempts: 2
            })
        );
        assert_eq!(
            manager.begin_pairing(&wrong, start).await,
            Err(PinFailure::Incorrect {
                remaining_attempts: 1
            })
        );
        assert_eq!(
            manager.begin_pairing(&wrong, start).await,
            Err(PinFailure::Exhausted { new_pin: None }),
            "fixed PIN exhausts attempts without rotating"
        );
        assert_eq!(
            manager.begin_pairing(&good, start).await,
            Err(PinFailure::Locked {
                retry_after_secs: 10
            }),
            "the correct PIN is refused during lockout"
        );
        assert_eq!(
            manager
                .begin_pairing(&good, start + Duration::from_secs(5))
                .await,
            Err(PinFailure::Locked {
                retry_after_secs: 5
            })
        );
        let after = start + lockout + Duration::from_millis(1);
        assert!(
            manager.begin_pairing(&good, after).await.is_ok(),
            "the fixed PIN works again after lockout"
        );
        manager.abort_pairing().await;
        assert_eq!(
            manager.begin_pairing(&wrong, after).await,
            Err(PinFailure::Incorrect {
                remaining_attempts: 2
            }),
            "attempt budget resets after lockout"
        );
    }

    #[test]
    fn generated_tokens_are_256_bit_base64url_and_unique() {
        let first = generate_token().expect("token");
        let second = generate_token().expect("token");
        assert_ne!(first.expose_secret(), second.expose_secret());
        assert_eq!(
            first.expose_secret().len(),
            43,
            "32 bytes -> 43 base64url chars"
        );
        assert!(
            first
                .expose_secret()
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        );
        assert!(ClientToken::new(first.expose_secret().to_owned()).is_ok());
    }

    #[tokio::test]
    async fn auto_approval_approves_immediately() {
        let coordinator = ApprovalCoordinator::auto(Duration::from_secs(60));
        assert_eq!(coordinator.mode(), PairingApproval::Auto);
        assert_eq!(
            coordinator.request("summary").await,
            ApprovalOutcome::Approved
        );
    }

    /// Start a console prompt, wait until it is actually awaiting input, then
    /// send one line. Mirrors typing a reply after the prompt appears.
    async fn prompt_with_line(
        coordinator: &Arc<ApprovalCoordinator>,
        tx: &mpsc::UnboundedSender<String>,
        line: &str,
    ) -> ApprovalOutcome {
        let task = {
            let coordinator = Arc::clone(coordinator);
            tokio::spawn(async move { coordinator.request("summary").await })
        };
        tokio::time::sleep(Duration::from_millis(30)).await;
        tx.send(line.to_owned()).expect("send console line");
        task.await.expect("prompt task")
    }

    #[tokio::test]
    async fn console_approval_accepts_yes_and_denies_anything_else() {
        let (tx, rx) = mpsc::unbounded_channel();
        let coordinator = Arc::new(ApprovalCoordinator::console(Duration::from_secs(5), rx));
        for (line, expected) in [
            ("y", ApprovalOutcome::Approved),
            ("YES", ApprovalOutcome::Approved),
            ("n", ApprovalOutcome::Denied),
            ("", ApprovalOutcome::Denied),
        ] {
            assert_eq!(
                prompt_with_line(&coordinator, &tx, line).await,
                expected,
                "answer {line:?}"
            );
        }
    }

    #[tokio::test]
    async fn console_approval_times_out_and_rejects_concurrent_requests() {
        let (tx, rx) = mpsc::unbounded_channel();
        let coordinator = Arc::new(ApprovalCoordinator::console(Duration::from_millis(120), rx));
        let first = {
            let coordinator = Arc::clone(&coordinator);
            tokio::spawn(async move { coordinator.request("summary").await })
        };
        // Give the first prompt time to mark itself pending.
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(coordinator.request("other").await, ApprovalOutcome::Busy);
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(5), first)
                .await
                .expect("first finished")
                .expect("join"),
            ApprovalOutcome::TimedOut
        );
        // After the timeout the slot is free again.
        assert_eq!(
            prompt_with_line(&coordinator, &tx, "y").await,
            ApprovalOutcome::Approved
        );
    }

    #[tokio::test]
    async fn closed_console_input_is_unavailable() {
        let (tx, rx) = mpsc::unbounded_channel::<String>();
        drop(tx);
        let coordinator = ApprovalCoordinator::console(Duration::from_secs(5), rx);
        assert_eq!(
            coordinator.request("summary").await,
            ApprovalOutcome::Unavailable
        );
    }

    #[tokio::test]
    async fn stale_console_lines_are_discarded_before_prompting() {
        let (tx, rx) = mpsc::unbounded_channel();
        tx.send("y".to_owned()).expect("send stale");
        let coordinator = ApprovalCoordinator::console(Duration::from_millis(80), rx);
        assert_eq!(
            coordinator.request("summary").await,
            ApprovalOutcome::TimedOut
        );
    }

    #[test]
    fn pairing_summary_uses_short_client_id_and_no_secrets() {
        let summary = pairing_summary(
            "Galaxy S25 Ultra",
            "android",
            "0.1.0",
            "7a1f2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d",
            "Streaming Rig",
        );
        assert!(summary.contains("Galaxy S25 Ultra"));
        assert!(summary.contains("android"));
        assert!(summary.contains("7a1f2c3d"));
        assert!(!summary.contains("9e0f1a2b3c4d"));
    }
}
