# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0] - 2026-12-09

### Added

- Re-exported the public-API dependencies as `isds::jiff`, `isds::bytes`, and `isds::mime`.
- `MessageStatus` (state, delivery and acceptance times, attachment size and count, message type, mode, and special-message flag) and `MessageIntegrity` (hash and qualified timestamp), shared by all received-message models.
- Public `MessageState::from_code`, `DataBoxState::from_code`, `DataBoxState::ACTIVE`, `AttachmentRole::new`, and `FromStr`/`Display` for `AttachmentRole`.
- `PartialEq`/`Eq` for `Attachment`, `OutgoingMessage`, `Message`, `MessageEnvelopeDetails`, and `DeliveryInfo`; `Hash` for `PublishOwnId`; `Debug` for `ClientBuilder`.
- `Error::is_timeout` and a public `ServiceError::new` for application tests.
- docs.rs labels for items that require the `serde` feature.
- Rustdoc search aliases for ISDS operation names and `# Errors` sections on fallible public functions.

### Changed

- **Breaking:** Renamed `Client::mark_message_downloaded` to `Client::mark_message_read`; it still calls `MarkMessageAsDownloaded`.
- **Breaking:** Renamed `AttachmentType` to `AttachmentRole`, `Attachment::meta_type`/`with_meta_type` to `role`/`with_role`, and `Attachment::up_file_guid`/`with_up_file_guid` to `parent_guid`/`with_parent_guid`.
- **Breaking:** Renamed `DataBox` fields: `box_type` → `data_box_type`, `last_name` → `surname`, `firm_name` → `business_name`, `birth_county` → `birth_district`, `birth_state` → `birth_country`, `address_state` → `address_country`, `address_zip_code` → `address_postal_code`, `address_number_in_street` → `address_orientation_number` (číslo orientační), `address_number_in_municipality` → `address_house_number` (číslo popisné), and `upper_id` → `superior_data_box_id`. `DataBox::state` is now `Option<DataBoxState>` instead of `Option<i64>`.
- **Breaking:** Renamed `MessageMetadata` fields `sender_org_unit`/`sender_org_unit_number` and `recipient_org_unit`/`recipient_org_unit_number` to `sender_organization_unit`/`sender_organization_unit_number` and `recipient_organization_unit`/`recipient_organization_unit_number`, `to_hands` to `for_attention_of`, and `legal_title_point` to `legal_title_letter`. `legal_title_law` is now `Option<u32>` and `legal_title_year` is `Option<u16>`.
- **Breaking:** Renamed `MessageEnvelope::sender`/`recipient` to `sender_name`/`recipient_name`.
- **Breaking:** Restructured received-message models: `MessageRecord` is `{ ordinal, envelope, status }`, `Message` is `{ envelope, status, integrity, attachments }`, `MessageEnvelopeDetails` is `{ envelope, status, integrity }`, and `DeliveryInfo` is `{ envelope, status, integrity, events }`. Replace, for example, `message.state` with `message.status.state`, `record.mode` with `record.status.mode`, and `message.hash` with `message.integrity.hash`. `MessageIntegrity::qualified_timestamp` is `Option<Bytes>` everywhere: an empty or nil `dmQTimestamp` is now `None` (downloads previously returned `Some` with empty bytes), and a missing one in envelope downloads or delivery information is `None` instead of an error. `MessageStatus::attachment_size_kb` is `Option<u64>`.
- **Breaking:** `MessageListQuery::offset`/`limit` and `MessagePage::offset`/`limit` are now `u32`.
- **Breaking:** Renamed `CreditQuery::from`/`to` to `start`/`end` (the end stays exclusive); `CreditQuery::history` takes `(id, start, end)`.
- **Breaking:** `MessageState`, `AttachmentRole`, and `DataBoxType` compare by their wire code, so a raw-code fallback equals the matching named variant (for example `MessageState::Unknown(1) == MessageState::Submitted`).
- **Breaking:** `Error::InvalidInput` field names now name the offending Rust field or setting, for example `data_box_id`, `data_box_type`, `start`, and `end`.
- `Error::Transport` no longer repeats the underlying error in its message (it remains the `source`), and `Error::Service` displays the service error transparently.
- Crate documentation now lives in the crate root instead of including the README; README Rust examples are still compiled as doctests.
- Updated `sha2` to 0.11 and `sha3` to 0.12; supported attachment hashes retain their existing behavior.
- Declared Rust 1.89 as the minimum supported Rust version and added all-target/all-feature CI verification at that version.
- Base64 decoding skips the whitespace-removal copy when the encoded content contains no whitespace.
- The release workflow runs the complete CI workflow, including the MSRV and musl jobs, before publishing.
- The published package no longer contains repository-only files such as `.github/` and `AGENTS.md`.
- The license now names Interactive Solutions s.r.o. as the copyright holder.

### Removed

- Removed the direct `futures-util` and `hex` dependencies and the `reqwest` `stream` feature.

### Fixed

- Inline XML attachments keep their original text; only the root element gains the namespace declarations it inherited from the response.
- Messages delivered by fiction are no longer skipped by the inbox-worker example.
- Hardened response parsing against small inputs that cause excessive CPU use: per-element and per-document attribute limits and a namespace-declaration limit now apply before parsing, in addition to the node limit and DTD rejection.
- Required `roxmltree` 0.21.2 or newer, which parses nested elements iteratively, so deeply nested responses cannot overflow the stack.
- Removed the redundant package homepage metadata that caused a Cargo warning.

## [0.1.0] - 2026-11-20

### Added

- Asynchronous, cheaply cloneable client with explicit test or production environment selection.
- Username/password authentication over TLS using `reqwest` and rustls, without `libdatovka`; the current backend builds bundled native code through `aws-lc-rs`/`aws-lc-sys` and may require a supported C/CMake toolchain.
- Databox state checks, exact and criteria-based lookup, owner information, current credit, and credit history.
- Standard and large-message sending with automatic or forced mode selection, decoded-attachment limits, and verified large-attachment upload hashes.
- Sent and received message listing, automatic or forced message download, envelope download, delivery information, and mark-read operations.
- Validated message and databox identifiers, descriptive databox types, and optional serde support for identifiers.
- Structured transport, HTTP, SOAP, service-status, size-limit, and response-decoding errors.
- Consumer examples, offline tests, and opt-in lifecycle tests for the official ISDS test environment.
- Optional `tracing` instrumentation with privacy-safe request spans and response metadata.
- Typed service-error classification for messages not yet downloadable and delivery still in progress.
- Continuous integration for individual optional features and all-feature `x86_64-unknown-linux-musl` builds.

### Changed

- Standardized public date/time compatibility on `jiff` 0.2 (currently 0.2.46), allowing downstream `jiff` 0.2 values to be used directly.

### Fixed

- Disabled reqwest protocol-NACK retries, preserving the no-automatic-retry guarantee under downstream HTTP/2 or HTTP/3 feature unification.
- Hardened responses with requested-message ID correlation, complete scalar text, standalone inline-XML namespaces, singleton cardinality, attachment-count checks, bounded XML complexity, and token-safe parser errors.
- Made authentication errors take precedence over body-read failures and redacted both credential fields from debugging output.
- Corrected the credit-history example to query today and the previous six `Europe/Prague` calendar dates, with tomorrow as the exclusive upper bound.
- Switched inbox retry handling and live-test polling to typed service-error kinds.
- Documented returned-message ID validation and corrected native-build and dependency-logging guidance.

[Unreleased]: https://github.com/interaso/isds/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/interaso/isds/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/interaso/isds/releases/tag/v0.1.0
