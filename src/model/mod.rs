mod credit;
mod data_box;
mod message;

pub use credit::{CreditEvent, CreditEventDetails, CreditInfo, CreditQuery, DataVaultChange};
pub use data_box::{DataBox, DataBoxId, DataBoxSearchResult, DataBoxState, DataBoxType};
pub use message::{
    Attachment, AttachmentRole, DeliveryEvent, DeliveryInfo, Message, MessageEnvelope,
    MessageEnvelopeDetails, MessageHash, MessageId, MessageIntegrity, MessageListQuery,
    MessageMetadata, MessageMode, MessagePage, MessageRecord, MessageState, MessageStatus,
    OutgoingMessage, PublishOwnId, SentMessage,
};

/// Implements the string conversions shared by validated identifier newtypes.
macro_rules! string_identifier {
    ($type:ident) => {
        impl $type {
            /// Returns the identifier as a string slice.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl AsRef<str> for $type {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }

        impl std::fmt::Display for $type {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }

        impl std::fmt::Debug for $type {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                std::fmt::Display::fmt(self, formatter)
            }
        }

        impl std::str::FromStr for $type {
            type Err = crate::Error;

            fn from_str(value: &str) -> crate::Result<Self> {
                Self::new(value)
            }
        }

        impl TryFrom<&str> for $type {
            type Error = crate::Error;

            fn try_from(value: &str) -> crate::Result<Self> {
                Self::new(value)
            }
        }

        impl TryFrom<String> for $type {
            type Error = crate::Error;

            fn try_from(value: String) -> crate::Result<Self> {
                Self::new(value)
            }
        }

        impl From<$type> for String {
            fn from(id: $type) -> Self {
                id.0
            }
        }

        #[cfg(feature = "serde")]
        impl serde::Serialize for $type {
            fn serialize<S: serde::Serializer>(
                &self,
                serializer: S,
            ) -> std::result::Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        #[cfg(feature = "serde")]
        impl<'de> serde::Deserialize<'de> for $type {
            fn deserialize<D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> std::result::Result<Self, D::Error> {
                let value = <String as serde::Deserialize>::deserialize(deserializer)?;
                Self::new(value).map_err(serde::de::Error::custom)
            }
        }
    };
}

/// Implements equality, hashing, and conversions for raw-code enums with an
/// `Other(String)` fallback, comparing values by their ISDS code so that
/// `Other("main")` equals the corresponding named variant.
macro_rules! code_enum_traits {
    ($type:ident) => {
        impl PartialEq for $type {
            fn eq(&self, other: &Self) -> bool {
                self.as_str() == other.as_str()
            }
        }

        impl Eq for $type {}

        impl std::hash::Hash for $type {
            fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
                self.as_str().hash(state);
            }
        }

        impl std::fmt::Display for $type {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }

        impl std::str::FromStr for $type {
            type Err = crate::Error;

            fn from_str(value: &str) -> crate::Result<Self> {
                Self::new(value)
            }
        }
    };
}

pub(crate) use {code_enum_traits, string_identifier};
