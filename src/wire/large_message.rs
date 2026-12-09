//! Large-message (`VoDZ`) operations: `UploadAttachment`, `CreateBigMessage`,
//! and `BigMessageDownload`.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use roxmltree::Node;
use sha2::{Digest, Sha256, Sha512};
use sha3::{Sha3_256, Sha3_512};

use crate::error::{Error, Result};
use crate::model::{Attachment, AttachmentRole, OutgoingMessage};
use crate::wire::soap::{self, SoapVersion};
use crate::wire::{message_send, xml};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct AttachmentHash {
    value: String,
    algorithm: String,
}

/// An attachment accepted by `UploadAttachment`, referenced from `CreateBigMessage`.
#[derive(Clone, Debug)]
pub(crate) struct UploadedAttachment {
    attachment_id: String,
    hash1: AttachmentHash,
    hash2: AttachmentHash,
    role: AttachmentRole,
    guid: Option<String>,
    parent_guid: Option<String>,
}

pub(crate) fn upload_attachment_request(attachment: &Attachment) -> Result<Vec<u8>> {
    message_send::validate_attachment_role(attachment)?;
    let mime_type = attachment.mime_type().to_string();
    Ok(soap::request(
        SoapVersion::Soap12,
        "UploadAttachment",
        |writer| {
            writer
                .create_element("dmFile")
                .with_attribute(("dmMimeType", mime_type.as_str()))
                .with_attribute(("dmFileDescr", attachment.description()))
                .write_inner_content(|writer| {
                    xml::text_element(
                        writer,
                        "dmEncodedContent",
                        &BASE64.encode(attachment.content()),
                    )
                })?;
            Ok(())
        },
    ))
}

/// Decodes the upload result and verifies known hash algorithms locally.
pub(crate) fn decode_upload_attachment(
    response: Node<'_, '_>,
    attachment: &Attachment,
) -> Result<UploadedAttachment> {
    soap::status(response, "dm")?.into_result()?;
    let hash1 = required_hash(response, "dmAttHash1")?;
    let hash2 = required_hash(response, "dmAttHash2")?;
    verify_hash(attachment, &hash1)?;
    verify_hash(attachment, &hash2)?;
    Ok(UploadedAttachment {
        attachment_id: xml::required_text(response, "dmAttID")?,
        hash1,
        hash2,
        role: attachment.role().clone(),
        guid: attachment.guid().map(str::to_owned),
        parent_guid: attachment.parent_guid().map(str::to_owned),
    })
}

fn required_hash(response: Node<'_, '_>, name: &str) -> Result<AttachmentHash> {
    let node = xml::required_child(response, name)?;
    let algorithm = node
        .attribute("AttHashAlg")
        .filter(|algorithm| !algorithm.is_empty())
        .ok_or_else(|| Error::invalid_response(format!("{name}/AttHashAlg is missing")))?;
    Ok(AttachmentHash {
        value: xml::required_text(response, name)?,
        algorithm: algorithm.to_owned(),
    })
}

fn verify_hash(attachment: &Attachment, hash: &AttachmentHash) -> Result<()> {
    let content = attachment.content();
    let expected = match hash.algorithm.as_str() {
        "SHA-256" => lower_hex(&Sha256::digest(content)),
        "SHA-512" => lower_hex(&Sha512::digest(content)),
        "SHA3-256" => lower_hex(&Sha3_256::digest(content)),
        "SHA3-512" => lower_hex(&Sha3_512::digest(content)),
        // ISDS explicitly allows algorithms to change. Unknown algorithms remain
        // usable and are verified by ISDS again during CreateBigMessage.
        _ => return Ok(()),
    };
    if hash.value.trim().eq_ignore_ascii_case(&expected) {
        Ok(())
    } else {
        Err(Error::invalid_response(format!(
            "{} does not match the uploaded attachment",
            hash.algorithm
        )))
    }
}

fn lower_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

