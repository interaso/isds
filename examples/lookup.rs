//! Checks an exact data box ID and optionally searches by business name.

use std::error::Error;
use std::{env, io};

use isds::{DataBox, DataBoxId};

mod common;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args().skip(1);
    let raw_id = arguments.next().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: lookup <data-box-id> [business-name]",
        )
    })?;
    let business_name = arguments.next();
    let client = common::client()?;

    let id = DataBoxId::new(raw_id)?;
    let state = client.check_data_box(&id).await?;
    println!(
        "data box {id}: state={}, active={}",
        state.code(),
        state.is_active()
    );

    match client.find_data_box(&id).await? {
        Some(data_box) => {
            if let Some(data_box_type) = &data_box.data_box_type {
                println!("type={data_box_type}");
            }
            println!("open_addressing={:?}", data_box.open_addressing);
        }
        None => println!("data box {id} was not found"),
    }

    // Optional criteria-based search using the same client.
    if let Some(business_name) = business_name {
        let result = client
            .find_data_boxes(&DataBox {
                business_name: Some(business_name),
                ..DataBox::default()
            })
            .await?;
        println!(
            "matches={}, truncated={}, postal_delivery_restricted={}",
            result.boxes.len(),
            result.truncated,
            result.postal_delivery_restricted
        );
        for data_box in result.boxes {
            if let Some(id) = data_box.id {
                println!("match: {id}");
            }
        }
    }

    Ok(())
}
