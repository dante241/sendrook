//! Services and methods of a descriptor pool.

use prost_reflect::DescriptorPool;
use sendrook_model::{GrpcMethodInfo, GrpcMethodKind, GrpcServiceInfo};

/// Services sorted by full name, methods in declaration order; reflection services are left out.
pub fn services(pool: &DescriptorPool) -> Vec<GrpcServiceInfo> {
    let mut services: Vec<GrpcServiceInfo> = pool
        .services()
        .filter(|service| !service.full_name().starts_with("grpc.reflection."))
        .map(|service| GrpcServiceInfo {
            name: service.full_name().to_owned(),
            methods: service
                .methods()
                .map(|method| GrpcMethodInfo {
                    name: method.name().to_owned(),
                    path: format!("{}/{}", service.full_name(), method.name()),
                    kind: match (method.is_client_streaming(), method.is_server_streaming()) {
                        (false, false) => GrpcMethodKind::Unary,
                        (false, true) => GrpcMethodKind::Server,
                        (true, false) => GrpcMethodKind::Client,
                        (true, true) => GrpcMethodKind::Bidi,
                    },
                    input: method.input().full_name().to_owned(),
                    output: method.output().full_name().to_owned(),
                })
                .collect(),
        })
        .collect();
    services.sort_by(|a, b| a.name.cmp(&b.name));
    services
}

#[cfg(test)]
#[path = "services/tests.rs"]
mod tests;
