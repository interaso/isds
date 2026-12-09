use std::fmt;

use bytes::Bytes;
use jiff::Timestamp;
use mime::Mime;

use crate::error::{Error, Result};
use crate::model::{DataBoxId, code_enum_traits, string_identifier};

/// An opaque ISDS message identifier (`dmID`).
///
/// Message IDs have no protocol-defined chronological order and must not be
/// treated as integers. `Ord` is deterministic lexicographic ordering for
/// container use only; it never represents chronology or pagination. With the
/// `serde` feature, this serializes as a string and deserialization performs the
/// same validation as [`MessageId::new`].
///
/// # Examples
///
/// ```
/// let id: isds::MessageId = "0012345".parse()?;
/// assert_eq!(id.as_str(), "0012345");
/// # Ok::<(), isds::Error>(())
/// ```
#[derive(Clone, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct MessageId(String);

impl MessageId {
    /// Creates a message ID from its exact ISDS representation.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] when the value is empty or longer than
    /// the schema's 20-character limit.
    pub fn new(value: impl Into<String>) -> Result<Self> {
        let value = value.into();
        if value.is_empty() || value.chars().count() > 20 {
            return Err(Error::invalid_input(
                "message_id",
                "message ID must contain between 1 and 20 characters",
            ));
        }
        Ok(Self(value))
    }
}

string_identifier!(MessageId);

/// Standard or large-message behavior for sending, downloading, and metadata.
///
/// Pass `Some(mode)` to force a mode, or `None` to select it automatically.
/// Returned messages use the same optional representation when ISDS supplies it
/// (the `dmVODZ` attribute).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum MessageMode {
    /// Ordinary `CreateMessage` or `MessageDownload` operations.
    Standard,
    /// Large-message (`VoDZ`) upload/creation or `BigMessageDownload` operations.
    Large,
}

/// Role of an attachment within a message (`dmFileMetaType`).
///
/// Values compare by their ISDS code, so [`AttachmentRole::new`] and parsing
/// always map known codes to named variants and `Other` holds only unknown codes.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum AttachmentRole {
    /// Main document (`main`). Every message should contain exactly one.
    Main,
    /// Ordinary enclosure (`enclosure`).
    Enclosure,
    /// Signature of another attachment (`signature`).
    Signature,
    /// Metadata attachment (`meta`).
    Meta,
    /// A code not known by this version of the crate.
    Other(String),
}

impl AttachmentRole {
    /// Converts a non-empty ISDS attachment role code into a typed value.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] when the code is empty.
    pub fn new(value: impl Into<String>) -> Result<Self> {
        let value = value.into();
        Ok(match value.as_str() {
            "" => {
                return Err(Error::invalid_input(
                    "attachment_role",
                    "attachment role must not be empty",
                ));
            }
            "main" => Self::Main,
            "enclosure" => Self::Enclosure,
            "signature" => Self::Signature,
            "meta" => Self::Meta,
            _ => Self::Other(value),
        })
    }

    /// Returns the exact ISDS code.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Main => "main",
            Self::Enclosure => "enclosure",
            Self::Signature => "signature",
            Self::Meta => "meta",
            Self::Other(value) => value,
        }
    }
}

code_enum_traits!(AttachmentRole);

/// A fully buffered message attachment (`dmFile`).
///
/// `Debug` output shows only the content length, never the content.
///
/// # Examples
///
/// ```
/// use isds::{Attachment, AttachmentRole};
///
/// let document = Attachment::main("invoice.pdf", "application/pdf".parse().unwrap(), vec![0x25, 0x50]);
/// assert_eq!(document.role(), &AttachmentRole::Main);
/// assert_eq!(document.content().len(), 2);
/// ```
#[derive(Clone, Eq, PartialEq)]
pub struct Attachment {
    description: String,
    mime_type: Mime,
    content: Bytes,
    xml_element: bool,
    role: AttachmentRole,
    guid: Option<String>,
    parent_guid: Option<String>,
    format: Option<String>,
}

impl Attachment {
    /// Creates an enclosure with binary content.
    ///
    /// `description` is the attachment's file name as shown to the recipient.
    pub fn new(description: impl Into<String>, mime_type: Mime, content: impl Into<Bytes>) -> Self {
        Self {
            description: description.into(),
            mime_type,
            content: content.into(),
            xml_element: false,
            role: AttachmentRole::Enclosure,
            guid: None,
            parent_guid: None,
            format: None,
        }
    }

