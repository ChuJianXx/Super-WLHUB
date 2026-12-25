//! Acknowledgement state machine for receiver image programming.
//!
//! Mirrors the official HUB's `retrySetGetWithDelay` polling/resend cadence,
//! but treats exhaustion as an error instead of silently continuing to the
//! next Flash chunk. Transport and waiting are injected so failure modes can
//! be exercised without opening a HID device.

use std::fmt::Debug;

pub const STATUS_COMPLETE: u8 = 0xA1;
/// Receiver returns 0xA3 transiently while LCD/Flash transitions settle.
pub const STATUS_NOT_READY: u8 = 0xA3;
/// Official `retrySetGetWithDelay` returns early on 0x02, but callers which
/// require a result still test for A1. It is therefore not terminal success.
pub const STATUS_EARLY_RETURN: u8 = 0x02;
pub const PROGRAM_REPLY_DELAY_MS: u64 = 10;
/// `getImageToFw` (cmd 0x80) flushes the pending image page and reads it back.
pub const FLUSH_READ_REPLY_DELAY_MS: u64 = 30;
pub const COMMAND_GAP_MS: u64 = 50;
pub const BUSY_RESEND_ATTEMPTS: u8 = 5;
pub const BUSY_POLL_ATTEMPTS: u8 = 30;
pub const A3_RETRY_DELAY_MS: u64 = 60;
pub const A3_RESEND_ATTEMPTS: u8 = 8;
pub const MAX_TOTAL_RESENDS: u8 = 10;

#[derive(Debug, PartialEq, Eq)]
pub enum ReceiverCompletionError<E> {
    Transport(E),
    NotAcknowledged { last_status: Option<u8>, delay_ms: u64 },
}

/// Read the status byte without accepting an unrelated `A1` in payload data.
/// HID responses are observed either status-first, behind one report-ID zero,
/// or behind two leading zero bytes depending on the transport/provider.
pub fn receiver_status(raw: &[u8]) -> Option<u8> {
    let status = |value: u8| (0xA0..=0xA4).contains(&value) || value == STATUS_EARLY_RETURN;
    let first = *raw.first()?;
    if status(first) {
        return Some(first);
    }
    if first != 0 {
        return None;
    }
    let second = *raw.get(1)?;
    if status(second) {
        return Some(second);
    }
    if second == 0 {
        return raw.get(2).copied().filter(|value| status(*value));
    }
    None
}

pub fn is_complete(status: Option<u8>) -> bool {
    status == Some(STATUS_COMPLETE)
}

