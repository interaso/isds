//! Request encoding and response decoding for ISDS SOAP operations.
//!
//! Modules map to groups of ISDS operations; `soap` and `xml` contain the
//! shared envelope and XML helpers.

pub(crate) mod credit;
pub(crate) mod data_box;
pub(crate) mod large_message;
pub(crate) mod message_common;
pub(crate) mod message_download;
pub(crate) mod message_info;
pub(crate) mod message_send;
pub(crate) mod soap;
pub(crate) mod xml;

/// Namespace of all ISDS operation elements.
pub(crate) const ISDS_NS: &str = "http://isds.czechpoint.cz/v20";
