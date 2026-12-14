//! Errors of `sendrook-soap` and their codes.

use std::collections::BTreeMap;

/// Failure of a WSDL or envelope operation; `code()` is the stable identifier and
/// `args()` the values its localized message interpolates.
#[derive(Debug, thiserror::Error)]
pub enum SoapError {
    #[error("{location}:{line}:{column}: {message}")]
    WsdlInvalid {
        location: String,
        line: u32,
        column: u32,
        message: String,
    },
    #[error("unsupported WSDL feature {feature}")]
    WsdlUnsupported { feature: String },
    /// `bytes` is the document count when the limit is on documents.
    #[error("WSDL of {bytes} is above the limit of {max}")]
    WsdlTooLarge { bytes: u64, max: u64 },
    /// `operation` = `<service>/<port>/<operation>`.
    #[error("operation {operation} not found")]
    OperationNotFound { operation: String },
    #[error("the WSDL has no SOAP port")]
    NoSoapPort,
    /// A WSDL or schema file outside the workspace, reached through an import.
    #[error("{path} is outside the workspace")]
    PathOutside { path: String },
}

impl SoapError {
    /// The stable identifier of the error.
    pub fn code(&self) -> &'static str {
        match self {
            Self::WsdlInvalid { .. } => "soap.wsdl_invalid",
            Self::WsdlUnsupported { .. } => "soap.wsdl_unsupported",
            Self::WsdlTooLarge { .. } => "soap.wsdl_too_large",
            Self::OperationNotFound { .. } => "soap.operation_not_found",
            Self::NoSoapPort => "soap.no_soap_port",
            Self::PathOutside { .. } => "workspace.path_outside",
        }
    }

    /// Values the localized message interpolates.
    pub fn args(&self) -> BTreeMap<String, String> {
        let pairs: Vec<(&str, String)> = match self {
            Self::WsdlInvalid {
                location,
                line,
                column,
                message,
            } => vec![
                ("location", location.clone()),
                ("line", line.to_string()),
                ("column", column.to_string()),
                ("message", message.clone()),
            ],
            Self::WsdlUnsupported { feature } => vec![("feature", feature.clone())],
            Self::WsdlTooLarge { bytes, max } => {
                vec![("bytes", bytes.to_string()), ("max", max.to_string())]
            }
            Self::OperationNotFound { operation } => vec![("operation", operation.clone())],
            Self::NoSoapPort => vec![],
            Self::PathOutside { path } => vec![("path", path.clone())],
        };
        pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    }
}
