//! SOAP 1.1/1.2 envelopes, faults, and ISDS status blocks.

use quick_xml::events::{BytesDecl, Event};
use roxmltree::Node;

use crate::error::{Error, Result, ServiceError};
use crate::wire::ISDS_NS;
use crate::wire::xml::{self, XSI_NS, XmlResult, XmlWriter};

const SOAP_11_NS: &str = "http://schemas.xmlsoap.org/soap/envelope/";
const SOAP_12_NS: &str = "http://www.w3.org/2003/05/soap-envelope";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SoapVersion {
    Soap11,
    Soap12,
}

impl SoapVersion {
    fn namespace(self) -> &'static str {
        match self {
            Self::Soap11 => SOAP_11_NS,
            Self::Soap12 => SOAP_12_NS,
        }
    }

    pub(crate) fn content_type(self) -> &'static str {
        match self {
            Self::Soap11 => "text/xml; charset=utf-8",
            Self::Soap12 => "application/soap+xml; charset=utf-8",
        }
    }
}

/// Builds a complete SOAP request whose body contains one ISDS operation.
pub(crate) fn request(
    version: SoapVersion,
    operation: &str,
    write_operation: impl FnOnce(&mut XmlWriter) -> XmlResult,
) -> Vec<u8> {
    let mut writer = XmlWriter::new(Vec::new());
    write_envelope(&mut writer, version, operation, write_operation)
        .expect("writing XML into a Vec<u8> cannot fail");
    writer.into_inner()
}

fn write_envelope(
    writer: &mut XmlWriter,
    version: SoapVersion,
    operation: &str,
    write_operation: impl FnOnce(&mut XmlWriter) -> XmlResult,
) -> XmlResult {
    writer.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))?;
    writer
        .create_element("soap:Envelope")
        .with_attribute(("xmlns:soap", version.namespace()))
        .with_attribute(("xmlns:xsi", XSI_NS))
        .write_inner_content(|writer| {
            xml::element(writer, "soap:Body", |writer| {
                writer
                    .create_element(operation)
                    .with_attribute(("xmlns", ISDS_NS))
                    .write_inner_content(write_operation)?;
                Ok(())
            })
        })?;
    Ok(())
}

/// A `dmStatus` or `dbStatus` block.
pub(crate) struct Status {
    pub(crate) code: String,
    message: String,
    reference_number: Option<String>,
}

impl Status {
    pub(crate) fn is_success(&self) -> bool {
        self.code == "0000"
    }

    pub(crate) fn into_error(self) -> Error {
        ServiceError::new(self.code, self.message, self.reference_number).into()
    }

    pub(crate) fn into_result(self) -> Result<()> {
        if self.is_success() {
            Ok(())
        } else {
            Err(self.into_error())
        }
    }
}

/// Reads the required `{prefix}Status` block, for example `dmStatus`.
pub(crate) fn status(node: Node<'_, '_>, prefix: &str) -> Result<Status> {
    let status_name = format!("{prefix}Status");
    let status = xml::child(node, &status_name)?.ok_or_else(|| {
        Error::invalid_response(format!("required XML element {status_name} is missing"))
    })?;
    Ok(Status {
        code: xml::required_text(status, &format!("{prefix}StatusCode"))?,
        message: xml::optional_text(status, &format!("{prefix}StatusMessage"))?.unwrap_or_default(),
        reference_number: xml::optional_text(status, &format!("{prefix}StatusRefNumber"))?,
    })
}

/// Fails on a non-success status block and succeeds when the block is absent.
pub(crate) fn check_optional_status(node: Node<'_, '_>, prefix: &str) -> Result<()> {
    if xml::child(node, &format!("{prefix}Status"))?.is_some() {
        status(node, prefix)?.into_result()?;
    }
    Ok(())
}

/// Parses a SOAP response, maps faults to errors, and decodes one ISDS operation response.
pub(crate) fn decode<T>(
    bytes: &[u8],
    operation: &str,
    decode_response: impl FnOnce(Node<'_, '_>) -> Result<T>,
) -> Result<T> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Error::invalid_response("response is not UTF-8 XML"))?;
    let document = xml::parse_document(text)?;

    let envelope = document.root_element();
    let version = match envelope.tag_name().namespace() {
        Some(SOAP_11_NS) => SoapVersion::Soap11,
        Some(SOAP_12_NS) => SoapVersion::Soap12,
        _ => {
            return Err(Error::invalid_response(
                "unsupported SOAP envelope namespace",
            ));
        }
    };
    let namespace = version.namespace();
    if envelope.tag_name().name() != "Envelope" {
        return Err(Error::invalid_response("expected XML element Envelope"));
    }
    let body = xml::child_in(envelope, namespace, "Body")?
        .ok_or_else(|| Error::invalid_response("SOAP Body is missing"))?;

    if let Some(fault) = xml::child_in(body, namespace, "Fault")? {
        let (code_name, message_name) = match version {
            SoapVersion::Soap11 => ("faultcode", "faultstring"),
            SoapVersion::Soap12 => ("Value", "Text"),
        };
        let code = descendant_text(fault, code_name)?.unwrap_or_else(|| "unknown".to_owned());
        let message = descendant_text(fault, message_name)?
            .unwrap_or_else(|| "unspecified SOAP fault".to_owned());
        return Err(Error::SoapFault { code, message });
    }

    let response = xml::child(body, operation)?.ok_or_else(|| {
        Error::invalid_response(format!("SOAP Body does not contain {operation}"))
    })?;
    decode_response(response)
}