    /// Creates a main-document attachment with binary content.
    pub fn main(
        description: impl Into<String>,
        mime_type: Mime,
        content: impl Into<Bytes>,
    ) -> Self {
        Self::new(description, mime_type, content).with_role(AttachmentRole::Main)
    }

    /// Creates an enclosure from the contents of an ISDS `dmXMLContent` element.
    ///
    /// When sent through this crate, the same XML bytes are encoded using the
    /// schema's equivalent `dmEncodedContent` choice.
    pub fn xml(description: impl Into<String>, mime_type: Mime, xml: impl Into<String>) -> Self {
        let mut attachment = Self::new(description, mime_type, Bytes::from(xml.into()));
        attachment.xml_element = true;
        attachment
    }

    /// Changes the attachment role.
    #[must_use]
    pub fn with_role(mut self, role: AttachmentRole) -> Self {
        self.role = role;
        self
    }

    /// Sets the optional attachment GUID (`dmFileGuid`).
    #[must_use]
    pub fn with_guid(mut self, guid: impl Into<String>) -> Self {
        self.guid = Some(guid.into());
        self
    }

    /// Sets the GUID of the attachment this one signs or belongs to (`dmUpFileGuid`).
    #[must_use]
    pub fn with_parent_guid(mut self, guid: impl Into<String>) -> Self {
        self.parent_guid = Some(guid.into());
        self
    }

    /// Sets the optional `dmFormat` value.
    ///
    /// The current ISDS schema documents this attribute as unused.
    #[must_use]
    pub fn with_format(mut self, format: impl Into<String>) -> Self {
        self.format = Some(format.into());
        self
    }

    /// Returns the attachment file name (`dmFileDescr`).
    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }

    /// Returns the declared MIME type.
    #[must_use]
    pub fn mime_type(&self) -> &Mime {
        &self.mime_type
    }

    /// Returns the decoded attachment bytes.
    #[must_use]
    pub fn content(&self) -> &Bytes {
        &self.content
    }

    /// Returns the XML source when this attachment was received as `dmXMLContent`
    /// or created with [`Attachment::xml`].
    #[must_use]
    pub fn xml_content(&self) -> Option<&str> {
        if self.xml_element {
            std::str::from_utf8(&self.content).ok()
        } else {
            None
        }
    }

    /// Returns the attachment role.
    #[must_use]
    pub fn role(&self) -> &AttachmentRole {
        &self.role
    }

    /// Returns the optional attachment GUID.
    #[must_use]
    pub fn guid(&self) -> Option<&str> {
        self.guid.as_deref()
    }

    /// Returns the optional parent attachment GUID.
    #[must_use]
    pub fn parent_guid(&self) -> Option<&str> {
        self.parent_guid.as_deref()
    }

    /// Returns the optional, currently unused `dmFormat` value.
    #[must_use]
    pub fn format(&self) -> Option<&str> {
        self.format.as_deref()
    }
}

impl fmt::Debug for Attachment {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Attachment")
            .field("description", &self.description)
            .field("mime_type", &self.mime_type)
            .field("content_length", &self.content.len())
            .field("xml_element", &self.xml_element)
            .field("role", &self.role)
            .field("guid", &self.guid)
            .field("parent_guid", &self.parent_guid)
            .field("format", &self.format)
            .finish()
    }
}

