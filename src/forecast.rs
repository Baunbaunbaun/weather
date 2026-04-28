use crate::helpers::{get_coords_for_cell, map_dmi_to_meteo};
use polars::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Deserialize, Debug)]
struct OpenMeteoResponse {
    hourly: HashMap<String, Value>,
}

/// Fetches hourly weather forecasts from Open-Meteo mapped to a specific DMI grid cell.
///
/// This function translates standard DMI parameter names into Open-Meteo equivalents,
/// dynamically calculates the exact geographic center (WGS84) of the provided DMI cell,
/// and writes the resulting timeline to a wide-format Parquet file.
///
/// # Arguments
///
/// * `cell_id` - The 10km grid cell identifier (e.g., "10km_617_50").
/// * `params` - A slice of DMI weather parameters to forecast (e.g., `["mean_temp", "acc_precip"]`).
/// * `days` - The forecast horizon in days (enforced 1 to 16).
/// * `output_dir` - The base directory where the nested output folders and Parquet file will be saved.
///
/// # Errors
///
/// Returns an error if the cell ID is malformed, the Open-Meteo API rejects the request
/// (e.g., due to an unrecognized translated parameter), or the file cannot be written.
pub async fn run_forecast(
    cell_id: &str,
    params: &[String],
    days: u32,
    output_dir: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    println!("--- Starting FORECAST retrieval ---");

    let (lat, lon) = get_coords_for_cell(cell_id)?;
    println!(
        "Translated cell {} to exact center -> Lat: {:.4}, Lon: {:.4}",
        cell_id, lat, lon
    );

    let meteo_params: Vec<&str> = params
        .iter()
        .map(|p| map_dmi_to_meteo(p.as_str()))
        .collect();

    let params_str = meteo_params.join(",");

    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&hourly={}&wind_speed_unit=ms&forecast_days={}",
        lat, lon, params_str, days
    );

    println!("Fetching {} days of forecast ... ", days);

    let client = reqwest::Client::new();
    let response = client
        .get(&url)
        .send()
        .await?
        .json::<OpenMeteoResponse>()
        .await?;

    // 1. Extract the time array safely
    let time_array = response
        .hourly
        .get("time")
        .ok_or("No time array found in response")?
        .as_array()
        .unwrap();

    let num_rows = time_array.len();
    println!("✅ Successfully fetched forecast data!");

    // 2. Prepare our standard identifier columns
    let mut from_times = Vec::with_capacity(num_rows);
    let mut to_times = Vec::with_capacity(num_rows);
    let cell_ids = vec![cell_id.to_string(); num_rows];

    for t in time_array {
        let t_str = t.as_str().unwrap();
        // Open-Meteo returns time like "2026-04-28T00:00"
        let dt = chrono::NaiveDateTime::parse_from_str(t_str, "%Y-%m-%dT%H:%M")
            .map_err(|e| format!("Failed to parse time {}: {}", t_str, e))?;

        from_times.push(dt.and_utc().timestamp_micros());

        let to_dt = dt + chrono::Duration::hours(1);
        to_times.push(to_dt.and_utc().timestamp_micros());
    }

    // 3. Start building our list of Polars Series (columns)
    let mut series_list = vec![
        Series::new("cell_id".into(), &cell_ids),
        Series::new("from_time".into(), &from_times)
            .cast(&DataType::Datetime(TimeUnit::Microseconds, None))?,
        Series::new("to_time".into(), &to_times)
            .cast(&DataType::Datetime(TimeUnit::Microseconds, None))?,
    ];

    // 4. Dynamically extract the weather data and name the columns using the DMI names!
    for dmi_param in params {
        let meteo_param = map_dmi_to_meteo(dmi_param);

        if let Some(data) = response.hourly.get(meteo_param) {
            let values: Vec<f64> = data
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_f64().unwrap_or(f64::NAN)) // Handle nulls safely
                .collect();

            // MAGIC: We name the column `dmi_param` so the pipeline stays perfectly consistent!
            series_list.push(Series::new(dmi_param.clone().into(), &values));
        }
    }

    // 5. Combine into a DataFrame
    // Polars 0.53+ requires us to convert Series into Columns, and pass the row height
    let columns: Vec<Column> = series_list.into_iter().map(|s| s.into()).collect();
    let mut df = DataFrame::new(num_rows, columns)?;

    // 6. Sink to Parquet
    let dir_path = std::path::Path::new(output_dir)
        .join("forecastData")
        .join(cell_id);
    std::fs::create_dir_all(&dir_path)?;

    let file_path = dir_path.join("forecast.parquet");
    let file = std::fs::File::create(&file_path)?;
    ParquetWriter::new(file).finish(&mut df)?;

    println!("✅ Success! Forecast Parquet saved to: {:?}", file_path);

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn test_run_forecast_fetches_and_saves() {
        // 1. Create a temporary directory that self-destructs after the test
        let temp_dir = tempfile::tempdir().unwrap();
        let output_path = temp_dir.path().to_str().unwrap();

        // 2. Setup our test parameters
        let cell_id = "10km_617_50";
        let params = vec!["mean_temp".to_string(), "acc_precip".to_string()];
        let days = 1; // Keep it to 1 day so the test runs quickly

        // 3. Run the actual function
        let result = run_forecast(cell_id, &params, days, output_path).await;

        // 4. Assert the function didn't crash
        assert!(
            result.is_ok(),
            "Forecast function crashed: {:?}",
            result.err()
        );

        // 5. Verify the Parquet file was actually written to the disk
        let expected_file = temp_dir
            .path()
            .join("forecastData")
            .join(cell_id)
            .join("forecast.parquet");

        assert!(
            expected_file.exists(),
            "Parquet file was not created at {:?}",
            expected_file
        );
    }
}