pub(crate) fn create_large_message_request(
    message: &OutgoingMessage,
    uploaded: &[UploadedAttachment],
) -> Result<Vec<u8>> {
    message_send::validate_outgoing(message)?;
    if uploaded.len() != message.attachments.len() {
        return Err(Error::invalid_input(
            "attachments",
            "every large-message attachment must have exactly one upload result",
        ));
    }
    Ok(soap::request(
        SoapVersion::Soap12,
        "CreateBigMessage",
        |writer| {
            message_send::write_envelope(writer, message)?;
            xml::element(writer, "dmFiles", |writer| {
                for attachment in uploaded {
                    let mut file = writer
                        .create_element("dmExtFile")
                        .with_attribute(("dmFileMetaType", attachment.role.as_str()))
                        .with_attribute(("dmAttID", attachment.attachment_id.as_str()))
                        .with_attribute(("dmAttHash1", attachment.hash1.value.as_str()))
                        .with_attribute(("dmAttHash1Alg", attachment.hash1.algorithm.as_str()))
                        .with_attribute(("dmAttHash2", attachment.hash2.value.as_str()))
                        .with_attribute(("dmAttHash2Alg", attachment.hash2.algorithm.as_str()));
                    if let Some(guid) = &attachment.guid {
                        file = file.with_attribute(("dmFileGuid", guid.as_str()));
                    }
                    if let Some(guid) = &attachment.parent_guid {
                        file = file.with_attribute(("dmUpFileGuid", guid.as_str()));
                    }
                    file.write_empty()?;
                }
                Ok(())
            })
        },
    ))
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use roxmltree::Document;

    use crate::model::{DataBoxId, MessageMode};
    use crate::wire::message_download::decode_download;

    use super::*;

    fn attachment() -> Attachment {
        Attachment::main(
            "large & test.bin",
            mime::APPLICATION_OCTET_STREAM,
            Bytes::from_static(&[0, 1, 2, 253, 254, 255]),
        )
        .with_guid("guid-1")
    }

    fn uploaded() -> UploadedAttachment {
        decode_upload_attachment(
            Document::parse(UPLOAD_RESPONSE).unwrap().root_element(),
            &attachment(),
        )
        .unwrap()
    }

    const UPLOAD_RESPONSE: &str = r#"<UploadAttachmentResponse xmlns="http://isds.czechpoint.cz/v20">
      <dmAttID>upload-1</dmAttID>
      <dmAttHash1 AttHashAlg="SHA-256">3f2d1552cdc7483f40dd720c80b900225dfecfd5cae7cd168d79ab6ee5959885</dmAttHash1>
      <dmAttHash2 AttHashAlg="SHA3-256">6b16378d8f97e4084b5f780e94ffcdf3277662087722074bb1588600213fbacd</dmAttHash2>
      <dmStatus><dmStatusCode>0000</dmStatusCode><dmStatusMessage>OK</dmStatusMessage></dmStatus>
    </UploadAttachmentResponse>"#;

    const LARGE_DOWNLOAD_RESPONSE: &str = r#"<env:Envelope xmlns:env="http://www.w3.org/2003/05/soap-envelope">
      <env:Body><BigMessageDownloadResponse xmlns="http://isds.czechpoint.cz/v20">
        <dmReturnedMessage dmType="E" dmVODZ="true" attsNum="1"><dmDm>
          <dmID>00042</dmID><dmSenderType>31</dmSenderType>
          <dmFiles><dmFile dmMimeType="application/octet-stream" dmFileMetaType="main"
            dmFileDescr="large.bin"><dmEncodedContent>AAEC/f7/</dmEncodedContent></dmFile></dmFiles>
        </dmDm><dmHash>AAEC/f7/</dmHash><dmQTimestamp></dmQTimestamp>
        <dmMessageStatus>6</dmMessageStatus></dmReturnedMessage>
        <dmStatus><dmStatusCode>0000</dmStatusCode><dmStatusMessage>OK</dmStatusMessage></dmStatus>
      </BigMessageDownloadResponse></env:Body></env:Envelope>"#;

    #[test]
    fn upload_uses_soap_12_and_only_the_documented_attributes() {
        let xml = String::from_utf8(upload_attachment_request(&attachment()).unwrap()).unwrap();
        assert!(xml.contains("http://www.w3.org/2003/05/soap-envelope"));
        assert!(xml.contains("dmFileDescr=\"large &amp; test.bin\""));
        assert!(xml.contains("dmMimeType=\"application/octet-stream\""));
        assert!(xml.contains("<dmEncodedContent>AAEC/f7/</dmEncodedContent>"));
        assert!(!xml.contains("dmFileMetaType"));
    }

    #[test]
    fn upload_rejects_an_empty_custom_attachment_role() {
        let attachment = attachment().with_role(AttachmentRole::Other(String::new()));
        assert!(matches!(
            upload_attachment_request(&attachment),
            Err(Error::InvalidInput {
                field: "attachments",
                ..
            })
        ));
    }

    #[test]
    fn create_large_message_uses_external_ids_and_both_hash_algorithms() {
        let message = OutgoingMessage::new(DataBoxId::new("n94k37v").unwrap(), "Large message")
            .with_attachment(attachment());
        let xml = String::from_utf8(create_large_message_request(&message, &[uploaded()]).unwrap())
            .unwrap();
        assert!(xml.contains("<CreateBigMessage "));
        assert!(xml.contains("dmFileMetaType=\"main\""));
        assert!(xml.contains("dmAttID=\"upload-1\""));
        assert!(xml.contains(
            "dmAttHash1=\"3f2d1552cdc7483f40dd720c80b900225dfecfd5cae7cd168d79ab6ee5959885\""
        ));
        assert!(xml.contains("dmAttHash1Alg=\"SHA-256\""));
        assert!(xml.contains(
            "dmAttHash2=\"6b16378d8f97e4084b5f780e94ffcdf3277662087722074bb1588600213fbacd\""
        ));
        assert!(xml.contains("dmAttHash2Alg=\"SHA3-256\""));
        assert!(xml.contains("dmFileGuid=\"guid-1\""));
        assert!(xml.contains("<dmExtFile "));
        assert!(!xml.contains("<dmFile "));
    }

    #[test]
    fn upload_rejects_missing_hash_metadata() {
        let invalid = UPLOAD_RESPONSE.replace(" AttHashAlg=\"SHA-256\"", "");
        let error = decode_upload_attachment(
            Document::parse(&invalid).unwrap().root_element(),
            &attachment(),
        )
        .unwrap_err();
        assert!(matches!(error, Error::InvalidResponse { .. }));
    }

    #[test]
    fn upload_rejects_known_hash_mismatch_before_create() {
        let invalid = UPLOAD_RESPONSE.replace(
            "3f2d1552cdc7483f40dd720c80b900225dfecfd5cae7cd168d79ab6ee5959885",
            "0000000000000000000000000000000000000000000000000000000000000000",
        );
        let error = decode_upload_attachment(
            Document::parse(&invalid).unwrap().root_element(),
            &attachment(),
        )
        .unwrap_err();
        assert!(matches!(error, Error::InvalidResponse { .. }));
    }

    #[test]
    fn supported_hash_algorithms_match_known_vectors() {
        let vectors = [
            (
                "SHA-256",
                "3f2d1552cdc7483f40dd720c80b900225dfecfd5cae7cd168d79ab6ee5959885",
            ),
            (
                "SHA-512",
                "4ec50e5ea740bfc2c574d402a6c076c325eb0945c754a651a71f339e0f154c8880eb5f68f42f3606e0213b080d0115a76ecf3d383e0bbe87e15946f075d5ce2e",
            ),
            (
                "SHA3-256",
                "6b16378d8f97e4084b5f780e94ffcdf3277662087722074bb1588600213fbacd",
            ),
            (
                "SHA3-512",
                "499a7b491d60fef6c7df9ece4da9b6bac82f88e00bc3fc3601508d44c29052fa8a4b085bb88230e05f20bcc7f479a84f540d298dcd5315a7925861ed45f0c9d8",
            ),
        ];
        for (algorithm, value) in vectors {
            verify_hash(
                &attachment(),
                &AttachmentHash {
                    value: value.to_owned(),
                    algorithm: algorithm.to_owned(),
                },
            )
            .unwrap();
        }
    }

    #[test]
    fn large_download_reuses_inline_attachment_decoding_and_preserves_metadata() {
        let message = soap::decode(
            LARGE_DOWNLOAD_RESPONSE.as_bytes(),
            "BigMessageDownloadResponse",
            decode_download,
        )
        .unwrap();
        assert_eq!(message.status.mode, Some(MessageMode::Large));
        assert_eq!(message.status.attachment_count, Some(1));
        assert_eq!(message.attachments.len(), 1);
        assert_eq!(
            message.attachments[0].content().as_ref(),
            &[0, 1, 2, 253, 254, 255]
        );
    }

    #[test]
    fn large_download_rejects_attachment_count_mismatch() {
        let invalid = LARGE_DOWNLOAD_RESPONSE.replace("attsNum=\"1\"", "attsNum=\"2\"");
        let error = soap::decode(
            invalid.as_bytes(),
            "BigMessageDownloadResponse",
            decode_download,
        )
        .unwrap_err();
        assert!(matches!(error, Error::InvalidResponse { .. }));
    }
}
