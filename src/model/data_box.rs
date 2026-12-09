use jiff::civil::Date;

use crate::error::{Error, Result};
use crate::model::{code_enum_traits, string_identifier};

const ID_ALPHABET: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";

/// A validated seven-character ISDS data box identifier (`dbID`).
///
/// With the `serde` feature, this serializes as a string and deserialization
/// performs the same validation as [`DataBoxId::new`].
///
/// # Examples
///
/// ```
/// let id = isds::DataBoxId::new("n94k37v")?;
/// assert_eq!(id.to_string(), "n94k37v");
/// assert!(isds::DataBoxId::new("n94k37x").is_err()); // wrong check character
/// # Ok::<(), isds::Error>(())
/// ```
#[derive(Clone, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct DataBoxId(String);

impl DataBoxId {
    /// Validates a data box ID, including its Luhn mod 32 check character.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] when the value is not seven characters of
    /// the ISDS alphabet or its check character is wrong.
    pub fn new(value: impl Into<String>) -> Result<Self> {
        let value = value.into();
        validate_id(&value)?;
        Ok(Self(value))
    }
}

string_identifier!(DataBoxId);

/// The type of a data box (`dbType`), with raw storage for specialized or future types.
///
/// Values compare by their ISDS code, so `Other("FO")` equals `NaturalPerson`.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum DataBoxType {
    /// A natural person (`FO`).
    NaturalPerson,
    /// A self-employed person (`PFO`).
    SelfEmployedPerson,
    /// A legal entity (`PO`).
    LegalEntity,
    /// A public authority (`OVM`).
    PublicAuthority,
    /// A specialized subtype such as `PFO_ADVOK`, or a type introduced later.
    Other(String),
}

impl DataBoxType {
    /// Converts a non-empty ISDS data box type code into a typed value.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] when the code is empty.
    pub fn new(value: impl Into<String>) -> Result<Self> {
        let value = value.into();
        Ok(match value.as_str() {
            "" => {
                return Err(Error::invalid_input(
                    "data_box_type",
                    "data box type must not be empty",
                ));
            }
            "FO" => Self::NaturalPerson,
            "PFO" => Self::SelfEmployedPerson,
            "PO" => Self::LegalEntity,
            "OVM" => Self::PublicAuthority,
            _ => Self::Other(value),
        })
    }

    /// Returns the raw ISDS data box type code.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::NaturalPerson => "FO",
            Self::SelfEmployedPerson => "PFO",
            Self::LegalEntity => "PO",
            Self::PublicAuthority => "OVM",
            Self::Other(value) => value,
        }
    }
}

code_enum_traits!(DataBoxType);

/// Data box and owner details, also used as filters for `FindDataBox2`.
///
/// Start with [`DataBox::default`] or [`DataBox::by_id`] and set only the desired
/// search fields. Unset fields are encoded as `xsi:nil`. Response fields can be
/// absent when the caller may not see them or when they do not apply to the
/// data box type.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DataBox {
    /// Data box ID (`dbID`).
    pub id: Option<DataBoxId>,
    /// Whether a personal data box owner is identified in the basic population
    /// register (`aifoIsds`).
    pub identified_in_population_register: Option<bool>,
    /// Data box type (`dbType`).
    pub data_box_type: Option<DataBoxType>,
    /// Company identification number, IČO or a foreign equivalent (`ic`).
    pub identification_number: Option<String>,
    /// All given names of a natural person (`pnGivenNames`).
    pub given_names: Option<String>,
    /// Surname of a natural person (`pnLastName`).
    pub surname: Option<String>,
    /// Legal entity or business name (`firmName`).
    pub business_name: Option<String>,
    /// Date of birth (`biDate`).
    pub birth_date: Option<Date>,
    /// City of birth (`biCity`).
    pub birth_city: Option<String>,
    /// District (okres) of birth (`biCounty`).
    pub birth_district: Option<String>,
    /// Country of birth (`biState`).
    pub birth_country: Option<String>,
    /// RÚIAN address-point code (`adCode`).
    pub address_code: Option<String>,
    /// Address city (`adCity`).
    pub address_city: Option<String>,
    /// Address city district (`adDistrict`).
    pub address_district: Option<String>,
    /// Address street (`adStreet`).
    pub address_street: Option<String>,
    /// Orientation number, "číslo orientační" (`adNumberInStreet`).
    pub address_orientation_number: Option<String>,
    /// House number, "číslo popisné" (`adNumberInMunicipality`).
    pub address_house_number: Option<String>,
    /// Postal code (`adZipCode`).
    pub address_postal_code: Option<String>,
    /// Address country (`adState`).
    pub address_country: Option<String>,
    /// Nationality or legal-entity registration country (`nationality`).
    pub nationality: Option<String>,
    /// Identifier from the Register of Public Authorities (`dbIdOVM`).
    pub public_authority_id: Option<String>,
    /// Data box state (`dbState`); only the active state permits delivery.
    pub state: Option<DataBoxState>,
    /// Whether a non-public-authority data box accepts messages from other
    /// non-public-authority senders (`dbOpenAddressing`).
    pub open_addressing: Option<bool>,
    /// ID of the superior public-authority data box (`dbUpperID`).
    pub superior_data_box_id: Option<DataBoxId>,
}