fn descendant_text(node: Node<'_, '_>, name: &str) -> Result<Option<String>> {
    node.descendants()
        .find(|candidate| candidate.is_element() && candidate.tag_name().name() == name)
        .map(|candidate| xml::simple_content(candidate, name))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn operation_response(contents: &str) -> String {
        format!(
            r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">
              <soap:Body><CheckDataBoxResponse xmlns="http://isds.czechpoint.cz/v20"
                xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">{contents}</CheckDataBoxResponse>
              </soap:Body></soap:Envelope>"#
        )
    }

    #[test]
    fn request_wraps_the_operation_in_the_isds_namespace() {
        let xml = String::from_utf8(request(SoapVersion::Soap11, "CheckDataBox", |writer| {
            xml::text_element(writer, "dbID", "Příliš & <žluťoučký>")
        }))
        .unwrap();
        assert!(xml.starts_with(r#"<?xml version="1.0" encoding="UTF-8"?>"#));
        assert!(xml.contains(r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><soap:Body><CheckDataBox xmlns="http://isds.czechpoint.cz/v20">"#));
        assert!(xml.contains("<dbID>Příliš &amp; &lt;žluťoučký&gt;</dbID>"));
        assert!(xml.ends_with("</CheckDataBox></soap:Body></soap:Envelope>"));
    }

    #[test]
    fn simple_content_concatenates_text_and_preserves_nil_and_empty_semantics() {
        let response = operation_response(
            r#"<value>first<!-- ignored --><![CDATA[+second]]><?test ignored?>+third</value>
              <nil xsi:nil="true"/><empty/>"#,
        );
        let (value, nil, missing, empty) =
            decode(response.as_bytes(), "CheckDataBoxResponse", |response| {
                Ok((
                    xml::required_text(response, "value")?,
                    xml::optional_text(response, "nil")?,
                    xml::optional_text(response, "missing")?,
                    xml::required_text_or_empty(response, "empty")?,
                ))
            })
            .unwrap();
        assert_eq!(value, "first+second+third");
        assert_eq!(nil, None);
        assert_eq!(missing, None);
        assert_eq!(empty, "");
    }

    #[test]
    fn simple_content_rejects_nested_elements_duplicates_and_non_empty_nil() {
        for invalid in [
            "<value>before<nested/>after</value>",
            "<value>first</value><value>second</value>",
            r#"<value xsi:nil="true">text</value>"#,
            r#"<value xsi:nil="true"><nested/></value>"#,
        ] {
            let response = operation_response(invalid);
            let error = decode(response.as_bytes(), "CheckDataBoxResponse", |response| {
                xml::optional_text(response, "value").map(|_| ())
            })
            .unwrap_err();
            assert!(matches!(error, Error::InvalidResponse { .. }));
        }
    }

    #[test]
    fn duplicate_bodies_responses_and_conflicting_statuses_are_rejected() {
        let duplicate_body =
            br#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">
          <soap:Body><CheckDataBoxResponse xmlns="http://isds.czechpoint.cz/v20"/></soap:Body>
          <soap:Body><CheckDataBoxResponse xmlns="http://isds.czechpoint.cz/v20"/></soap:Body>
        </soap:Envelope>"#;
        let error = decode(duplicate_body, "CheckDataBoxResponse", |_| Ok(())).unwrap_err();
        assert!(matches!(error, Error::InvalidResponse { .. }));

        let duplicate_response = operation_response("").replace(
            "</CheckDataBoxResponse>",
            "</CheckDataBoxResponse><CheckDataBoxResponse xmlns=\"http://isds.czechpoint.cz/v20\"/>",
        );
        let error = decode(
            duplicate_response.as_bytes(),
            "CheckDataBoxResponse",
            |_| Ok(()),
        )
        .unwrap_err();
        assert!(matches!(error, Error::InvalidResponse { .. }));

        let conflicting_status = operation_response(
            r#"<dbStatus><dbStatusCode>0000</dbStatusCode></dbStatus>
              <dbStatus><dbStatusCode>1000</dbStatusCode></dbStatus>"#,
        );
        let error = decode(
            conflicting_status.as_bytes(),
            "CheckDataBoxResponse",
            |response| status(response, "db")?.into_result(),
        )
        .unwrap_err();
        assert!(matches!(error, Error::InvalidResponse { .. }));
    }

    #[test]
    fn soap_12_uses_its_own_envelope_and_fault_shape() {
        let xml = String::from_utf8(request(SoapVersion::Soap12, "CreateBigMessage", |_| Ok(())))
            .unwrap();
        assert!(xml.contains("xmlns:soap=\"http://www.w3.org/2003/05/soap-envelope\""));

        let fault = br#"<env:Envelope xmlns:env="http://www.w3.org/2003/05/soap-envelope">
          <env:Body><env:Fault><env:Code><env:Value>env:<!-- split -->Receiver</env:Value></env:Code>
            <env:Reason><env:Text xml:lang="en">Temporary<!-- split --> <![CDATA[failure]]></env:Text></env:Reason>
          </env:Fault></env:Body></env:Envelope>"#;
        let error = decode(fault, "CreateBigMessageResponse", |_| Ok(())).unwrap_err();
        assert!(matches!(
            error,
            Error::SoapFault { ref code, ref message }
                if code == "env:Receiver" && message == "Temporary failure"
        ));
    }
}
