//! Bounded, length-prefixed JSON framing over QUIC streams.
//!
//! Wire format (owned by [`streamdeck_protocol::wire`]): a `u32` big-endian
//! payload length followed by UTF-8 JSON. The protocol crate performs all
//! validation and (de)serialization; this module only moves bytes over QUIC and
//! maps stream termination to [`TransportError`].
//!
//! Framing is stream-oriented: one frame may span multiple QUIC packets and
//! one QUIC packet may carry many frames. The 4-byte prefix read is incremental
//! so a clean stream FIN at a frame boundary is reported as `Ok(None)`, while a
//! FIN in the middle of a prefix or payload is reported as
//! [`TransportError::TruncatedFrame`].

use quinn::{Connection, ReadExactError, RecvStream, SendStream};
use serde::{Serialize, de::DeserializeOwned};
use streamdeck_protocol::wire::{decode_payload, encode_frame, validate_frame_length};

use crate::TransportError;
use crate::config::{PRIORITY_CONTROL, PRIORITY_EVENT};

/// Write one length-prefixed JSON frame to `send`.
///
/// The frame is fully validated and encoded before any bytes are written, so a
/// serialization or size error cannot leave a partial frame on the stream.
///
/// # Errors
///
/// Returns [`TransportError::Frame`] if the value cannot be serialized or its
/// payload is empty/oversized, and [`TransportError::Write`] if QUIC rejects
/// the write.
pub async fn write_frame<T: Serialize>(
    send: &mut SendStream,
    value: &T,
) -> Result<(), TransportError> {
    let frame = encode_frame(value)?;
    send.write_all(&frame).await?;
    Ok(())
}

/// Read one length-prefixed JSON frame from `recv`.
///
/// Returns `Ok(None)` when the peer cleanly finished the stream at a frame
/// boundary. A stream that ends after a partial prefix or payload yields
/// [`TransportError::TruncatedFrame`]; an invalid length yields
/// [`TransportError::Frame`] before any payload buffer is allocated.
///
/// # Errors
///
/// Returns [`TransportError::Read`] for QUIC read failures,
/// [`TransportError::TruncatedFrame`] for mid-frame EOF, and
/// [`TransportError::Frame`] for malformed lengths or JSON payloads.
pub async fn read_frame<T: DeserializeOwned>(
    recv: &mut RecvStream,
) -> Result<Option<T>, TransportError> {
    let mut prefix = [0u8; 4];
    let mut filled = 0usize;
    while filled < prefix.len() {
        match recv.read(&mut prefix[filled..]).await? {
            None => {
                return if filled == 0 {
                    Ok(None)
                } else {
                    Err(TransportError::TruncatedFrame {
                        expected: prefix.len(),
                        actual: filled,
                    })
                };
            }
            // A zero-byte read is not expected for a non-empty buffer; loop
            // again defensively without consuming the prefix.
            Some(0) => {}
            Some(read) => filled += read,
        }
    }

    let declared = usize::try_from(u32::from_be_bytes(prefix)).unwrap_or(usize::MAX);
    validate_frame_length(declared)?;

    let mut payload = vec![0u8; declared];
    match recv.read_exact(&mut payload).await {
        Ok(()) => {}
        Err(ReadExactError::FinishedEarly(read)) => {
            return Err(TransportError::TruncatedFrame {
                expected: declared,
                actual: read,
            });
        }
        Err(ReadExactError::ReadError(err)) => return Err(TransportError::Read(err)),
    }

    Ok(Some(decode_payload(&payload)?))
}

/// Open the client-initiated bidirectional control stream.
///
/// The control stream carries `RequestFrame`/`ReplyFrame` messages and is
/// given [`PRIORITY_CONTROL`] so interactive requests precede bulk data.
///
/// # Errors
///
/// Returns [`TransportError::Connection`] if the connection is closed and
/// [`TransportError::ClosedStream`] if the stream cannot be prioritized.
pub async fn open_control_stream(
    conn: &Connection,
) -> Result<(SendStream, RecvStream), TransportError> {
    let (send, recv) = conn.open_bi().await?;
    set_stream_priority(&send, PRIORITY_CONTROL)?;
    Ok((send, recv))
}

/// Accept the client-initiated bidirectional control stream on the server.
///
/// # Errors
///
/// Returns [`TransportError::Connection`] if the connection is closed and
/// [`TransportError::ClosedStream`] if the stream cannot be prioritized.
pub async fn accept_control_stream(
    conn: &Connection,
) -> Result<(SendStream, RecvStream), TransportError> {
    let (send, recv) = conn.accept_bi().await?;
    set_stream_priority(&send, PRIORITY_CONTROL)?;
    Ok((send, recv))
}

/// Open the server-initiated unidirectional event stream.
///
/// The server writes `ServerEvent` frames; the client reads them in order.
///
/// # Errors
///
/// Returns [`TransportError::Connection`] if the connection is closed and
/// [`TransportError::ClosedStream`] if the stream cannot be prioritized.
pub async fn open_event_stream(conn: &Connection) -> Result<SendStream, TransportError> {
    let send = conn.open_uni().await?;
    set_stream_priority(&send, PRIORITY_EVENT)?;
    Ok(send)
}

/// Accept the server-initiated unidirectional event stream on the client.
///
/// # Errors
///
/// Returns [`TransportError::Connection`] if the connection is closed.
pub async fn accept_event_stream(conn: &Connection) -> Result<RecvStream, TransportError> {
    Ok(conn.accept_uni().await?)
}

/// Set the send priority of a QUIC stream (higher priorities are scheduled
/// first).
///
/// Use [`PRIORITY_CONTROL`], [`PRIORITY_EVENT`], and
/// [`PRIORITY_BULK`](crate::PRIORITY_BULK) for the
/// three traffic classes. Changing priority is advisory and takes effect for
/// data not yet transmitted.
///
/// # Errors
///
/// Returns [`TransportError::ClosedStream`] if the stream is already closed.
pub fn set_stream_priority(send: &SendStream, priority: i32) -> Result<(), TransportError> {
    send.set_priority(priority)?;
    Ok(())
}
