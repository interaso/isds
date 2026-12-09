//! Asynchronous client for the Czech data box system ISDS
//! (Informační systém datových schránek, "datové schránky").
//!
//! The crate wraps the official ISDS SOAP web services for username/password
//! accounts: data box lookup, credit information, sending and receiving
//! standard and large (`VoDZ`) messages, delivery information, and marking
//! messages as read. It talks to the fixed `datovka.gov.cz` (production) or
//! `datovka-test.gov.cz` (test) endpoints selected by [`Environment`].
//!
//! # Getting started
//!
//! Build a [`Client`] with [`Client::builder`]. Construction performs no network
//! request; requests need a Tokio runtime.
//!
//! ```no_run
//! use isds::{Attachment, Client, Credentials, DataBoxId, Environment, OutgoingMessage};
//!
//! # async fn example() -> isds::Result<()> {
//! let client = Client::builder(Environment::Test)
//!     .credentials(Credentials::new("username", "password"))
//!     .build()?;
//!
//! let recipient = DataBoxId::new("n94k37v")?;
//! let message = OutgoingMessage::new(recipient, "Synthetic example").with_attachment(
//!     Attachment::main("document.txt", isds::mime::TEXT_PLAIN, "Hello, ISDS"),
//! );
//! // Acceptance by ISDS is not the same as delivery to the recipient.
//! let sent = client.send_message(&message, None).await?;
//! let delivery = client.delivery_info(&sent.id).await?;
//! println!("message {} is in state {:?}", sent.id, delivery.status.state);
//! # Ok(())
//! # }
//! ```
//!
//! # Operations
//!
//! | Method | ISDS operation |
//! | --- | --- |
//! | [`Client::owner_info`] | `GetOwnerInfoFromLogin2` |
//! | [`Client::check_data_box`] | `CheckDataBox` |
//! | [`Client::find_data_boxes`], [`Client::find_data_box`] | `FindDataBox2` |
//! | [`Client::credit_info`] | `DataBoxCreditInfo` |
//! | [`Client::send_message`] | `CreateMessage`, or `UploadAttachment` + `CreateBigMessage` |
//! | [`Client::list_sent_messages`] | `GetListOfSentMessages` |
//! | [`Client::list_received_messages`] | `GetListOfReceivedMessages` |
//! | [`Client::download_message`] | `MessageDownload` or `BigMessageDownload` |
//! | [`Client::download_message_envelope`] | `MessageEnvelopeDownload` |
//! | [`Client::delivery_info`] | `GetDeliveryInfo` |
//! | [`Client::mark_message_read`] | `MarkMessageAsDownloaded` |
//!
//! # Legal effects and safe processing
//!
//! [`Client::list_received_messages`] can trigger **legal delivery by login**.
//! A safe inbox workflow lists received messages, downloads each one, durably
//! stores it, and only then calls [`Client::mark_message_read`]. No operation
//! is ever retried automatically: a transport failure while sending has an
//! ambiguous outcome, so reconcile with [`Client::list_sent_messages`] before
//! sending again.
//!
//! # Errors
//!
//! All operations return [`Error`]. ISDS status codes are available through
//! [`ServiceError`]; [`ServiceError::kind`] classifies the codes applications
//! typically handle:
//!
//! ```
//! use isds::{Error, ServiceErrorKind};
//!
//! fn should_retry_later(error: &Error) -> bool {
//!     matches!(
//!         error,
//!         Error::Service(status) if matches!(
//!             status.kind(),
//!             ServiceErrorKind::MessageNotDownloadable | ServiceErrorKind::DeliveryInProgress
//!         )
//!     )
//! }
//! ```
//!
//! # Features
//!
//! | Feature | Effect |
//! | --- | --- |
//! | `serde` | `Serialize`/`Deserialize` for [`MessageId`] and [`DataBoxId`] as validated strings |
//! | `tracing` | Debug-level `isds.request` spans without credentials, IDs, or content |
//!
//! Types from [`jiff`], [`bytes`], and [`mime`] appear in the public API and are
//! re-exported so applications can use matching versions.

#![cfg_attr(docsrs, feature(doc_cfg))]

mod client;
mod error;
mod model;
mod wire;

pub use client::{Client, ClientBuilder, Credentials, Environment};
pub use error::{Error, Result, ServiceError, ServiceErrorKind};
pub use model::{
    Attachment, AttachmentRole, CreditEvent, CreditEventDetails, CreditInfo, CreditQuery, DataBox,
    DataBoxId, DataBoxSearchResult, DataBoxState, DataBoxType, DataVaultChange, DeliveryEvent,
    DeliveryInfo, Message, MessageEnvelope, MessageEnvelopeDetails, MessageHash, MessageId,
    MessageIntegrity, MessageListQuery, MessageMetadata, MessageMode, MessagePage, MessageRecord,
    MessageState, MessageStatus, OutgoingMessage, PublishOwnId, SentMessage,
};
pub use {bytes, jiff, mime};

/// Compiles the README's Rust examples as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;