/// Optional envelope metadata shared by outgoing and returned messages.
///
/// Reference and file-identifier fields are limited to 50 characters when sending.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MessageMetadata {
    /// Sender organizational unit name (`dmSenderOrgUnit`).
    pub sender_organization_unit: Option<String>,
    /// Sender organizational unit number (`dmSenderOrgUnitNum`).
    pub sender_organization_unit_number: Option<i64>,
    /// Recipient organizational unit name (`dmRecipientOrgUnit`).
    pub recipient_organization_unit: Option<String>,
    /// Recipient organizational unit number (`dmRecipientOrgUnitNum`).
    pub recipient_organization_unit_number: Option<i64>,
    /// Informational "for the attention of" name (`dmToHands`).
    ///
    /// This is not the legal personal-delivery flag; see [`Self::personal_delivery`].
    pub for_attention_of: Option<String>,
    /// Recipient's reference number (`dmRecipientRefNumber`, "číslo jednací").
    pub recipient_reference_number: Option<String>,
    /// Sender's reference number (`dmSenderRefNumber`).
    pub sender_reference_number: Option<String>,
    /// Recipient's file identifier (`dmRecipientIdent`, "spisová značka").
    pub recipient_identification: Option<String>,
    /// Sender's file identifier (`dmSenderIdent`).
    pub sender_identification: Option<String>,
    /// Number of the law authorizing the delivery (`dmLegalTitleLaw`).
    pub legal_title_law: Option<u32>,
    /// Year of the law authorizing the delivery (`dmLegalTitleYear`).
    pub legal_title_year: Option<u16>,
    /// Section (§) of the law (`dmLegalTitleSect`).
    pub legal_title_section: Option<String>,
    /// Paragraph (odstavec) of the section (`dmLegalTitlePar`).
    pub legal_title_paragraph: Option<String>,
    /// Letter (písmeno) of the paragraph (`dmLegalTitlePoint`).
    pub legal_title_letter: Option<String>,
    /// Whether only the recipient personally may accept delivery
    /// (`dmPersonalDelivery`, "do vlastních rukou").
    pub personal_delivery: Option<bool>,
    /// Whether delivery by legal fiction is allowed (`dmAllowSubstDelivery`).
    pub allow_substitute_delivery: Option<bool>,
}

/// Controls whether the sender's identity is published to the recipient (`dmPublishOwnID`).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct PublishOwnId {
    /// Whether the sender identity is published.
    pub enabled: bool,
    /// Optional raw ISDS identification level (`IdLevel`).
    pub identification_level: Option<i64>,
}

/// A message to send with [`Client::send_message`](crate::Client::send_message).
///
/// # Examples
///
/// ```
/// use isds::{Attachment, DataBoxId, OutgoingMessage};
///
/// let mut message = OutgoingMessage::new(DataBoxId::new("n94k37v")?, "Invoice 2026/42")
///     .with_attachment(Attachment::main("invoice.pdf", "application/pdf".parse().unwrap(), vec![0x25]));
/// message.metadata.sender_reference_number = Some("2026/42".to_owned());
/// # Ok::<(), isds::Error>(())
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OutgoingMessage {
    /// Recipient data box ID.
    pub recipient: DataBoxId,
    /// Message subject (`dmAnnotation`), at most 255 characters.
    pub annotation: String,
    /// Optional envelope metadata.
    pub metadata: MessageMetadata,
    /// Whether to send the message as a public authority (`dmOVM`).
    pub public_authority_mode: Option<bool>,
    /// Optional sender-identity publication setting.
    pub publish_own_id: Option<PublishOwnId>,
    /// Optional one-character message type code (`dmType`).
    pub message_type: Option<String>,
    /// Attachments; ISDS requires at least one and permits at most 100.
    pub attachments: Vec<Attachment>,
}

impl OutgoingMessage {
    /// Creates a message with no attachments or optional metadata.
    pub fn new(recipient: DataBoxId, annotation: impl Into<String>) -> Self {
        Self {
            recipient,
            annotation: annotation.into(),
            metadata: MessageMetadata::default(),
            public_authority_mode: None,
            publish_own_id: None,
            message_type: None,
            attachments: Vec::new(),
        }
    }

    /// Appends an attachment.
    #[must_use]
    pub fn with_attachment(mut self, attachment: Attachment) -> Self {
        self.attachments.push(attachment);
        self
    }

    /// Appends an attachment in place.
    pub fn add_attachment(&mut self, attachment: Attachment) {
        self.attachments.push(attachment);
    }
}

/// Successful acknowledgement from `CreateMessage` or `CreateBigMessage`.
///
/// This confirms acceptance by ISDS, not delivery to the recipient.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct SentMessage {
    /// ID assigned by ISDS.
    pub id: MessageId,
}

/// Message state (`dmMessageStatus`).
///
/// Values compare by their numeric code, so `Unknown(1)` equals `Submitted`;
/// use [`MessageState::from_code`] to obtain the named variant.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum MessageState {
    /// Submitted (`1`).
    Submitted,
    /// Submission timestamp assigned (`2`).
    SubmissionTimestamped,
    /// Rejected by antivirus processing (`3`).
    AntivirusRejected,
    /// Placed in the recipient data box but not yet legally delivered (`4`).
    PlacedInRecipientBox,
    /// Delivered by legal fiction, ten days after placement (`5`).
    DeliveredByFiction,
    /// Delivered by an authorized login (`6`).
    DeliveredByLogin,
    /// Marked as read (`7`).
    Read,
    /// Undeliverable (`8`).
    Undeliverable,
    /// Erased from the data box (`9`).
    Erased,
    /// Stored in the Datový trezor archive (`10`).
    InDataVault,
    /// A state introduced after this crate version.
    Unknown(i32),
}