impl DataBox {
    /// Creates an exact-ID data box lookup filter.
    #[must_use]
    pub fn by_id(id: DataBoxId) -> Self {
        Self {
            id: Some(id),
            ..Self::default()
        }
    }
}

/// Results of a data box lookup.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub struct DataBoxSearchResult {
    /// Returned data box records.
    pub boxes: Vec<DataBox>,
    /// Whether ISDS truncated the result set (status `0003`).
    pub truncated: bool,
    /// Whether a found non-public-authority box cannot receive the caller's
    /// postal data message (informational status `0009`).
    ///
    /// This does not describe availability for ordinary data messages.
    pub postal_delivery_restricted: bool,
}

/// A raw data box state code (`dbState`).
///
/// The ISDS schema defines only `1` as the active state; other codes are
/// retained unchanged so newer states do not break decoding.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct DataBoxState(i32);

impl DataBoxState {
    /// The active state (`1`).
    pub const ACTIVE: Self = Self(1);

    /// Wraps a raw ISDS state code.
    #[must_use]
    pub fn from_code(code: i32) -> Self {
        Self(code)
    }

    /// Returns the raw ISDS state code.
    #[must_use]
    pub fn code(self) -> i32 {
        self.0
    }

    /// Returns whether this is the active state (`1`).
    #[must_use]
    pub fn is_active(self) -> bool {
        self == Self::ACTIVE
    }
}

fn validate_id(value: &str) -> Result<()> {
    let invalid = |message| Err(Error::invalid_input("data_box_id", message));
    let Ok::<&[u8; 7], _>([data @ .., check]) = value.as_bytes().try_into() else {
        return invalid("a data box ID must contain exactly seven ASCII characters");
    };
    let Some(digits) = data
        .iter()
        .map(|byte| ID_ALPHABET.iter().position(|item| item == byte))
        .collect::<Option<Vec<_>>>()
    else {
        return invalid("data box ID contains a character outside the ISDS alphabet");
    };
    // Luhn mod 32: every second digit is doubled and its base-32 digits summed.
    let sum: usize = digits
        .iter()
        .enumerate()
        .map(|(index, &digit)| {
            if index % 2 == 1 {
                let doubled = digit * 2;
                doubled / 32 + doubled % 32
            } else {
                digit
            }
        })
        .sum();
    if *check != ID_ALPHABET[(32 - sum % 32) % 32] {
        return invalid("data box ID has an invalid check character");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_ids() {
        for id in ["egtk37z", "n94k37v", "djwk5ns"] {
            assert_eq!(DataBoxId::new(id).unwrap().as_str(), id);
        }
    }

    #[test]
    fn rejects_invalid_checksum_and_characters() {
        for id in ["egtk37x", "EGTK37Z", "egtk37", "egtk37zz", "", "egtk3řz"] {
            assert!(DataBoxId::new(id).is_err(), "{id}");
        }
    }

    #[test]
    fn preserves_unknown_state_codes() {
        let state = DataBoxState::from_code(99);
        assert_eq!(state.code(), 99);
        assert!(!state.is_active());
        assert!(DataBoxState::from_code(1).is_active());
    }

    #[test]
    fn data_box_type_maps_base_types_and_compares_by_code() {
        for (raw, expected) in [
            ("FO", DataBoxType::NaturalPerson),
            ("PFO", DataBoxType::SelfEmployedPerson),
            ("PO", DataBoxType::LegalEntity),
            ("OVM", DataBoxType::PublicAuthority),
        ] {
            let value: DataBoxType = raw.parse().unwrap();
            assert_eq!(value, expected);
            assert_eq!(value.to_string(), raw);
            assert_eq!(DataBoxType::Other(raw.to_owned()), expected);
        }

        for raw in ["PFO_ADVOK", "OVM_NOTAR", "FUTURE_TYPE"] {
            let value = DataBoxType::new(raw).unwrap();
            assert_eq!(value, DataBoxType::Other(raw.to_owned()));
            assert_eq!(value.as_str(), raw);
        }
        assert!(DataBoxType::new("").is_err());
    }
}
