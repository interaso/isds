use roxmltree::Node;

use crate::error::{Error, Result};
use crate::model::{DataBox, DataBoxId, DataBoxSearchResult, DataBoxState, DataBoxType};
use crate::wire::soap::{self, SoapVersion};
use crate::wire::xml::{self, XmlResult, XmlWriter, nillable_text_element, nillable_value};

pub(crate) fn check_data_box_request(id: &DataBoxId) -> Vec<u8> {
    soap::request(SoapVersion::Soap11, "CheckDataBox", |writer| {
        xml::text_element(writer, "dbID", id.as_str())
    })
}

pub(crate) fn decode_check_data_box(response: Node<'_, '_>) -> Result<DataBoxState> {
    soap::status(response, "db")?.into_result()?;
    Ok(DataBoxState::from_code(xml::required(response, "dbState")?))
}

pub(crate) fn owner_info_request() -> Vec<u8> {
    soap::request(SoapVersion::Soap11, "GetOwnerInfoFromLogin2", |writer| {
        xml::text_element(writer, "dbDummy", "")
    })
}

pub(crate) fn decode_owner_info(response: Node<'_, '_>) -> Result<DataBox> {
    soap::status(response, "db")?.into_result()?;
    parse_data_box(xml::required_child(response, "dbOwnerInfo")?)
}

pub(crate) fn find_data_boxes_request(query: &DataBox) -> Result<Vec<u8>> {
    if query
        .data_box_type
        .as_ref()
        .is_some_and(|value| value.as_str().is_empty())
    {
        return Err(Error::invalid_input(
            "data_box_type",
            "data box type must not be empty",
        ));
    }
    Ok(soap::request(
        SoapVersion::Soap11,
        "FindDataBox2",
        |writer| {
            xml::element(writer, "dbOwnerInfo", |writer| {
                write_data_box(writer, query)
            })
        },
    ))
}

pub(crate) fn decode_find_data_boxes(response: Node<'_, '_>) -> Result<DataBoxSearchResult> {
    let status = soap::status(response, "db")?;
    let (truncated, postal_delivery_restricted) = match status.code.as_str() {
        "0000" => (false, false),
        "0002" => return Ok(DataBoxSearchResult::default()),
        "0003" => (true, false),
        "0009" => (false, true),
        _ => return Err(status.into_error()),
    };

    let mut boxes = Vec::new();
    if let Some(results) = xml::child(response, "dbResults")? {
        for owner in xml::children(results, "dbOwnerInfo") {
            boxes.push(parse_data_box(owner)?);
        }
    }
    Ok(DataBoxSearchResult {
        boxes,
        truncated,
        postal_delivery_restricted,
    })
}

/// Writes every `tDbOwnerInfoExt2` element in schema order; unset fields are nil.
fn write_data_box(writer: &mut XmlWriter, data: &DataBox) -> XmlResult {
    nillable_text_element(writer, "dbID", data.id.as_ref().map(DataBoxId::as_str))?;
    if let Some(value) = data.identified_in_population_register {
        xml::text_element(writer, "aifoIsds", xml::xml_bool(value))?;
    }
    nillable_text_element(
        writer,
        "dbType",
        data.data_box_type.as_ref().map(DataBoxType::as_str),
    )?;
    nillable_text_element(writer, "ic", data.identification_number.as_deref())?;
    nillable_text_element(writer, "pnGivenNames", data.given_names.as_deref())?;
    nillable_text_element(writer, "pnLastName", data.surname.as_deref())?;
    nillable_text_element(writer, "firmName", data.business_name.as_deref())?;
    nillable_value(writer, "biDate", data.birth_date)?;
    nillable_text_element(writer, "biCity", data.birth_city.as_deref())?;
    nillable_text_element(writer, "biCounty", data.birth_district.as_deref())?;
    nillable_text_element(writer, "biState", data.birth_country.as_deref())?;
    nillable_text_element(writer, "adCode", data.address_code.as_deref())?;
    nillable_text_element(writer, "adCity", data.address_city.as_deref())?;
    nillable_text_element(writer, "adDistrict", data.address_district.as_deref())?;
    nillable_text_element(writer, "adStreet", data.address_street.as_deref())?;
    nillable_text_element(
        writer,
        "adNumberInStreet",
        data.address_orientation_number.as_deref(),
    )?;
    nillable_text_element(
        writer,
        "adNumberInMunicipality",
        data.address_house_number.as_deref(),
    )?;
    nillable_text_element(writer, "adZipCode", data.address_postal_code.as_deref())?;
    nillable_text_element(writer, "adState", data.address_country.as_deref())?;
    nillable_text_element(writer, "nationality", data.nationality.as_deref())?;
    nillable_text_element(writer, "dbIdOVM", data.public_authority_id.as_deref())?;
    nillable_value(writer, "dbState", data.state.map(DataBoxState::code))?;
    nillable_text_element(
        writer,
        "dbOpenAddressing",
        data.open_addressing.map(xml::xml_bool),
    )?;
    nillable_text_element(
        writer,
        "dbUpperID",
        data.superior_data_box_id.as_ref().map(DataBoxId::as_str),
    )?;
    Ok(())
}

