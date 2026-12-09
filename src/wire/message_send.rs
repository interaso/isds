use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use quick_xml::events::BytesText;
use roxmltree::Node;

use crate::error::{Error, Result};
use crate::model::{Attachment, OutgoingMessage, SentMessage};
use crate::wire::message_common;
use crate::wire::soap::{self, SoapVersion};
use crate::wire::xml::{self, XmlResult, XmlWriter, nillable_text_element, nillable_value};

const MAX_ATTACHMENTS: usize = 100;
const MAX_ANNOTATION_CHARS: usize = 255;
const MAX_REFERENCE_CHARS: usize = 50;

pub(crate) fn create_message_request(message: &OutgoingMessage) -> Result<Vec<u8>> {
    validate_outgoing(message)?;
    Ok(soap::request(
        SoapVersion::Soap11,
        "CreateMessage",
        |writer| {
            write_envelope(writer, message)?;
            write_files(writer, &message.attachments)
        },
    ))
}

/// Decodes `CreateMessageResponse` and `CreateBigMessageResponse`.
pub(crate) fn decode_create_message(response: Node<'_, '_>) -> Result<SentMessage> {
    soap::status(response, "dm")?.into_result()?;
    Ok(SentMessage {
        id: message_common::message_id(xml::required_text(response, "dmID")?)?,
    })
}

/// Checks the limits that ISDS would otherwise reject after upload.
pub(crate) fn validate_outgoing(message: &OutgoingMessage) -> Result<()> {
    if message.attachments.is_empty() {
        return Err(Error::invalid_input(
            "attachments",
            "a message requires at least one attachment",
        ));
    }
    if message.attachments.len() > MAX_ATTACHMENTS {
        return Err(Error::invalid_input(
            "attachments",
            "a message cannot contain more than 100 attachments",
        ));
    }
    for attachment in &message.attachments {
        validate_attachment_role(attachment)?;
    }
    validate_length(
        Some(&message.annotation),
        "annotation",
        MAX_ANNOTATION_CHARS,
    )?;
    let metadata = &message.metadata;
    for (value, field) in [
        (
            &metadata.recipient_reference_number,
            "recipient_reference_number",
        ),
        (&metadata.sender_reference_number, "sender_reference_number"),
        (
            &metadata.recipient_identification,
            "recipient_identification",
        ),
        (&metadata.sender_identification, "sender_identification"),
    ] {
        validate_length(value.as_deref(), field, MAX_REFERENCE_CHARS)?;
    }
    if message
        .message_type
        .as_deref()
        .is_some_and(|value| value.chars().count() != 1)
    {
        return Err(Error::invalid_input(
            "message_type",
            "message type must contain exactly one character",
        ));
    }
    Ok(())
}

pub(crate) fn validate_attachment_role(attachment: &Attachment) -> Result<()> {
    if attachment.role().as_str().is_empty() {
        return Err(Error::invalid_input(
            "attachments",
            "attachment role must not be empty",
        ));
    }
    Ok(())
}

fn validate_length(value: Option<&str>, field: &'static str, maximum: usize) -> Result<()> {
    if value.is_some_and(|value| value.chars().count() > maximum) {
        return Err(Error::invalid_input(
            field,
            format!("value must not exceed {maximum} characters"),
        ));
    }
    Ok(())
}

