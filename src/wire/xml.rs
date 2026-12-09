//! Namespace-aware XML helpers shared by all ISDS operations.
//!
//! Reading helpers address elements in the ISDS namespace unless a namespace
//! is passed explicitly, reject duplicate singleton elements, and never include
//! response content in error messages.

use std::str::FromStr;

use quick_xml::Writer;
use quick_xml::events::{BytesText, Event};
use roxmltree::{Document, Node, ParsingOptions};

use crate::error::{Error, Result};
use crate::model::DataBoxId;
use crate::wire::ISDS_NS;

pub(crate) const XSI_NS: &str = "http://www.w3.org/2001/XMLSchema-instance";

/// Upper bound on parsed nodes; ISDS responses stay far below it.
const MAX_NODES: u32 = 65_536;
/// Upper bound on attributes per element. `roxmltree` checks duplicate
/// attributes quadratically and does not count them toward `MAX_NODES`.
const MAX_ATTRIBUTES_PER_ELEMENT: usize = 256;
/// Upper bound on attributes in the whole document.
const MAX_ATTRIBUTES: usize = MAX_NODES as usize;
/// Upper bound on namespace declarations in the whole document. Resolving
/// namespaces costs `roxmltree` time proportional to nesting depth times the
/// declarations in scope; ISDS responses use a handful.
const MAX_NAMESPACE_DECLARATIONS: usize = 256;

pub(crate) type XmlWriter = Writer<Vec<u8>>;
pub(crate) type XmlResult = std::io::Result<()>;

pub(crate) fn text_element(writer: &mut XmlWriter, name: &str, value: &str) -> XmlResult {
    writer
        .create_element(name)
        .write_text_content(BytesText::new(value))?;
    Ok(())
}

pub(crate) fn element(
    writer: &mut XmlWriter,
    name: &str,
    write_contents: impl FnOnce(&mut XmlWriter) -> XmlResult,
) -> XmlResult {
    writer
        .create_element(name)
        .write_inner_content(write_contents)?;
    Ok(())
}

/// Writes a value, or an `xsi:nil` element when the value is absent.
pub(crate) fn nillable_text_element(
    writer: &mut XmlWriter,
    name: &str,
    value: Option<&str>,
) -> XmlResult {
    if let Some(value) = value {
        return text_element(writer, name, value);
    }
    writer
        .create_element(name)
        .with_attribute(("xsi:nil", "true"))
        .write_empty()?;
    Ok(())
}

/// Writes a displayable value, or an `xsi:nil` element when it is absent.
pub(crate) fn nillable_value(
    writer: &mut XmlWriter,
    name: &str,
    value: Option<impl ToString>,
) -> XmlResult {
    nillable_text_element(
        writer,
        name,
        value.map(|value| value.to_string()).as_deref(),
    )
}

pub(crate) fn xml_bool(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

/// Parses an untrusted response with resource limits and without DTD support.
pub(crate) fn parse_document(xml: &str) -> Result<Document<'_>> {
    check_attribute_limits(xml)?;
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: MAX_NODES,
        ..ParsingOptions::default()
    };
    Document::parse_with_options(xml, options).map_err(|error| match error {
        roxmltree::Error::NodesLimitReached => {
            Error::invalid_response("XML response exceeds the node limit")
        }
        _ => malformed(),
    })
}

/// Rejects attribute and namespace shapes that make `roxmltree` slow, using a
/// cheap streaming pass before the tree is built.
fn check_attribute_limits(xml: &str) -> Result<()> {
    let too_many = || Error::invalid_response("XML response exceeds the attribute limit");
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut attributes_total = 0_usize;
    let mut namespace_declarations = 0_usize;
    loop {
        let element = match reader.read_event().map_err(|_| malformed())? {
            Event::Eof => return Ok(()),
            Event::Start(element) | Event::Empty(element) => element,
            _ => continue,
        };
        let mut attributes = element.attributes();
        attributes.with_checks(false);
        let mut count = 0_usize;
        for attribute in attributes {
            let attribute = attribute.map_err(|_| malformed())?;
            count += 1;
            let key = attribute.key.as_ref();
            if key == "xmlns" || key.starts_with("xmlns:") {
                namespace_declarations += 1;
            }
        }
        attributes_total += count;
        if count > MAX_ATTRIBUTES_PER_ELEMENT || attributes_total > MAX_ATTRIBUTES {
            return Err(too_many());
        }
        if namespace_declarations > MAX_NAMESPACE_DECLARATIONS {
            return Err(Error::invalid_response(
                "XML response exceeds the namespace declaration limit",
            ));
        }
    }
}