fn parse_data_box(node: Node<'_, '_>) -> Result<DataBox> {
    Ok(DataBox {
        id: xml::optional_data_box_id(node, "dbID")?,
        identified_in_population_register: xml::optional_bool(node, "aifoIsds")?,
        data_box_type: xml::optional_text(node, "dbType")?
            .map(|value| {
                DataBoxType::new(value)
                    .map_err(|_| Error::invalid_response("dbType has an invalid value"))
            })
            .transpose()?,
        identification_number: xml::optional_text(node, "ic")?,
        given_names: xml::optional_text(node, "pnGivenNames")?,
        surname: xml::optional_text(node, "pnLastName")?,
        business_name: xml::optional_text(node, "firmName")?,
        birth_date: xml::optional(node, "biDate")?,
        birth_city: xml::optional_text(node, "biCity")?,
        birth_district: xml::optional_text(node, "biCounty")?,
        birth_country: xml::optional_text(node, "biState")?,
        address_code: xml::optional_text(node, "adCode")?,
        address_city: xml::optional_text(node, "adCity")?,
        address_district: xml::optional_text(node, "adDistrict")?,
        address_street: xml::optional_text(node, "adStreet")?,
        address_orientation_number: xml::optional_text(node, "adNumberInStreet")?,
        address_house_number: xml::optional_text(node, "adNumberInMunicipality")?,
        address_postal_code: xml::optional_text(node, "adZipCode")?,
        address_country: xml::optional_text(node, "adState")?,
        nationality: xml::optional_text(node, "nationality")?,
        public_authority_id: xml::optional_text(node, "dbIdOVM")?,
        state: xml::optional(node, "dbState")?.map(DataBoxState::from_code),
        open_addressing: xml::optional_bool(node, "dbOpenAddressing")?,
        superior_data_box_id: xml::optional_data_box_id(node, "dbUpperID")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_uses_the_isds_namespace() {
        let id = DataBoxId::new("egtk37z").unwrap();
        let xml = String::from_utf8(check_data_box_request(&id)).unwrap();
        assert!(xml.contains("xmlns:soap=\"http://schemas.xmlsoap.org/soap/envelope/\""));
        assert!(xml.contains("xmlns=\"http://isds.czechpoint.cz/v20\""));
        assert!(xml.contains("<CheckDataBox "));
        assert!(xml.contains("<dbID>egtk37z</dbID>"));
    }

    #[test]
    fn response_accepts_different_namespace_prefixes() {
        let xml = br#"<?xml version="1.0"?>
            <s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/">
              <s:Body>
                <i:CheckDataBoxResponse xmlns:i="http://isds.czechpoint.cz/v20">
                  <i:dbState>1</i:dbState>
                  <i:dbStatus>
                    <i:dbStatusCode>0000</i:dbStatusCode>
                    <i:dbStatusMessage>OK</i:dbStatusMessage>
                  </i:dbStatus>
                </i:CheckDataBoxResponse>
              </s:Body>
            </s:Envelope>"#;
        let state = soap::decode(xml, "CheckDataBoxResponse", decode_check_data_box).unwrap();
        assert!(state.is_active());
    }

    #[test]
    fn exact_lookup_emits_all_required_nillable_fields() {
        let query = DataBox::by_id(DataBoxId::new("egtk37z").unwrap());
        let xml = String::from_utf8(find_data_boxes_request(&query).unwrap()).unwrap();
        assert!(xml.contains("<dbID>egtk37z</dbID>"));
        assert!(xml.contains("<dbType xsi:nil=\"true\"/>"));
        assert!(xml.contains("<biDate xsi:nil=\"true\"/>"));
        assert!(xml.contains("<dbUpperID xsi:nil=\"true\"/>"));
        assert!(!xml.contains("<aifoIsds"));
        let db_type = xml.find("<dbType").unwrap();
        let firm_name = xml.find("<firmName").unwrap();
        let upper_id = xml.find("<dbUpperID").unwrap();
        assert!(db_type < firm_name && firm_name < upper_id);
    }

    #[test]
    fn empty_custom_data_box_type_is_rejected_but_future_codes_are_preserved() {
        let empty = DataBox {
            data_box_type: Some(DataBoxType::Other(String::new())),
            ..DataBox::default()
        };
        assert!(matches!(
            find_data_boxes_request(&empty),
            Err(Error::InvalidInput {
                field: "data_box_type",
                ..
            })
        ));

        let future = DataBox {
            data_box_type: Some(DataBoxType::Other("FUTURE".to_owned())),
            ..DataBox::default()
        };
        let xml = String::from_utf8(find_data_boxes_request(&future).unwrap()).unwrap();
        assert!(xml.contains("<dbType>FUTURE</dbType>"));
    }

    #[test]
    fn owner_info_handles_nil_and_typed_values() {
        let xml = br#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">
          <soap:Body><GetOwnerInfoFromLogin2Response xmlns="http://isds.czechpoint.cz/v20"
            xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
            <dbOwnerInfo>
              <dbID>egtk37z</dbID><dbType>PO</dbType><ic>12345678</ic>
              <pnGivenNames xsi:nil="true"/><pnLastName xsi:nil="true"/>
              <firmName>Synthetic &amp; Test</firmName><biDate xsi:nil="true"/>
              <dbState>1</dbState><dbOpenAddressing>false</dbOpenAddressing>
            </dbOwnerInfo>
            <dbStatus><dbStatusCode>0000</dbStatusCode><dbStatusMessage>OK</dbStatusMessage></dbStatus>
          </GetOwnerInfoFromLogin2Response></soap:Body></soap:Envelope>"#;
        let owner = soap::decode(xml, "GetOwnerInfoFromLogin2Response", decode_owner_info).unwrap();
        assert_eq!(owner.id.unwrap().as_str(), "egtk37z");
        assert_eq!(owner.data_box_type, Some(DataBoxType::LegalEntity));
        assert_eq!(owner.business_name.as_deref(), Some("Synthetic & Test"));
        assert_eq!(owner.given_names, None);
        assert_eq!(owner.state, Some(DataBoxState::ACTIVE));
        assert_eq!(owner.open_addressing, Some(false));
    }

    #[test]
    fn lookup_distinguishes_empty_truncated_and_failed_results() {
        let empty = br#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">
          <soap:Body><FindDataBox2Response xmlns="http://isds.czechpoint.cz/v20">
            <dbStatus><dbStatusCode>0002</dbStatusCode><dbStatusMessage>No result</dbStatusMessage></dbStatus>
          </FindDataBox2Response></soap:Body></soap:Envelope>"#;
        let result = soap::decode(empty, "FindDataBox2Response", decode_find_data_boxes).unwrap();
        assert!(result.boxes.is_empty());
        assert!(!result.truncated);

        let restricted = br#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">
          <soap:Body><FindDataBox2Response xmlns="http://isds.czechpoint.cz/v20">
            <dbStatus><dbStatusCode>0009</dbStatusCode><dbStatusMessage>PDZ restricted</dbStatusMessage></dbStatus>
          </FindDataBox2Response></soap:Body></soap:Envelope>"#;
        let result =
            soap::decode(restricted, "FindDataBox2Response", decode_find_data_boxes).unwrap();
        assert!(result.boxes.is_empty());
        assert!(result.postal_delivery_restricted);

        let failed = br#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">
          <soap:Body><FindDataBox2Response xmlns="http://isds.czechpoint.cz/v20">
            <dbStatus><dbStatusCode>1000</dbStatusCode><dbStatusMessage>Denied</dbStatusMessage></dbStatus>
          </FindDataBox2Response></soap:Body></soap:Envelope>"#;
        let error =
            soap::decode(failed, "FindDataBox2Response", decode_find_data_boxes).unwrap_err();
        assert!(matches!(error, Error::Service(ref service) if service.code() == "1000"));
    }
}