/// Writes `dmEnvelope` with its elements in schema order.
pub(crate) fn write_envelope(writer: &mut XmlWriter, message: &OutgoingMessage) -> XmlResult {
    let mut envelope = writer.create_element("dmEnvelope");
    if let Some(message_type) = &message.message_type {
        envelope = envelope.with_attribute(("dmType", message_type.as_str()));
    }
    let metadata = &message.metadata;
    envelope.write_inner_content(|writer| {
        nillable_text_element(
            writer,
            "dmSenderOrgUnit",
            metadata.sender_organization_unit.as_deref(),
        )?;
        nillable_value(
            writer,
            "dmSenderOrgUnitNum",
            metadata.sender_organization_unit_number,
        )?;
        xml::text_element(writer, "dbIDRecipient", message.recipient.as_str())?;
        nillable_text_element(
            writer,
            "dmRecipientOrgUnit",
            metadata.recipient_organization_unit.as_deref(),
        )?;
        nillable_value(
            writer,
            "dmRecipientOrgUnitNum",
            metadata.recipient_organization_unit_number,
        )?;
        nillable_text_element(writer, "dmToHands", metadata.for_attention_of.as_deref())?;
        xml::text_element(writer, "dmAnnotation", &message.annotation)?;
        nillable_text_element(
            writer,
            "dmRecipientRefNumber",
            metadata.recipient_reference_number.as_deref(),
        )?;
        nillable_text_element(
            writer,
            "dmSenderRefNumber",
            metadata.sender_reference_number.as_deref(),
        )?;
        nillable_text_element(
            writer,
            "dmRecipientIdent",
            metadata.recipient_identification.as_deref(),
        )?;
        nillable_text_element(
            writer,
            "dmSenderIdent",
            metadata.sender_identification.as_deref(),
        )?;
        nillable_value(writer, "dmLegalTitleLaw", metadata.legal_title_law)?;
        nillable_value(writer, "dmLegalTitleYear", metadata.legal_title_year)?;
        nillable_text_element(
            writer,
            "dmLegalTitleSect",
            metadata.legal_title_section.as_deref(),
        )?;
        nillable_text_element(
            writer,
            "dmLegalTitlePar",
            metadata.legal_title_paragraph.as_deref(),
        )?;
        nillable_text_element(
            writer,
            "dmLegalTitlePoint",
            metadata.legal_title_letter.as_deref(),
        )?;
        nillable_value(writer, "dmPersonalDelivery", metadata.personal_delivery)?;
        nillable_value(
            writer,
            "dmAllowSubstDelivery",
            metadata.allow_substitute_delivery,
        )?;
        if let Some(public_authority_mode) = message.public_authority_mode {
            xml::text_element(writer, "dmOVM", xml::xml_bool(public_authority_mode))?;
        }
        if let Some(publish) = message.publish_own_id {
            let level = publish.identification_level.map(|value| value.to_string());
            let mut element = writer.create_element("dmPublishOwnID");
            if let Some(level) = &level {
                element = element.with_attribute(("IdLevel", level.as_str()));
            }
            element.write_text_content(BytesText::new(xml::xml_bool(publish.enabled)))?;
        }
        Ok(())
    })?;
    Ok(())
}

