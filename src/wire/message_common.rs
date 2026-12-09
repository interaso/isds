//! Envelope, status, integrity, and attachment decoding shared by message operations.

use std::collections::HashSet;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use bytes::Bytes;
use mime::Mime;
use quick_xml::events::{BytesStart, Event};
use roxmltree::Node;

use crate::error::{Error, Result};
use crate::model::{
    Attachment, AttachmentRole, MessageEnvelope, MessageHash, MessageId, MessageIntegrity,
    MessageMetadata, MessageMode, MessageState, MessageStatus,
};
use crate::wire::soap::{self, SoapVersion};
use crate::wire::xml::{self, XmlWriter};

/// Builds a request whose only parameter is a message ID.
pub(crate) fn message_id_request(version: SoapVersion, operation: &str, id: &MessageId) -> Vec<u8> {
    soap::request(version, operation, |writer| {
        xml::text_element(writer, "dmID", id.as_str())
    })
}

pub(crate) fn message_id(value: String) -> Result<MessageId> {
    MessageId::new(value)
        .map_err(|_| Error::invalid_response("dmID is empty or exceeds 20 characters"))
}

/// Decodes the `dmDm` envelope fields.
pub(crate) fn parse_envelope(node: Node<'_, '_>) -> Result<MessageEnvelope> {
    Ok(MessageEnvelope {
        id: message_id(xml::required_text(node, "dmID")?)?,
        sender_id: xml::optional_data_box_id(node, "dbIDSender")?,
        sender_name: xml::optional_text(node, "dmSender")?,
        sender_address: xml::optional_text(node, "dmSenderAddress")?,
        sender_type: xml::required(node, "dmSenderType")?,
        recipient_name: xml::optional_text(node, "dmRecipient")?,
        recipient_address: xml::optional_text(node, "dmRecipientAddress")?,
        ambiguous_recipient: xml::optional_bool(node, "dmAmbiguousRecipient")?,
        recipient_id: xml::optional_data_box_id(node, "dbIDRecipient")?,
        annotation: xml::optional_text(node, "dmAnnotation")?,
        metadata: MessageMetadata {
            sender_organization_unit: xml::optional_text(node, "dmSenderOrgUnit")?,
            sender_organization_unit_number: xml::optional(node, "dmSenderOrgUnitNum")?,
            recipient_organization_unit: xml::optional_text(node, "dmRecipientOrgUnit")?,
            recipient_organization_unit_number: xml::optional(node, "dmRecipientOrgUnitNum")?,
            for_attention_of: xml::optional_text(node, "dmToHands")?,
            recipient_reference_number: xml::optional_text(node, "dmRecipientRefNumber")?,
            sender_reference_number: xml::optional_text(node, "dmSenderRefNumber")?,
            recipient_identification: xml::optional_text(node, "dmRecipientIdent")?,
            sender_identification: xml::optional_text(node, "dmSenderIdent")?,
            legal_title_law: xml::optional(node, "dmLegalTitleLaw")?,
            legal_title_year: xml::optional(node, "dmLegalTitleYear")?,
            legal_title_section: xml::optional_text(node, "dmLegalTitleSect")?,
            legal_title_paragraph: xml::optional_text(node, "dmLegalTitlePar")?,
            legal_title_letter: xml::optional_text(node, "dmLegalTitlePoint")?,
            personal_delivery: xml::optional_bool(node, "dmPersonalDelivery")?,
            allow_substitute_delivery: xml::optional_bool(node, "dmAllowSubstDelivery")?,
        },
    })
}

/// Decodes the state elements and attributes of a message record, returned
/// message, returned envelope, or delivery element.
pub(crate) fn parse_status(node: Node<'_, '_>) -> Result<MessageStatus> {
    Ok(MessageStatus {
        state: MessageState::from_code(xml::required(node, "dmMessageStatus")?),
        delivery_time: xml::optional(node, "dmDeliveryTime")?,
        acceptance_time: xml::optional(node, "dmAcceptanceTime")?,
        attachment_size_kb: xml::optional(node, "dmAttachmentSize")?,
        message_type: node.attribute("dmType").map(str::to_owned),
        mode: node
            .attribute("dmVODZ")
            .map(|value| xml::parse_bool(value, "dmVODZ"))
            .transpose()?
            .map(|large| {
                if large {
                    MessageMode::Large
                } else {
                    MessageMode::Standard
                }
            }),
        attachment_count: xml::optional_attribute(node, "attsNum")?,
        special_message_flag: xml::optional_attribute(node, "specMessFlag")?,
    })
}