fn malformed() -> Error {
    Error::invalid_response("malformed XML response")
}

pub(crate) fn has_name(node: Node<'_, '_>, namespace: &str, name: &str) -> bool {
    node.is_element()
        && node.tag_name().namespace() == Some(namespace)
        && node.tag_name().name() == name
}

/// Returns the single child element with the given namespace and name.
pub(crate) fn child_in<'a, 'input>(
    node: Node<'a, 'input>,
    namespace: &str,
    name: &str,
) -> Result<Option<Node<'a, 'input>>> {
    let mut matches = node
        .children()
        .filter(|candidate| has_name(*candidate, namespace, name));
    let first = matches.next();
    if matches.next().is_some() {
        return Err(Error::invalid_response(format!(
            "XML element {name} occurs more than once"
        )));
    }
    Ok(first)
}

/// Returns the single ISDS child element with the given name.
pub(crate) fn child<'a, 'input>(
    node: Node<'a, 'input>,
    name: &str,
) -> Result<Option<Node<'a, 'input>>> {
    child_in(node, ISDS_NS, name)
}

/// Returns a required, non-nil ISDS child element.
pub(crate) fn required_child<'a, 'input>(
    node: Node<'a, 'input>,
    name: &str,
) -> Result<Node<'a, 'input>> {
    child(node, name)?
        .filter(|element| !is_nil(*element))
        .ok_or_else(|| Error::invalid_response(format!("{name} is missing")))
}

/// Returns all ISDS child elements with the given name.
pub(crate) fn children<'a, 'input>(
    node: Node<'a, 'input>,
    name: &str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children()
        .filter(move |candidate| has_name(*candidate, ISDS_NS, name))
}

pub(crate) fn is_nil(node: Node<'_, '_>) -> bool {
    node.attribute((XSI_NS, "nil"))
        .is_some_and(|value| value == "true" || value == "1")
}

/// Returns element text, or `None` when the element is absent or `xsi:nil`.
pub(crate) fn optional_text(node: Node<'_, '_>, name: &str) -> Result<Option<String>> {
    let Some(element) = child(node, name)? else {
        return Ok(None);
    };
    let content = simple_content(element, name)?;
    if is_nil(element) {
        if !content.is_empty() {
            return Err(Error::invalid_response(format!(
                "nil XML element {name} contains text"
            )));
        }
        return Ok(None);
    }
    Ok(Some(content))
}

/// Returns non-empty element text.
pub(crate) fn required_text(node: Node<'_, '_>, name: &str) -> Result<String> {
    optional_text(node, name)?
        .filter(|text| !text.is_empty())
        .ok_or_else(|| Error::invalid_response(format!("required XML element {name} is missing")))
}

/// Returns the text of a present, non-nil element, which may be empty.
pub(crate) fn required_text_or_empty(node: Node<'_, '_>, name: &str) -> Result<String> {
    let element = child(node, name)?.ok_or_else(|| {
        Error::invalid_response(format!("required XML element {name} is missing"))
    })?;
    if is_nil(element) {
        return Err(Error::invalid_response(format!(
            "required XML element {name} is nil"
        )));
    }
    simple_content(element, name)
}

pub(crate) fn optional<T: FromStr>(node: Node<'_, '_>, name: &str) -> Result<Option<T>> {
    optional_text(node, name)?
        .map(|value| parse(&value, name))
        .transpose()
}

pub(crate) fn required<T: FromStr>(node: Node<'_, '_>, name: &str) -> Result<T> {
    parse(&required_text(node, name)?, name)
}

pub(crate) fn optional_bool(node: Node<'_, '_>, name: &str) -> Result<Option<bool>> {
    optional_text(node, name)?
        .map(|value| parse_bool(&value, name))
        .transpose()
}

pub(crate) fn optional_data_box_id(node: Node<'_, '_>, name: &str) -> Result<Option<DataBoxId>> {
    optional_text(node, name)?
        .map(|value| data_box_id(value, name))
        .transpose()
}

