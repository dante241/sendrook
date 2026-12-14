//! Codec of dynamic messages for one method.

use bytes::{Buf, BufMut, Bytes, BytesMut};
use prost::Message as _;
use prost_reflect::{DynamicMessage, MethodDescriptor};
use sendrook_http::HttpError;

use crate::call::MAX_MESSAGE_BYTES;
use crate::error::GrpcError;

/// Length-prefixed gRPC frames: encodes requests of the method, decodes its replies.
pub struct DynamicCodec {
    method: MethodDescriptor,
    buf: BytesMut,
}

impl DynamicCodec {
    /// The codec of `method`: its input encoded, its output decoded.
    pub fn new(method: MethodDescriptor) -> DynamicCodec {
        DynamicCodec {
            method,
            buf: BytesMut::new(),
        }
    }

    /// One uncompressed frame holding `message`.
    pub fn encode(&self, message: &DynamicMessage) -> Bytes {
        let len = message.encoded_len();
        let mut frame = BytesMut::with_capacity(5 + len);
        frame.put_u8(0);
        frame.put_u32(u32::try_from(len).unwrap_or(u32::MAX));
        message
            .encode(&mut frame)
            .expect("frame has room for the message");
        frame.freeze()
    }

    /// Appends received bytes.
    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    /// The next complete reply and its size in bytes, `None` until one is buffered.
    /// A reply above [`MAX_MESSAGE_BYTES`] fails as soon as its length is known.
    pub fn decode(&mut self) -> Result<Option<(DynamicMessage, u64)>, GrpcError> {
        if self.buf.len() < 5 {
            return Ok(None);
        }
        let compressed = self.buf[0] != 0;
        let len = u32::from_be_bytes([self.buf[1], self.buf[2], self.buf[3], self.buf[4]]);
        let size = u64::from(len);
        if size > MAX_MESSAGE_BYTES {
            return Err(GrpcError::MessageTooLarge {
                bytes: size,
                max: MAX_MESSAGE_BYTES,
            });
        }
        if compressed {
            return Err(protocol("compressed message without grpc-encoding"));
        }
        if self.buf.len() < 5 + len as usize {
            return Ok(None);
        }
        self.buf.advance(5);
        let payload = self.buf.split_to(len as usize);
        let message = DynamicMessage::decode(self.method.output(), payload.freeze())
            .map_err(|e| protocol(&format!("invalid reply message: {e}")))?;
        Ok(Some((message, size)))
    }
}

/// A malformed exchange with the server.
pub(crate) fn protocol(reason: &str) -> GrpcError {
    GrpcError::Http(HttpError::Protocol(reason.to_owned()))
}