/// Decodes `dmHash` and `dmQTimestamp`.
pub(crate) fn parse_integrity(node: Node<'_, '_>) -> Result<MessageIntegrity> {
    let hash = xml::required_child(node, "dmHash")?;
    let qualified_timestamp = xml::optional_text(node, "dmQTimestamp")?
        .filter(|value| !value.trim().is_empty())
        .map(|value| decode_base64(&value, "dmQTimestamp"))
        .transpose()?;
    Ok(MessageIntegrity {
        hash: MessageHash {
            bytes: decode_base64(&xml::simple_content(hash, "dmHash")?, "dmHash")?,
            algorithm: hash.attribute("algorithm").map(str::to_owned),
        },
        qualified_timestamp,
    })
}

pub(crate) fn parse_attachments(node: Node<'_, '_>) -> Result<Vec<Attachment>> {
    let files = xml::required_child(node, "dmFiles")?;
    let attachments = xml::children(files, "dmFile")
        .map(parse_attachment)
        .collect::<Result<Vec<_>>>()?;
    if attachments.is_empty() {
        return Err(Error::invalid_response("dmFiles contains no attachments"));
    }
    Ok(attachments)
}

fn parse_attachment(node: Node<'_, '_>) -> Result<Attachment> {
    let description = required_attribute(node, "dmFileDescr")?;
    let mime_type = required_attribute(node, "dmMimeType")?
        .parse::<Mime>()
        .map_err(|_| Error::invalid_response("dmFile has an invalid dmMimeType"))?;
    let role = AttachmentRole::new(required_attribute(node, "dmFileMetaType")?)
        .map_err(|_| Error::invalid_response("dmFileMetaType must not be empty"))?;

    let encoded = xml::child(node, "dmEncodedContent")?;
    let inline_xml = xml::child(node, "dmXMLContent")?;
    let mut attachment = match (encoded, inline_xml) {
        (Some(_), None) => Attachment::new(
            description,
            mime_type,
            decode_base64(
                &xml::required_text_or_empty(node, "dmEncodedContent")?,
                "dmEncodedContent",
            )?,
        ),
        (None, Some(inline_xml)) => {
            let mut elements = inline_xml.children().filter(Node::is_element);
            let (Some(root), None) = (elements.next(), elements.next()) else {
                return Err(Error::invalid_response(
                    "dmXMLContent must contain exactly one XML element",
                ));
            };
            Attachment::xml(description, mime_type, standalone_xml(root)?)
        }
        _ => {
            return Err(Error::invalid_response(
                "dmFile must contain exactly one of dmEncodedContent and dmXMLContent",
            ));
        }
    };
    attachment = attachment.with_role(role);
    if let Some(guid) = node.attribute("dmFileGuid") {
        attachment = attachment.with_guid(guid);
    }
    if let Some(guid) = node.attribute("dmUpFileGuid") {
        attachment = attachment.with_parent_guid(guid);
    }
    if let Some(format) = node.attribute("dmFormat") {
        attachment = attachment.with_format(format);
    }
    Ok(attachment)
}

/// Extracts an inline XML subtree as a standalone document.
///
/// The source text is kept byte-for-byte; only the root start tag gains the
/// namespace declarations it inherited from the surrounding SOAP response.
fn standalone_xml(root: Node<'_, '_>) -> Result<String> {
    let invalid = || Error::invalid_response("could not extract dmXMLContent");
    let source = root
        .document()
        .input_text()
        .get(root.range())
        .ok_or_else(invalid)?;
    let mut reader = quick_xml::Reader::from_str(source);
    let (mut start, empty) = match reader.read_event().map_err(|_| invalid())? {
        Event::Start(start) => (start, false),
        Event::Empty(start) => (start, true),
        _ => return Err(invalid()),
    };
    let rest = usize::try_from(reader.buffer_position())
        .ok()
        .and_then(|position| source.get(position..))
        .ok_or_else(invalid)?;

    add_inherited_namespaces(root, &mut start)?;
    let mut writer = XmlWriter::new(Vec::with_capacity(source.len()));
    let event = if empty {
        Event::Empty(start)
    } else {
        Event::Start(start)
    };
    writer.write_event(event).map_err(|_| invalid())?;
    let mut output = String::from_utf8(writer.into_inner()).map_err(|_| invalid())?;
    output.push_str(rest);
    Ok(output)
}

fn add_inherited_namespaces(root: Node<'_, '_>, start: &mut BytesStart<'_>) -> Result<()> {
    let mut declared = HashSet::new();
    for attribute in start.attributes() {
        let attribute =
            attribute.map_err(|_| Error::invalid_response("could not extract dmXMLContent"))?;
        let name = attribute.key.as_ref();
        if name == "xmlns" || name.starts_with("xmlns:") {
            declared.insert(name.to_owned());
        }
    }
    // `roxmltree` exposes the effective in-scope set, nearest binding first.
    // Add bindings absent from the root tag itself, without redeclaring a prefix.
    let mut additions = Vec::new();
    for namespace in root.namespaces() {
        let name = match namespace.name() {
            Some("xml") => continue,
            Some(prefix) => format!("xmlns:{prefix}"),
            None => "xmlns".to_owned(),
        };
        if declared.insert(name.clone()) {
            additions.push((name, namespace.uri()));
        }
    }
    for (name, uri) in additions {
        start.push_attribute((name.as_str(), uri));
    }
    Ok(())
}

