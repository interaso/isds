use jiff::civil::Date;
use roxmltree::Node;

use crate::error::Result;
use crate::model::{CreditEvent, CreditEventDetails, CreditInfo, CreditQuery, DataVaultChange};
use crate::wire::soap::{self, SoapVersion};
use crate::wire::xml;

pub(crate) fn credit_info_request(query: &CreditQuery) -> Vec<u8> {
    soap::request(SoapVersion::Soap11, "DataBoxCreditInfo", |writer| {
        xml::text_element(writer, "dbID", query.id().as_str())?;
        xml::nillable_value(writer, "ciFromDate", query.start())?;
        // The lowercase `d` is intentional and required by the official XSD.
        xml::nillable_value(writer, "ciTodate", query.end())
    })
}

pub(crate) fn decode_credit_info(response: Node<'_, '_>) -> Result<CreditInfo> {
    soap::status(response, "db")?.into_result()?;
    let mut events = Vec::new();
    if let Some(records) = xml::child(response, "ciRecords")? {
        for record in xml::children(records, "ciRecord") {
            if !xml::is_nil(record) {
                events.push(parse_credit_event(record)?);
            }
        }
    }
    Ok(CreditInfo {
        current_credit: xml::optional(response, "currentCredit")?,
        notification_email: xml::optional_text(response, "notifEmail")?,
        events,
    })
}

fn parse_credit_event(node: Node<'_, '_>) -> Result<CreditEvent> {
    Ok(CreditEvent {
        time: xml::required(node, "ciEventTime")?,
        event_type: xml::required(node, "ciEventType")?,
        credit_change: xml::required(node, "ciCreditChange")?,
        credit_after: xml::required(node, "ciCreditAfter")?,
        details: parse_event_details(node)?,
    })
}

/// Decodes the `gCiRecord` choice, which depends on the event type.
fn parse_event_details(node: Node<'_, '_>) -> Result<CreditEventDetails> {
    if let Some(transaction_id) = xml::optional_text(node, "ciTransID")? {
        return Ok(CreditEventDetails::Transaction { transaction_id });
    }

    if xml::child(node, "ciRecipientID")?.is_some() || xml::child(node, "ciPDZID")?.is_some() {
        return Ok(CreditEventDetails::PostalMessage {
            recipient_id: xml::data_box_id(
                xml::required_text(node, "ciRecipientID")?,
                "ciRecipientID",
            )?,
            postal_message_id: xml::required_text(node, "ciPDZID")?,
        });
    }

    if xml::child(node, "ciNewCapacity")?.is_some() {
        return Ok(CreditEventDetails::DataVault(DataVaultChange {
            new_capacity: xml::required(node, "ciNewCapacity")?,
            new_from: xml::required::<Date>(node, "ciNewFrom")?,
            new_to: xml::required::<Date>(node, "ciNewTo")?,
            old_capacity: xml::optional(node, "ciOldCapacity")?,
            old_from: xml::optional(node, "ciOldFrom")?,
            old_to: xml::optional(node, "ciOldTo")?,
            done_by: xml::optional_text(node, "ciDoneBy")?,
        }));
    }

    if let Some(done_by) = xml::optional_text(node, "ciDoneBy")? {
        return Ok(CreditEventDetails::Administrative { done_by });
    }

    Ok(CreditEventDetails::Unknown)
}

#[cfg(test)]
mod tests {
    use crate::model::DataBoxId;

    use super::*;

    fn query() -> CreditQuery {
        CreditQuery::current(DataBoxId::new("egtk37z").unwrap())
    }

    #[test]
    fn current_credit_request_uses_nil_dates_and_exact_todate_spelling() {
        let xml = String::from_utf8(credit_info_request(&query())).unwrap();
        assert!(xml.contains("<dbID>egtk37z</dbID>"));
        assert!(xml.contains("<ciFromDate xsi:nil=\"true\"/>"));
        assert!(xml.contains("<ciTodate xsi:nil=\"true\"/>"));
        assert!(!xml.contains("ciToDate"));
    }

    #[test]
    fn parses_current_credit_without_inventing_history() {
        let xml = br#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">
          <soap:Body><DataBoxCreditInfoResponse xmlns="http://isds.czechpoint.cz/v20">
            <currentCredit>12345</currentCredit><notifEmail>credit@example.test</notifEmail>
            <dbStatus><dbStatusCode>0000</dbStatusCode><dbStatusMessage>OK</dbStatusMessage></dbStatus>
          </DataBoxCreditInfoResponse></soap:Body></soap:Envelope>"#;
        let info = soap::decode(xml, "DataBoxCreditInfoResponse", decode_credit_info).unwrap();
        assert_eq!(info.current_credit, Some(12_345));
        assert_eq!(
            info.notification_email.as_deref(),
            Some("credit@example.test")
        );
        assert!(info.events.is_empty());
    }

    #[test]
    fn parses_transaction_and_data_vault_history_branches() {
        let xml = br#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">
          <soap:Body><DataBoxCreditInfoResponse xmlns="http://isds.czechpoint.cz/v20"
            xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
            <currentCredit>9000</currentCredit><ciRecords>
              <ciRecord><ciEventTime>2026-11-19T12:30:00+01:00</ciEventTime>
                <ciEventType>1</ciEventType><ciCreditChange>10000</ciCreditChange>
                <ciCreditAfter>10000</ciCreditAfter><ciTransID>transaction-1</ciTransID></ciRecord>
              <ciRecord><ciEventTime>2026-11-19T13:30:00+01:00</ciEventTime>
                <ciEventType>4</ciEventType><ciCreditChange>-1000</ciCreditChange>
                <ciCreditAfter>9000</ciCreditAfter><ciNewCapacity>20</ciNewCapacity>
                <ciNewFrom>2026-12-01</ciNewFrom><ciNewTo>2027-12-01</ciNewTo>
                <ciOldCapacity>10</ciOldCapacity><ciOldFrom xsi:nil="true"/>
                <ciOldTo xsi:nil="true"/><ciDoneBy>synthetic-admin</ciDoneBy></ciRecord>
            </ciRecords>
            <dbStatus><dbStatusCode>0000</dbStatusCode><dbStatusMessage>OK</dbStatusMessage></dbStatus>
          </DataBoxCreditInfoResponse></soap:Body></soap:Envelope>"#;
        let info = soap::decode(xml, "DataBoxCreditInfoResponse", decode_credit_info).unwrap();
        assert_eq!(info.events.len(), 2);
        assert!(matches!(
            &info.events[0].details,
            CreditEventDetails::Transaction { transaction_id } if transaction_id == "transaction-1"
        ));
        assert_eq!(info.events[0].time.to_string(), "2026-11-19T11:30:00Z");
        let CreditEventDetails::DataVault(change) = &info.events[1].details else {
            panic!("expected data vault change");
        };
        assert_eq!(change.new_capacity, 20);
        assert_eq!(change.old_capacity, Some(10));
        assert_eq!(change.old_from, None);
    }

    #[test]
    fn history_query_rejects_reversed_and_overlong_intervals() {
        let id = DataBoxId::new("egtk37z").unwrap();
        let from = Date::constant(2026, 1, 1);
        assert!(CreditQuery::history(id.clone(), from, Date::constant(2025, 12, 31)).is_err());
        assert!(CreditQuery::history(id.clone(), from, Date::constant(2027, 1, 1)).is_ok());
        assert!(CreditQuery::history(id, from, Date::constant(2027, 1, 2)).is_err());
    }
}