pub(crate) fn data_box_id(value: String, name: &str) -> Result<DataBoxId> {
    DataBoxId::new(value)
        .map_err(|_| Error::invalid_response(format!("{name} is not a valid data box ID")))
}

/// Parses an optional unqualified attribute.
pub(crate) fn optional_attribute<T: FromStr>(node: Node<'_, '_>, name: &str) -> Result<Option<T>> {
    node.attribute(name)
        .map(|value| parse(value, name))
        .transpose()
}

/// Concatenates text and CDATA children, rejecting nested elements.
pub(crate) fn simple_content(node: Node<'_, '_>, name: &str) -> Result<String> {
    let mut content = String::new();
    for child in node.children() {
        if child.is_element() {
            return Err(Error::invalid_response(format!(
                "XML element {name} contains a nested element"
            )));
        }
        if child.is_text()
            && let Some(text) = child.text()
        {
            content.push_str(text);
        }
    }
    Ok(content)
}

pub(crate) fn parse<T: FromStr>(value: &str, name: &str) -> Result<T> {
    value
        .trim()
        .parse()
        .map_err(|_| Error::invalid_response(format!("{name} has an invalid value")))
}

/// Parses the complete `xsd:boolean` lexical space.
pub(crate) fn parse_bool(value: &str, name: &str) -> Result<bool> {
    match value.trim() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err(Error::invalid_response(format!(
            "{name} is not an XML boolean"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_type_definitions_are_rejected() {
        let xml = r#"<!DOCTYPE r [<!ENTITY secret SYSTEM "file:///etc/passwd">]><r>&secret;</r>"#;
        assert!(matches!(
            parse_document(xml),
            Err(Error::InvalidResponse { .. })
        ));
    }

    #[test]
    fn node_and_attribute_limits_are_enforced() {
        let wide = format!("<r>{}</r>", "<x/>".repeat(MAX_NODES as usize));
        assert!(matches!(
            parse_document(&wide),
            Err(Error::InvalidResponse { ref message }) if message == "XML response exceeds the node limit"
        ));

        let attributes = |count: usize| -> String {
            (0..count).map(|index| format!(" a{index}=\"\"")).collect()
        };
        assert!(parse_document(&format!("<r{}/>", attributes(MAX_ATTRIBUTES_PER_ELEMENT))).is_ok());
        let many = format!("<r{}/>", attributes(MAX_ATTRIBUTES_PER_ELEMENT + 1));
        assert!(matches!(
            parse_document(&many),
            Err(Error::InvalidResponse { ref message }) if message == "XML response exceeds the attribute limit"
        ));
    }

    #[test]
    fn nested_namespace_declarations_are_rejected_before_tree_building() {
        let depth = MAX_NAMESPACE_DECLARATIONS + 1;
        let mut nested = String::new();
        for index in 0..depth {
            nested.push_str(&format!("<a xmlns:p{index}=\"urn:{index}\">"));
        }
        nested.push_str(&"</a>".repeat(depth));
        assert!(matches!(
            parse_document(&nested),
            Err(Error::InvalidResponse { ref message }) if message == "XML response exceeds the namespace declaration limit"
        ));
    }

    #[test]
    fn parse_errors_do_not_expose_response_tokens() {
        for xml in [
            "<r><SENSITIVE_RESPONSE_TOKEN></r>",
            "<r><secret:x>SENSITIVE_RESPONSE_TOKEN</secret:x></r>",
        ] {
            let Err(Error::InvalidResponse { message }) = parse_document(xml) else {
                panic!("expected invalid response");
            };
            assert_eq!(message, "malformed XML response");
        }
    }

    #[test]
    fn text_is_escaped_by_the_writer() {
        let mut writer = XmlWriter::new(Vec::new());
        text_element(&mut writer, "dbID", "Příliš & <žluťoučký>").unwrap();
        nillable_value(&mut writer, "empty", None::<i64>).unwrap();
        let xml = String::from_utf8(writer.into_inner()).unwrap();
        assert_eq!(
            xml,
            "<dbID>Příliš &amp; &lt;žluťoučký&gt;</dbID><empty xsi:nil=\"true\"/>"
        );
    }
}