/// Decodes base64 content, tolerating the XML whitespace ISDS may insert.
pub(crate) fn decode_base64(value: &str, name: &str) -> Result<Bytes> {
    let invalid = || Error::invalid_response(format!("{name} contains invalid base64"));
    if let Ok(bytes) = BASE64.decode(value) {
        return Ok(Bytes::from(bytes));
    }
    let compact: Vec<u8> = value
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    BASE64
        .decode(compact)
        .map(Bytes::from)
        .map_err(|_| invalid())
}

fn required_attribute<'a>(node: Node<'a, '_>, name: &str) -> Result<&'a str> {
    node.attribute(name)
        .ok_or_else(|| Error::invalid_response(format!("dmFile is missing attribute {name}")))
}

#[cfg(test)]
mod tests {
    use roxmltree::Document;

    use crate::wire::ISDS_NS;

    use super::*;

    fn parse_xml_attachment(input: &str) -> Attachment {
        let document = Document::parse(input).unwrap();
        let file = document
            .descendants()
            .find(|node| node.has_tag_name((ISDS_NS, "dmFile")))
            .unwrap();
        parse_attachment(file).unwrap()
    }

    #[test]
    fn empty_attachment_role_is_rejected() {
        let document = Document::parse(
            r#"<root xmlns:i="http://isds.czechpoint.cz/v20">
              <i:dmFile dmMimeType="application/octet-stream" dmFileMetaType="" dmFileDescr="empty.bin">
                <i:dmEncodedContent>AA==</i:dmEncodedContent>
              </i:dmFile></root>"#,
        )
        .unwrap();
        let file = document
            .descendants()
            .find(|node| node.has_tag_name((ISDS_NS, "dmFile")))
            .unwrap();
        assert!(matches!(
            parse_attachment(file),
            Err(Error::InvalidResponse { .. })
        ));
    }

    #[test]
    fn inline_xml_preserves_inherited_prefix_default_and_attribute_namespaces() {
        let attachment = parse_xml_attachment(
            r#"<root xmlns="urn:default" xmlns:i="http://isds.czechpoint.cz/v20" xmlns:p="urn:prefix">
              <i:dmFile dmMimeType="application/xml" dmFileMetaType="enclosure" dmFileDescr="inline.xml">
                <i:dmXMLContent><note p:kind="inherited"><p:child>value</p:child></note></i:dmXMLContent>
              </i:dmFile></root>"#,
        );
        let xml = attachment.xml_content().unwrap();
        let standalone = Document::parse(xml).unwrap();
        let root = standalone.root_element();
        assert_eq!(root.tag_name().namespace(), Some("urn:default"));
        assert_eq!(root.attribute(("urn:prefix", "kind")), Some("inherited"));
        assert_eq!(
            root.first_element_child().unwrap().tag_name().namespace(),
            Some("urn:prefix")
        );
        assert_eq!(xml.matches("xmlns:p=").count(), 1);
        assert_eq!(xml.matches("xmlns=\"urn:default\"").count(), 1);
    }

    #[test]
    fn inline_xml_does_not_duplicate_or_override_root_declarations() {
        let attachment = parse_xml_attachment(
            r#"<root xmlns="urn:outer-default" xmlns:p="urn:outer-prefix" xmlns:i="http://isds.czechpoint.cz/v20">
              <i:dmFile dmMimeType="application/xml" dmFileMetaType="enclosure" dmFileDescr="inline.xml">
                <i:dmXMLContent><p:note xmlns="urn:inner-default" xmlns:p="urn:inner-prefix"/></i:dmXMLContent>
              </i:dmFile></root>"#,
        );
        let xml = attachment.xml_content().unwrap();
        let standalone = Document::parse(xml).unwrap();
        let root = standalone.root_element();
        assert_eq!(root.tag_name().namespace(), Some("urn:inner-prefix"));
        assert_eq!(root.default_namespace(), Some("urn:inner-default"));
        assert_eq!(xml.matches("xmlns:p=").count(), 1);
        assert_eq!(xml.matches("xmlns=\"urn:inner-default\"").count(), 1);
        assert!(!xml.contains("urn:outer-prefix"));
        assert!(!xml.contains("urn:outer-default"));
    }
}