impl MessageState {
    /// Converts a numeric ISDS state code into a typed value.
    #[must_use]
    pub fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Submitted,
            2 => Self::SubmissionTimestamped,
            3 => Self::AntivirusRejected,
            4 => Self::PlacedInRecipientBox,
            5 => Self::DeliveredByFiction,
            6 => Self::DeliveredByLogin,
            7 => Self::Read,
            8 => Self::Undeliverable,
            9 => Self::Erased,
            10 => Self::InDataVault,
            code => Self::Unknown(code),
        }
    }

    /// Returns the numeric ISDS state code.
    #[must_use]
    pub fn code(self) -> i32 {
        match self {
            Self::Submitted => 1,
            Self::SubmissionTimestamped => 2,
            Self::AntivirusRejected => 3,
            Self::PlacedInRecipientBox => 4,
            Self::DeliveredByFiction => 5,
            Self::DeliveredByLogin => 6,
            Self::Read => 7,
            Self::Undeliverable => 8,
            Self::Erased => 9,
            Self::InDataVault => 10,
            Self::Unknown(code) => code,
        }
    }
}

impl PartialEq for MessageState {
    fn eq(&self, other: &Self) -> bool {
        self.code() == other.code()
    }
}

impl Eq for MessageState {}

impl std::hash::Hash for MessageState {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.code().hash(state);
    }
}

/// Query and paging parameters for sent- or received-message lists.
///
/// # Examples
///
/// ```
/// use isds::{MessageListQuery, MessageState};
///
/// let query = MessageListQuery {
///     states: Some(vec![MessageState::DeliveredByLogin, MessageState::DeliveredByFiction]),
///     limit: 100,
///     ..MessageListQuery::default()
/// };
/// assert_eq!(query.offset, 1);
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MessageListQuery {
    /// Optional lower bound on the delivery time (`dmDeliveryTime`).
    pub from: Option<Timestamp>,
    /// Optional upper bound on the delivery time (`dmDeliveryTime`).
    pub to: Option<Timestamp>,
    /// Sender or recipient organizational-unit number, depending on the operation.
    pub organization_unit_number: Option<i64>,
    /// States to include; `None` includes all states.
    pub states: Option<Vec<MessageState>>,
    /// One-based index of the first record. The default is `1`.
    pub offset: u32,
    /// Maximum number of records. The default is `1000`.
    pub limit: u32,
}

impl Default for MessageListQuery {
    fn default() -> Self {
        Self {
            from: None,
            to: None,
            organization_unit_number: None,
            states: None,
            offset: 1,
            limit: 1000,
        }
    }
}

/// The common envelope returned in lists, downloads, and delivery information.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct MessageEnvelope {
    /// Message ID.
    pub id: MessageId,
    /// Sender data box ID.
    pub sender_id: Option<DataBoxId>,
    /// Sender display name.
    pub sender_name: Option<String>,
    /// Sender address.
    pub sender_address: Option<String>,
    /// Raw sender type code (`dmSenderType`); newer fine-grained values are preserved.
    pub sender_type: i32,
    /// Recipient display name.
    pub recipient_name: Option<String>,
    /// Recipient address.
    pub recipient_address: Option<String>,
    /// Whether the recipient was ambiguous.
    pub ambiguous_recipient: Option<bool>,
    /// Recipient data box ID.
    pub recipient_id: Option<DataBoxId>,
    /// Message subject.
    pub annotation: Option<String>,
    /// Optional envelope metadata.
    pub metadata: MessageMetadata,
}

