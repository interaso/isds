use roxmltree::Node;

use crate::error::{Error, Result};
use crate::model::Message;
use crate::wire::soap;
use crate::wire::{message_common, xml};

/// Decodes `MessageDownloadResponse` and `BigMessageDownloadResponse`, which
/// share the `dmReturnedMessage` structure.
pub(crate) fn decode_download(response: Node<'_, '_>) -> Result<Message> {
    soap::check_optional_status(response, "dm")?;
    let returned = xml::required_child(response, "dmReturnedMessage")?;
    let contents = xml::required_child(returned, "dmDm")?;
    let attachments = message_common::parse_attachments(contents)?;
    let status = message_common::parse_status(returned)?;
    if status
        .attachment_count
        .is_some_and(|expected| usize::try_from(expected).ok() != Some(attachments.len()))
    {
        return Err(Error::invalid_response(
            "attsNum does not match the decoded attachment count",
        ));
    }
    Ok(Message {
        envelope: message_common::parse_envelope(contents)?,
        status,
        integrity: message_common::parse_integrity(returned)?,
        attachments,
    })
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;

    use crate::model::{AttachmentRole, MessageId, MessageState};

    use super::*;

    const RESPONSE: &str = r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">
      <soap:Body><MessageDownloadResponse xmlns="http://isds.czechpoint.cz/v20"
        xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
        <dmReturnedMessage dmType="O" specMessFlag="9" attsNum="2"><dmDm>
          <dmID>00042</dmID><dbIDSender>egtk37z</dbIDSender><dmSender>Sender</dmSender>
          <dmSenderType>31</dmSenderType><dbIDRecipient>n94k37v</dbIDRecipient>
          <dmAnnotation>Synthetic message</dmAnnotation><dmPersonalDelivery>false</dmPersonalDelivery>
          <dmFiles>
            <dmFile dmMimeType="application/octet-stream" dmFileMetaType="main"
              dmFileDescr="data.bin"><dmEncodedContent>AAEC
              /f7/</dmEncodedContent></dmFile>
            <dmFile dmMimeType="application/xml" dmFileMetaType="enclosure"
              dmFileDescr="form.xml" dmFileGuid="guid-1"><dmXMLContent><note xmlns="urn:example"><value>A&amp;B</value></note></dmXMLContent></dmFile>
          </dmFiles>
        </dmDm><dmHash algorithm="SHA-256">AAEC/f7/</dmHash>
        <dmQTimestamp xsi:nil="true"/><dmDeliveryTime>2026-11-19T12:00:00+01:00</dmDeliveryTime>
        <dmAcceptanceTime>2026-11-19T12:01:00+01:00</dmAcceptanceTime>
        <dmMessageStatus>6</dmMessageStatus><dmAttachmentSize>1</dmAttachmentSize>
        </dmReturnedMessage>
      </MessageDownloadResponse></soap:Body></soap:Envelope>"#;

    #[test]
    fn request_uses_the_opaque_message_id() {
        let id = MessageId::new("00042").unwrap();
        let xml = String::from_utf8(message_common::message_id_request(
            soap::SoapVersion::Soap11,
            "MessageDownload",
            &id,
        ))
        .unwrap();
        assert!(xml.contains("<MessageDownload "));
        assert!(xml.contains("<dmID>00042</dmID>"));
    }

    #[test]
    fn downloads_envelope_binary_and_xml_attachments_without_optional_status() {
        let message = soap::decode(
            RESPONSE.as_bytes(),
            "MessageDownloadResponse",
            decode_download,
        )
        .unwrap();
        assert_eq!(message.envelope.id.as_str(), "00042");
        assert_eq!(message.envelope.sender_type, 31);
        assert_eq!(message.envelope.recipient_id.unwrap().as_str(), "n94k37v");
        assert_eq!(message.status.state, MessageState::DeliveredByLogin);
        assert_eq!(message.status.message_type.as_deref(), Some("O"));
        assert_eq!(message.status.special_message_flag, Some(9));
        assert_eq!(message.status.attachment_count, Some(2));
        assert_eq!(message.integrity.hash.algorithm.as_deref(), Some("SHA-256"));
        assert_eq!(
            message.integrity.hash.bytes,
            Bytes::from_static(&[0, 1, 2, 253, 254, 255])
        );
        assert_eq!(message.integrity.qualified_timestamp, None);
        assert_eq!(message.attachments.len(), 2);
        assert_eq!(message.attachments[0].role(), &AttachmentRole::Main);
        assert_eq!(
            message.attachments[0].content(),
            &Bytes::from_static(&[0, 1, 2, 253, 254, 255])
        );
        assert_eq!(
            message.attachments[1].xml_content(),
            Some(
                r#"<note xmlns="urn:example" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><value>A&amp;B</value></note>"#
            )
        );
        assert_eq!(message.attachments[1].guid(), Some("guid-1"));
    }

    #[test]
    fn fragmented_base64_is_concatenated_before_decoding() {
        let fragmented = RESPONSE.replace(
            "AAEC\n              /f7/",
            "AA<!-- split -->EC<![CDATA[\n              /f7/]]>",
        );
        let message = soap::decode(
            fragmented.as_bytes(),
            "MessageDownloadResponse",
            decode_download,
        )
        .unwrap();
        assert_eq!(
            message.attachments[0].content(),
            &Bytes::from_static(&[0, 1, 2, 253, 254, 255])
        );
    }

    #[test]
    fn attachment_count_mismatch_is_rejected() {
        let invalid = RESPONSE.replace("attsNum=\"2\"", "attsNum=\"1\"");
        let error = soap::decode(
            invalid.as_bytes(),
            "MessageDownloadResponse",
            decode_download,
        )
        .unwrap_err();
        assert!(matches!(error, Error::InvalidResponse { .. }));
    }

    #[test]
    fn duplicate_file_and_returned_message_containers_are_rejected() {
        let duplicate_files = RESPONSE.replace("</dmFiles>", "</dmFiles><dmFiles/>");
        let duplicate_returned = RESPONSE.replace(
            "</dmReturnedMessage>",
            "</dmReturnedMessage><dmReturnedMessage/>",
        );
        for invalid in [duplicate_files, duplicate_returned] {
            let error = soap::decode(
                invalid.as_bytes(),
                "MessageDownloadResponse",
                decode_download,
            )
            .unwrap_err();
            assert!(matches!(error, Error::InvalidResponse { .. }));
        }
    }

    #[test]
    fn malformed_base64_is_an_invalid_response() {
        let invalid = RESPONSE.replace("AAEC\n              /f7/", "not base64!");
        let error = soap::decode(
            invalid.as_bytes(),
            "MessageDownloadResponse",
            decode_download,
        )
        .unwrap_err();
        assert!(matches!(error, Error::InvalidResponse { .. }));
    }
}
