pub mod forecast;
pub mod helpers;
pub mod history;

use chrono::DateTime;
use polars::prelude::*;
use reqwest::Client;
use serde::Deserialize;
use std::error::Error;

// --- 1. JSON Deserialization Structs ---
// These structs exactly match the shape of the DMI API JSON response.

#[derive(Deserialize, Debug)]
struct DmiResponse {
    features: Vec<Feature>,
    links: Option<Vec<Link>>,
}

#[derive(Deserialize, Debug)]
struct Feature {
    properties: Properties,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")] // Tells Serde to map "cellId" in JSON to "cell_id" in Rust
struct Properties {
    cell_id: String,
    value: f64,
    from: String,
    to: String,
}

#[derive(Deserialize, Debug)]
struct Link {
    rel: String,
}

// --- 2. The Fetching Function ---

/// Fetches paginated climate data from DMI and returns a Polars LazyFrame.
pub async fn get_climate_data(
    client: &Client,
    api_url: &str,
    cell_id: &str,
    parameter_id: &str,
    from_time_utc: &str,
    to_time_utc: &str,
) -> Result<LazyFrame, Box<dyn Error>> {
    let mut all_features = Vec::new();
    let mut offset = 0;
    let limit = 1000;

    let datetime_query = format!("{}/{}", from_time_utc, to_time_utc);

    loop {
        let limit_str = limit.to_string();
        let offset_str = offset.to_string();

        let query_params = vec![
            ("cellId", cell_id),
            ("parameterId", parameter_id),
            ("datetime", datetime_query.as_str()),
            ("timeResolution", "hour"),
            ("limit", limit_str.as_str()),
            ("offset", offset_str.as_str()),
        ];

        let response = client.get(api_url).query(&query_params).send().await?;
        response.error_for_status_ref()?;

        let data: DmiResponse = response.json().await?;

        let features_count = data.features.len();
        if features_count == 0 {
            break;
        }

        all_features.extend(data.features);

        let has_next = data
            .links
            .unwrap_or_default()
            .into_iter()
            .any(|link| link.rel == "next");

        if has_next {
            offset += limit;
        } else {
            break;
        }
    }

    if all_features.is_empty() {
        return Err(format!("No data found for parameter: {}", parameter_id).into());
    }

    let mut cell_ids: Vec<String> = Vec::with_capacity(all_features.len());
    let mut values: Vec<f64> = Vec::with_capacity(all_features.len());
    let mut from_times: Vec<i64> = Vec::with_capacity(all_features.len());
    let mut to_times: Vec<i64> = Vec::with_capacity(all_features.len());

    for feature in all_features {
        cell_ids.push(feature.properties.cell_id);
        values.push(feature.properties.value);

        let from_dt = DateTime::parse_from_rfc3339(&feature.properties.from)
            .expect("Failed to parse DMI from_time");
        let to_dt = DateTime::parse_from_rfc3339(&feature.properties.to)
            .expect("Failed to parse DMI to_time");

        from_times.push(from_dt.timestamp_micros());
        to_times.push(to_dt.timestamp_micros());
    }

    let s_cell_id = Series::new("cell_id".into(), cell_ids);
    let s_value = Series::new(parameter_id.into(), values);
    let s_from = Series::new("from_time".into(), from_times)
        .cast(&DataType::Datetime(TimeUnit::Microseconds, None))?;

    let s_to = Series::new("to_time".into(), to_times)
        .cast(&DataType::Datetime(TimeUnit::Microseconds, None))?;

    let height = s_cell_id.len();
    let df = DataFrame::new(
        height,
        vec![s_cell_id.into(), s_value.into(), s_from.into(), s_to.into()],
    )?;

    Ok(df.lazy())
}