/// State and processing metadata shared by message lists, downloads, envelopes,
/// and delivery information.
///
/// Fields other than [`state`](Self::state) are `None` when ISDS does not
/// supply them for the particular operation.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct MessageStatus {
    /// Current message state.
    pub state: MessageState,
    /// Time at which the message was placed in the recipient's data box.
    pub delivery_time: Option<Timestamp>,
    /// Time of legal delivery (acceptance), if it occurred.
    pub acceptance_time: Option<Timestamp>,
    /// Total attachment size in kilobytes, rounded by ISDS.
    pub attachment_size_kb: Option<u64>,
    /// Raw one-character message type code (`dmType`).
    pub message_type: Option<String>,
    /// Standard or large-message mode (`dmVODZ`).
    pub mode: Option<MessageMode>,
    /// Number of attachments (`attsNum`).
    pub attachment_count: Option<u32>,
    /// Raw special-message flag (`specMessFlag`).
    pub special_message_flag: Option<i64>,
}

/// Hash and qualified timestamp that ISDS computes over a message.
///
/// No local cryptographic verification is performed.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct MessageIntegrity {
    /// ISDS-computed message hash.
    pub hash: MessageHash,
    /// DER-encoded qualified timestamp token, if present.
    pub qualified_timestamp: Option<Bytes>,
}

/// One entry in a sent- or received-message page.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct MessageRecord {
    /// One-based position within the whole result set, not within the page.
    pub ordinal: u32,
    /// Message envelope.
    pub envelope: MessageEnvelope,
    /// Message state and processing metadata.
    pub status: MessageStatus,
}

/// One explicitly requested page of message records.
///
/// A page shorter than [`limit`](Self::limit) is the last page.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct MessagePage {
    /// Returned records.
    pub records: Vec<MessageRecord>,
    /// One-based offset used for this page.
    pub offset: u32,
    /// Limit used for this page.
    pub limit: u32,
}

/// Base64-decoded message hash and its optional algorithm identifier.
#[derive(Clone, Eq, PartialEq)]
#[non_exhaustive]
pub struct MessageHash {
    /// Raw hash bytes.
    pub bytes: Bytes,
    /// Hash algorithm name supplied by ISDS.
    pub algorithm: Option<String>,
}

impl fmt::Debug for MessageHash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MessageHash")
            .field("length", &self.bytes.len())
            .field("algorithm", &self.algorithm)
            .finish()
    }
}

/// A downloaded received message, ordinary or large.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Message {
    /// Message envelope.
    pub envelope: MessageEnvelope,
    /// Message state and processing metadata.
    pub status: MessageStatus,
    /// ISDS-computed hash and qualified timestamp.
    pub integrity: MessageIntegrity,
    /// Decoded binary or XML attachments.
    pub attachments: Vec<Attachment>,
}

/// A received-message envelope returned by `MessageEnvelopeDownload`.
///
/// Unlike [`Message`], this result contains no attachment content.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct MessageEnvelopeDetails {
    /// Message envelope.
    pub envelope: MessageEnvelope,
    /// Message state and processing metadata.
    pub status: MessageStatus,
    /// ISDS-computed hash and qualified timestamp.
    pub integrity: MessageIntegrity,
}

/// One event in a message's delivery history.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct DeliveryEvent {
    /// Event timestamp.
    pub time: Option<Timestamp>,
    /// Human-readable event description supplied by ISDS.
    pub description: Option<String>,
}

/// Unsigned delivery information for a sent or received message.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct DeliveryInfo {
    /// Message envelope without attachments.
    pub envelope: MessageEnvelope,
    /// Message state and processing metadata.
    pub status: MessageStatus,
    /// ISDS-computed hash and qualified timestamp.
    pub integrity: MessageIntegrity,
    /// Delivery events in the order supplied by ISDS.
    pub events: Vec<DeliveryEvent>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coded_values_compare_by_wire_code() {
        assert_eq!(MessageState::Unknown(1), MessageState::Submitted);
        assert_eq!(MessageState::from_code(42).code(), 42);
        assert_eq!(
            AttachmentRole::Other("main".to_owned()),
            AttachmentRole::Main
        );
        assert_eq!(
            "signature".parse::<AttachmentRole>().unwrap(),
            AttachmentRole::Signature
        );
        assert_eq!(AttachmentRole::new("future").unwrap().to_string(), "future");
        assert!(AttachmentRole::new("").is_err());

        let states: std::collections::HashSet<_> =
            [MessageState::Unknown(1), MessageState::Submitted].into();
        assert_eq!(states.len(), 1);
    }

    #[test]
    fn message_ids_are_opaque_bounded_strings() {
        assert_eq!(MessageId::new("0001").unwrap().as_str(), "0001");
        assert!(MessageId::new("").is_err());
        assert!(MessageId::new("1".repeat(21)).is_err());
    }
}
