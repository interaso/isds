//! Downloads a message automatically and displays its metadata and delivery events.

use std::error::Error;
use std::{env, io};

use isds::MessageId;

mod common;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let raw_id = env::args().nth(1).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: download_message <message-id>",
        )
    })?;
    let id = MessageId::new(raw_id)?;
    let client = common::client()?;

    // Automatically selects standard or large-message download.
    let message = client.download_message(&id, None).await?;
    println!(
        "message {}: state={:?}, mode={:?}, attachments={}",
        message.envelope.id,
        message.status.state,
        message.status.mode,
        message.attachments.len()
    );
    for attachment in &message.attachments {
        println!(
            "attachment {}: type={}, role={}, bytes={}",
            attachment.description(),
            attachment.mime_type(),
            attachment.role().as_str(),
            attachment.content().len()
        );
    }

    let delivery = client.delivery_info(&id).await?;
    println!("delivery state: {:?}", delivery.status.state);
    for event in delivery.events {
        println!("event at {:?}: {:?}", event.time, event.description);
    }

    // Persist the message durably and idempotently in your application first.
    // After that transaction succeeds, mark it as read:
    // client.mark_message_read(&id).await?;

    Ok(())
}