/// Poll or resend until an acknowledgement is terminal.
///
/// `status` is the response already read after the initial request.
/// The official flow resends immediately for statuses above A1, polls up to
/// 30 times for statuses below A1, then resends; that outer cycle repeats at
/// most five times. We additionally require terminal success before returning.
pub fn retry_receiver_completion<E>(
    request: &[u8; 64],
    mut status: Option<u8>,
    mut send: impl FnMut(&[u8; 64]) -> Result<(), E>,
    mut receive: impl FnMut() -> Result<Option<u8>, E>,
    mut wait: impl FnMut(u64),
    delay_ms: u64,
) -> Result<(), ReceiverCompletionError<E>> {
    if is_complete(status) {
        return Ok(());
    }
    let mut a3_resends = 0u8;
    let mut busy_resends = 0u8;
    let mut total_resends = 0u8;
    loop {
        if status == Some(STATUS_NOT_READY) {
            if a3_resends >= A3_RESEND_ATTEMPTS || total_resends >= MAX_TOTAL_RESENDS {
                break;
            }
            a3_resends += 1;
            let base_delay = delay_ms.max(A3_RETRY_DELAY_MS);
            wait(base_delay.saturating_mul(u64::from(a3_resends)));
            // Poll once after backoff before resending to avoid double-executing non-idempotent commands.
            status = receive().map_err(ReceiverCompletionError::Transport)?;
            if is_complete(status) {
                return Ok(());
            }
            if status != Some(STATUS_NOT_READY) {
                continue;
            }
            total_resends += 1;
            send(request).map_err(ReceiverCompletionError::Transport)?;
            wait(base_delay);
            status = receive().map_err(ReceiverCompletionError::Transport)?;
            if is_complete(status) {
                return Ok(());
            }
            continue;
        }
        if busy_resends >= BUSY_RESEND_ATTEMPTS || total_resends >= MAX_TOTAL_RESENDS {
            break;
        }
        if status.is_some_and(|value| value > STATUS_COMPLETE) {
            busy_resends += 1;
            total_resends += 1;
            wait(delay_ms);
            send(request).map_err(ReceiverCompletionError::Transport)?;
            wait(delay_ms);
            status = receive().map_err(ReceiverCompletionError::Transport)?;
            if is_complete(status) {
                return Ok(());
            }
        } else {
            for _ in 0..BUSY_POLL_ATTEMPTS {
                wait(delay_ms);
                status = receive().map_err(ReceiverCompletionError::Transport)?;
                if is_complete(status) || status == Some(STATUS_NOT_READY) {
                    break;
                }
            }
            if is_complete(status) {
                return Ok(());
            }
            if status == Some(STATUS_NOT_READY) {
                busy_resends += 1;
                total_resends += 1;
                continue;
            }
            busy_resends += 1;
            total_resends += 1;
            wait(delay_ms);
            send(request).map_err(ReceiverCompletionError::Transport)?;
            wait(delay_ms);
            status = receive().map_err(ReceiverCompletionError::Transport)?;
            if is_complete(status) {
                return Ok(());
            }
        }
    }
    Err(ReceiverCompletionError::NotAcknowledged { last_status: status, delay_ms })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(status: u8) -> [u8; 65] {
        let mut raw = [0u8; 65];
        raw[1] = status;
        raw
    }

    #[test]
    fn accepts_only_a_real_status_byte() {
        assert_eq!(receiver_status(&response(0xA1)), Some(0xA1));
        assert_eq!(receiver_status(&response(0xA0)), Some(0xA0));
        assert_eq!(receiver_status(&[STATUS_COMPLETE; 64]), Some(STATUS_COMPLETE));
        assert_eq!(receiver_status(&[0, 0, 0xA0]), Some(0xA0));
        // Same byte buried in payload data is not an acknowledgement.
        assert_eq!(receiver_status(&[0x22, 0xA1, 0, 0, 0, 0]), None);
        assert_eq!(receiver_status(&[0x33, 0, 0xA1]), None);
        assert_eq!(receiver_status(&[]), None);
    }

    #[test]
    fn delay_constants_match_official_image_transaction() {
        // index-vmVmqQk-.js: programByDataParamsForImage -> retry delay 10,
        // getImageToFw -> commonDelay/retry 30, UI gap around getImageToFw 50.
        assert_eq!(PROGRAM_REPLY_DELAY_MS, 10);
        assert_eq!(FLUSH_READ_REPLY_DELAY_MS, 30);
        assert_eq!(COMMAND_GAP_MS, 50);
    }

    #[test]
    fn a1_success_returns_without_waiting_or_resending() {
        let mut sends = 0;
        let mut receives = 0;
        let mut waits = vec![];
        let result = retry_receiver_completion(
            &[0u8; 64],
            Some(STATUS_COMPLETE),
            |_| -> Result<(), ()> { sends += 1; Ok(()) },
            || -> Result<Option<u8>, ()> { receives += 1; Ok(Some(0xA1)) },
            |ms| waits.push(ms),
            PROGRAM_REPLY_DELAY_MS,
        );
        assert_eq!(result, Ok(()));
        assert_eq!((sends, receives, waits.len()), (0, 0, 0));
    }

    #[test]
    fn status_02_is_early_return_not_completion() {
        assert!(!is_complete(Some(STATUS_EARLY_RETURN)));
        let script = [Some(0), Some(STATUS_EARLY_RETURN), Some(STATUS_COMPLETE)];
        let mut index = 0;
        let mut sends = 0;
        let mut waits = vec![];
        let result = retry_receiver_completion(
            &[0u8; 64],
            Some(STATUS_EARLY_RETURN),
            |_| -> Result<(), ()> { sends += 1; Ok(()) },
            || -> Result<Option<u8>, ()> { let value = script[index]; index += 1; Ok(value) },
            |ms| waits.push(ms),
            PROGRAM_REPLY_DELAY_MS,
        );
        assert_eq!(result, Ok(()));
        assert_eq!(sends, 0);
        assert_eq!(waits, vec![10, 10, 10]);
    }

    #[test]
    fn zero_busy_polls_at_exact_delay_until_complete() {
        let script = [Some(0xA0), Some(0), Some(0xA0), Some(0xA1)];
        let mut index = 0;
        let mut sends = 0;
        let mut waits = vec![];
        let result = retry_receiver_completion(
            &[0u8; 64],
            Some(0xA0),
            |_| -> Result<(), ()> { sends += 1; Ok(()) },
            || -> Result<Option<u8>, ()> { let value = script[index]; index += 1; Ok(value) },
            |ms| waits.push(ms),
            FLUSH_READ_REPLY_DELAY_MS,
        );
        assert_eq!(result, Ok(()));
        assert_eq!(sends, 0);
        assert_eq!(waits, vec![30, 30, 30, 30]);
    }

    #[test]
    fn busy_above_a1_waits_resends_and_waits_before_reading() {
        let mut sends = 0;
        let mut receives = 0;
        let mut waits = vec![];
        let result = retry_receiver_completion(
            &[7u8; 64],
            Some(0xA4),
            |request| -> Result<(), ()> { assert_eq!(request, &[7u8; 64]); sends += 1; Ok(()) },
            || -> Result<Option<u8>, ()> { receives += 1; Ok(Some(0xA1)) },
            |ms| waits.push(ms),
            PROGRAM_REPLY_DELAY_MS,
        );
        assert_eq!(result, Ok(()));
        assert_eq!((sends, receives), (1, 1));
        assert_eq!(waits, vec![10, 10]);
    }

    #[test]
    fn incomplete_polling_cycle_resends_once_then_accepts() {
        let mut statuses = vec![Some(0xA0); 30];
        statuses.extend([Some(0xA1)]);
        let mut iter = statuses.into_iter();
        let mut sends = 0;
        let mut waits = 0;
        let result = retry_receiver_completion(
            &[0u8; 64],
            Some(0),
            |_| -> Result<(), ()> { sends += 1; Ok(()) },
            || -> Result<Option<u8>, ()> { Ok(iter.next().flatten()) },
            |_| waits += 1,
            PROGRAM_REPLY_DELAY_MS,
        );
        assert_eq!(result, Ok(()));
        assert_eq!(sends, 1);
        // 30 polls + sleep/send/sleep around the resend = 32 waits.
        assert_eq!(waits, 32);
    }

    #[test]
    fn exhausted_busy_cycles_surface_error_instead_of_false_success() {
        let mut sends = 0;
        let result = retry_receiver_completion(
            &[0u8; 64],
            Some(0xA4),
            |_| -> Result<(), ()> { sends += 1; Ok(()) },
            || -> Result<Option<u8>, ()> { Ok(Some(0xA4)) },
            |_| {},
            PROGRAM_REPLY_DELAY_MS,
        );
        assert_eq!(sends, 5);
        assert_eq!(result, Err(ReceiverCompletionError::NotAcknowledged { last_status: Some(0xA4), delay_ms: 10 }));
    }

    #[test]
    fn exhausted_low_status_polling_surface_error() {
        let mut sends = 0;
        let mut receives = 0;
        let result = retry_receiver_completion(
            &[0u8; 64],
            Some(0xA0),
            |_| -> Result<(), ()> { sends += 1; Ok(()) },
            || -> Result<Option<u8>, ()> { receives += 1; Ok(Some(0xA0)) },
            |_| {},
            FLUSH_READ_REPLY_DELAY_MS,
        );
        assert_eq!(sends, 5);
        assert_eq!(receives, 5 * 31);
        assert!(matches!(result, Err(ReceiverCompletionError::NotAcknowledged { last_status: Some(0xA0), .. })));
    }

    #[test]
    fn transport_error_is_propagated_without_retrying() {
        let result = retry_receiver_completion(
            &[0u8; 64],
            Some(0xA4),
            |_| Err("send-offline"),
            || -> Result<Option<u8>, &'static str> { Ok(Some(0xA1)) },
            |_| {},
            10,
        );
        assert_eq!(result, Err(ReceiverCompletionError::Transport("send-offline")));
        let result = retry_receiver_completion(
            &[0u8; 64],
            Some(0xA0),
            |_| -> Result<(), &'static str> { Ok(()) },
            || Err("recv-unplugged"),
            |_| {},
            30,
        );
        assert_eq!(result, Err(ReceiverCompletionError::Transport("recv-unplugged")));
    }

    #[test]
    fn a3_recovers_on_poll_without_resending() {
        let mut sends = 0;
        let mut waits = vec![];
        let result = retry_receiver_completion(
            &[0u8; 64],
            Some(STATUS_NOT_READY),
            |_| -> Result<(), ()> { sends += 1; Ok(()) },
            || -> Result<Option<u8>, ()> { Ok(Some(STATUS_COMPLETE)) },
            |ms| waits.push(ms),
            PROGRAM_REPLY_DELAY_MS,
        );
        assert_eq!(result, Ok(()));
        assert_eq!(sends, 0);
        assert_eq!(waits, vec![60]);
    }

    #[test]
    fn a3_not_ready_uses_extended_backoff_and_recovers() {
        let script = [
            Some(STATUS_NOT_READY),
            Some(STATUS_NOT_READY),
            Some(STATUS_NOT_READY),
            Some(STATUS_COMPLETE),
        ];
        let mut index = 0;
        let mut sends = 0;
        let mut waits = vec![];
        let result = retry_receiver_completion(
            &[0u8; 64],
            Some(STATUS_NOT_READY),
            |_| -> Result<(), ()> { sends += 1; Ok(()) },
            || -> Result<Option<u8>, ()> { let value = script[index]; index += 1; Ok(value) },
            |ms| waits.push(ms),
            PROGRAM_REPLY_DELAY_MS,
        );
        assert_eq!(result, Ok(()));
        assert_eq!(sends, 2);
        assert_eq!(waits, vec![60, 60, 120, 60]);
    }

    #[test]
    fn exhausted_a3_returns_not_acknowledged_after_bounded_resends() {
        let mut sends = 0;
        let result = retry_receiver_completion(
            &[0u8; 64],
            Some(STATUS_NOT_READY),
            |_| -> Result<(), ()> { sends += 1; Ok(()) },
            || -> Result<Option<u8>, ()> { Ok(Some(STATUS_NOT_READY)) },
            |_| {},
            PROGRAM_REPLY_DELAY_MS,
        );
        assert_eq!(sends, usize::from(A3_RESEND_ATTEMPTS));
        assert_eq!(
            result,
            Err(ReceiverCompletionError::NotAcknowledged {
                last_status: Some(STATUS_NOT_READY),
                delay_ms: PROGRAM_REPLY_DELAY_MS,
            })
        );
    }
}
