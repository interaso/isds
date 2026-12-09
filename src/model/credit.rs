use jiff::civil::Date;
use jiff::{Span, Timestamp};

use crate::error::{Error, Result};
use crate::model::DataBoxId;

/// Query for current data box credit or a bounded credit-history interval.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreditQuery {
    id: DataBoxId,
    start: Option<Date>,
    end: Option<Date>,
}

impl CreditQuery {
    /// Creates a query that returns only the current credit.
    #[must_use]
    pub fn current(id: DataBoxId) -> Self {
        Self {
            id,
            start: None,
            end: None,
        }
    }

    /// Creates a credit-history query for `start..end`.
    ///
    /// Dates denote Czech-local midnight (`Europe/Prague`). `end` is exclusive:
    /// use tomorrow's date to include today's events.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] when `end` precedes `start` or the
    /// interval exceeds the 12 months permitted by ISDS.
    ///
    /// # Examples
    ///
    /// ```
    /// use isds::{CreditQuery, DataBoxId};
    /// use jiff::civil::date;
    ///
    /// let id = DataBoxId::new("n94k37v")?;
    /// let query = CreditQuery::history(id, date(2026, 1, 1), date(2026, 2, 1))?;
    /// assert_eq!(query.end(), Some(date(2026, 2, 1)));
    /// # Ok::<(), isds::Error>(())
    /// ```
    pub fn history(id: DataBoxId, start: Date, end: Date) -> Result<Self> {
        if end < start {
            return Err(Error::invalid_input(
                "end",
                "the end date must not precede the start date",
            ));
        }
        let maximum = start
            .checked_add(Span::new().years(1))
            .map_err(|error| Error::invalid_input("start", error.to_string()))?;
        if end > maximum {
            return Err(Error::invalid_input(
                "end",
                "the history interval must not exceed 12 months",
            ));
        }
        Ok(Self {
            id,
            start: Some(start),
            end: Some(end),
        })
    }

    /// Returns the data box whose credit is queried.
    #[must_use]
    pub fn id(&self) -> &DataBoxId {
        &self.id
    }

    /// Returns the inclusive history start date, if this is a history query.
    #[must_use]
    pub fn start(&self) -> Option<Date> {
        self.start
    }

    /// Returns the exclusive history end date, if this is a history query.
    #[must_use]
    pub fn end(&self) -> Option<Date> {
        self.end
    }
}

/// Current credit and requested credit-history events.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct CreditInfo {
    /// Current credit in haléře; `None` when ISDS does not report a credit account.
    pub current_credit: Option<i64>,
    /// Notification e-mail address associated with the credit account.
    pub notification_email: Option<String>,
    /// Credit-history events, empty for a current-credit-only query.
    pub events: Vec<CreditEvent>,
}

/// One credit-account event.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct CreditEvent {
    /// Event timestamp, including the offset supplied by ISDS.
    pub time: Timestamp,
    /// Raw ISDS event type code.
    pub event_type: i64,
    /// Credit change in haléře.
    pub credit_change: i64,
    /// Credit balance after this event in haléře.
    pub credit_after: i64,
    /// Event-type-specific details.
    pub details: CreditEventDetails,
}

/// Additional data associated with a credit event.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum CreditEventDetails {
    /// A credit transaction associated with event types 1 and 2.
    Transaction {
        /// ISDS transaction identifier.
        transaction_id: String,
    },
    /// A postal data message charge associated with event type 3.
    PostalMessage {
        /// Recipient data box ID.
        recipient_id: DataBoxId,
        /// Postal data message identifier.
        postal_message_id: String,
    },
    /// A Datový trezor capacity change associated with event type 4.
    DataVault(DataVaultChange),
    /// An administrative event containing only its operator.
    Administrative {
        /// User or system that performed the event.
        done_by: String,
    },
    /// No currently recognized event-specific payload was present.
    Unknown,
}

/// Details of a Datový trezor capacity change.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct DataVaultChange {
    /// New capacity in the unit defined by ISDS.
    pub new_capacity: i64,
    /// Start date of the new capacity.
    pub new_from: Date,
    /// End date of the new capacity.
    pub new_to: Date,
    /// Previous capacity, if supplied.
    pub old_capacity: Option<i64>,
    /// Start date of the previous capacity.
    pub old_from: Option<Date>,
    /// End date of the previous capacity.
    pub old_to: Option<Date>,
    /// User or system that performed the change.
    pub done_by: Option<String>,
}
