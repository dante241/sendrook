//! Descriptors from gRPC server reflection (v1, then v1alpha).

use std::collections::{BTreeMap, BTreeSet};

use prost::Message as _;
use prost_reflect::DescriptorPool;
use prost_types::FileDescriptorProto;
use tonic::Code;
use tonic::metadata::MetadataMap;

use crate::channel::{self, Channel};
use crate::codec::protocol;
use crate::error::GrpcError;

/// What one reflection protocol yielded.
enum Fetched {
    Files(Vec<FileDescriptorProto>),
    /// The server refused the protocol with this status.
    Refused(tonic::Status),
}

/// Asks for the services, then the file of each service and every file it depends on,
/// on one stream. Each version of the protocol is its own generated module.
macro_rules! fetch_files {
    ($version:ident, $channel:expr, $metadata:expr) => {{
        use tonic_reflection::pb::$version::ServerReflectionRequest;
        use tonic_reflection::pb::$version::server_reflection_client::ServerReflectionClient;
        use tonic_reflection::pb::$version::server_reflection_request::MessageRequest;
        use tonic_reflection::pb::$version::server_reflection_response::MessageResponse;

        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let send = |request: MessageRequest| {
            let _ = tx.send(ServerReflectionRequest {
                host: String::new(),
                message_request: Some(request),
            });
        };
        send(MessageRequest::ListServices(String::new()));
        let mut request = tonic::Request::new(
            tonic::codegen::tokio_stream::wrappers::UnboundedReceiverStream::new(rx),
        );
        *request.metadata_mut() = $metadata;
        let mut client = ServerReflectionClient::new($channel);
        match client.server_reflection_info(request).await {
            Err(status) => Ok::<_, GrpcError>(Fetched::Refused(status)),
            Ok(response) => 'read: {
                let mut responses = response.into_inner();
                let mut files: BTreeMap<String, FileDescriptorProto> = BTreeMap::new();
                let mut asked: BTreeSet<String> = BTreeSet::new();
                let mut pending = 1usize;
                let mut answered = false;
                while pending > 0 {
                    let response = match responses.message().await {
                        Ok(Some(response)) => response,
                        Ok(None) => return Err(protocol("reflection stream ended early")),
                        // Headers first, then the refusal in the trailers.
                        Err(status) if !answered && status.code() == Code::Unimplemented => {
                            break 'read Ok(Fetched::Refused(status));
                        }
                        Err(status) => return Err(status_error(status)),
                    };
                    answered = true;
                    pending -= 1;
                    match response.message_response {
                        Some(MessageResponse::ListServicesResponse(list)) => {
                            for service in list.service {
                                if !service.name.starts_with("grpc.reflection.") {
                                    send(MessageRequest::FileContainingSymbol(service.name));
                                    pending += 1;
                                }
                            }
                        }
                        Some(MessageResponse::FileDescriptorResponse(found)) => {
                            let mut dependencies = Vec::new();
                            for bytes in found.file_descriptor_proto {
                                let file = FileDescriptorProto::decode(bytes.as_slice())
                                    .map_err(|e| protocol(&format!("reflection file: {e}")))?;
                                asked.insert(file.name().to_owned());
                                dependencies.extend(file.dependency.iter().cloned());
                                files.insert(file.name().to_owned(), file);
                            }
                            for dependency in dependencies {
                                if asked.insert(dependency.clone()) {
                                    send(MessageRequest::FileByFilename(dependency));
                                    pending += 1;
                                }
                            }
                        }
                        Some(MessageResponse::ErrorResponse(error)) => {
                            return Err(protocol(&format!(
                                "reflection error {}: {}",
                                error.error_code, error.error_message
                            )));
                        }
                        _ => {}
                    }
                }
                Ok(Fetched::Files(files.into_values().collect()))
            }
        }
    }};
}

/// Descriptors of every service the server lists, with their dependencies. Tries
/// reflection v1, then v1alpha when v1 is `UNIMPLEMENTED`.
pub async fn fetch(
    channel: &Channel,
    metadata: &[(String, String)],
) -> Result<DescriptorPool, GrpcError> {
    let headers = channel::metadata(metadata)?;
    let mut fetched = fetch_files!(
        v1,
        channel.clone(),
        MetadataMap::from_headers(headers.clone())
    )?;
    if let Fetched::Refused(status) = &fetched
        && status.code() == Code::Unimplemented
    {
        fetched = fetch_files!(v1alpha, channel.clone(), MetadataMap::from_headers(headers))?;
    }
    let files = match fetched {
        Fetched::Files(files) => files,
        Fetched::Refused(status) => {
            return Err(GrpcError::ReflectionUnavailable {
                status: (status.code() as i32).to_string(),
            });
        }
    };
    let mut pool = DescriptorPool::new();
    pool.add_file_descriptor_protos(files)
        .map_err(|e| protocol(&format!("reflection descriptors: {e}")))?;
    Ok(pool)
}

fn status_error(status: tonic::Status) -> GrpcError {
    protocol(&format!(
        "reflection stream: {} {}",
        status.code(),
        status.message()
    ))
}

#[cfg(test)]
#[path = "reflection/tests.rs"]
mod tests;