fn write_files(writer: &mut XmlWriter, attachments: &[Attachment]) -> XmlResult {
    xml::element(writer, "dmFiles", |writer| {
        for attachment in attachments {
            let mime_type = attachment.mime_type().to_string();
            let mut file = writer
                .create_element("dmFile")
                .with_attribute(("dmMimeType", mime_type.as_str()))
                .with_attribute(("dmFileMetaType", attachment.role().as_str()))
                .with_attribute(("dmFileDescr", attachment.description()));
            if let Some(guid) = attachment.guid() {
                file = file.with_attribute(("dmFileGuid", guid));
            }
            if let Some(guid) = attachment.parent_guid() {
                file = file.with_attribute(("dmUpFileGuid", guid));
            }
            if let Some(format) = attachment.format() {
                file = file.with_attribute(("dmFormat", format));
            }
            file.write_inner_content(|writer| {
                xml::text_element(
                    writer,
                    "dmEncodedContent",
                    &BASE64.encode(attachment.content()),
                )
            })?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;

    use crate::model::{Attachment, AttachmentRole, DataBoxId, MessageMetadata, PublishOwnId};

    use super::*;

    fn message() -> OutgoingMessage {
        OutgoingMessage::new(DataBoxId::new("n94k37v").unwrap(), "Příliš & <žluťoučký>")
            .with_attachment(
                Attachment::main(
                    "document & data.bin",
                    mime::APPLICATION_OCTET_STREAM,
                    Bytes::from_static(&[0, 1, 2, 253, 254, 255]),
                )
                .with_guid("guid-1")
                .with_parent_guid("parent-1"),
            )
    }

    #[test]
    fn request_preserves_schema_order_and_escapes_text_and_attributes() {
        let mut message = message();
        message.metadata = MessageMetadata {
            sender_organization_unit_number: Some(10),
            recipient_reference_number: Some("ref-1".to_owned()),
            personal_delivery: Some(true),
            allow_substitute_delivery: Some(false),
            ..MessageMetadata::default()
        };
        message.public_authority_mode = Some(true);
        message.publish_own_id = Some(PublishOwnId {
            enabled: true,
            identification_level: Some(3),
        });
        message.message_type = Some("O".to_owned());

        let xml = String::from_utf8(create_message_request(&message).unwrap()).unwrap();
        assert!(xml.contains("dmType=\"O\""));
        assert!(xml.contains("Příliš &amp; &lt;žluťoučký&gt;"));
        assert!(xml.contains("dmFileDescr=\"document &amp; data.bin\""));
        assert!(xml.contains("dmFileMetaType=\"main\""));
        assert!(xml.contains("dmFileGuid=\"guid-1\""));
        assert!(xml.contains("dmUpFileGuid=\"parent-1\""));
        assert!(xml.contains("dmPublishOwnID IdLevel=\"3\""));
        assert!(xml.contains("<dmEncodedContent>AAEC/f7/</dmEncodedContent>"));

        let recipient = xml.find("<dbIDRecipient").unwrap();
        let annotation = xml.find("<dmAnnotation").unwrap();
        let legal_title = xml.find("<dmLegalTitleLaw").unwrap();
        let personal = xml.find("<dmPersonalDelivery").unwrap();
        let public_authority_mode = xml.find("<dmOVM").unwrap();
        let files = xml.find("<dmFiles").unwrap();
        assert!(recipient < annotation && annotation < legal_title);
        assert!(
            legal_title < personal
                && personal < public_authority_mode
                && public_authority_mode < files
        );
    }

    #[test]
    fn validates_before_serializing() {
        let mut empty = message();
        empty.attachments.clear();
        assert!(matches!(
            create_message_request(&empty),
            Err(Error::InvalidInput {
                field: "attachments",
                ..
            })
        ));

        let mut long = message();
        long.annotation = "ř".repeat(256);
        assert!(matches!(
            create_message_request(&long),
            Err(Error::InvalidInput {
                field: "annotation",
                ..
            })
        ));

        let mut wrong_type = message();
        wrong_type.message_type = Some("too-long".to_owned());
        assert!(matches!(
            create_message_request(&wrong_type),
            Err(Error::InvalidInput {
                field: "message_type",
                ..
            })
        ));
    }

    #[test]
    fn empty_custom_attachment_role_is_rejected_but_future_codes_are_preserved() {
        let mut empty = message();
        empty.attachments[0] = empty.attachments[0]
            .clone()
            .with_role(AttachmentRole::Other(String::new()));
        assert!(matches!(
            create_message_request(&empty),
            Err(Error::InvalidInput {
                field: "attachments",
                ..
            })
        ));

        let mut future = message();
        future.attachments[0] = future.attachments[0]
            .clone()
            .with_role(AttachmentRole::Other("future".to_owned()));
        let xml = String::from_utf8(create_message_request(&future).unwrap()).unwrap();
        assert!(xml.contains("dmFileMetaType=\"future\""));
    }

    #[test]
    fn parses_an_opaque_message_id_with_leading_zeroes() {
        let xml = br#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">
          <soap:Body><CreateMessageResponse xmlns="http://isds.czechpoint.cz/v20">
            <dmID>00000000000000000123</dmID>
            <dmStatus><dmStatusCode>0000</dmStatusCode><dmStatusMessage>OK</dmStatusMessage></dmStatus>
          </CreateMessageResponse></soap:Body></soap:Envelope>"#;
        let sent = soap::decode(xml, "CreateMessageResponse", decode_create_message).unwrap();
        assert_eq!(sent.id.as_str(), "00000000000000000123");
    }

    #[test]
    fn attachment_debug_does_not_expose_content() {
        let attachment = Attachment::new(
            "secret.bin",
            mime::APPLICATION_OCTET_STREAM,
            Bytes::from_static(b"sentinel-attachment-content"),
        )
        .with_role(AttachmentRole::Other("future".to_owned()));
        let rendered = format!("{attachment:?}");
        assert!(!rendered.contains("sentinel-attachment-content"));
        assert!(rendered.contains("27"));
        assert_eq!(attachment.role().as_str(), "future");
    }
}
