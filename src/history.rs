use crate::helpers::{validate_cell_id, validate_date_range};
use chrono::{DateTime, Utc};
use polars::prelude::*;
use reqwest::Client;
use std::fs::{self, File};
use std::path::Path;

// 1. Import library function
use crate::get_climate_data;

// 2. Bring back the DMI API URL constant
const DMI_CLIMATE_API_URL: &str =
    "https://dmigw.govcloud.dk/v2/climateData/collections/10kmGridValue/items";

/// Fetches historical weather data from the DMI OGC API and saves it as a Parquet file.
///
/// This function handles dynamic parameter selection, time-based API pagination,
/// and joining multiple weather variables into a single wide-format DataFrame.
///
/// # Arguments
///
/// * `cell_id` - The 10km grid cell identifier (e.g., "10km_617_50").
/// * `from_date` - The start date in ISO 8601 UTC format (e.g., "2024-01-01T00:00:00Z").
/// * `to_date` - The end date in ISO 8601 UTC format (e.g., "2024-01-02T00:00:00Z").
/// * `params` - A slice of DMI weather parameters to fetch (e.g., `["mean_temp", "acc_precip"]`).
/// * `output_dir` - The base directory where the nested output folders and Parquet file will be saved.
///
/// # Errors
///
/// Returns an error if the dates are invalid, the cell ID is malformed,
/// the DMI API request fails, or the Parquet file cannot be written to disk.
pub async fn run_history(
    cell_id: &str,
    from_date: &str,
    to_date: &str,
    params: &[String],
    output_dir: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    validate_cell_id(cell_id)?;
    validate_date_range(from_date, to_date)?;

    println!("--- Starting HISTORICAL weather retrieval ---");
    println!("Cell ID: {}", cell_id);

    let client = Client::new();
    let mut fetched_frames = Vec::new();

    // 1. FETCH & DROP 'id'
    for param in params {
        println!("Fetching CLIMATE data for {}...", param);
        // This match statement gracefully handles API failures
        match get_climate_data(
            &client,
            DMI_CLIMATE_API_URL,
            cell_id,
            param,
            from_date,
            to_date,
        )
        .await
        {
            Ok(lazy_frame) => {
                fetched_frames.push(lazy_frame);
            }
            Err(e) => {
                eprintln!("⚠️ Skipping '{}': {}", param, e);
            }
        }
    }

    if fetched_frames.is_empty() {
        println!("❌ No valid data fetched for any parameters. Exiting.");
        std::process::exit(1); // Return an error code so e.g. DVC knows the step failed
    }

    // 2. COMBINE FRAMES
    println!("Merging parameters into a single table...");
    let mut combined_lf = fetched_frames.remove(0);

    for next_lf in fetched_frames {
        combined_lf = combined_lf
            .join_builder()
            .with(next_lf)
            .left_on(vec![col("cell_id"), col("from_time"), col("to_time")])
            .right_on(vec![col("cell_id"), col("from_time"), col("to_time")])
            .how(JoinType::Full)
            .coalesce(JoinCoalesce::CoalesceColumns)
            .finish();
    }

    // a. Get the schema of our joined table
    let schema = combined_lf.collect_schema()?;

    // b. Explicitly put our keys first
    let mut ordered_cols = vec![col("cell_id"), col("from_time"), col("to_time")];

    // c. Dynamically add the remaining parameter columns
    for name in schema.iter_names() {
        let name_str = name.as_str();
        if name_str != "cell_id" && name_str != "from_time" && name_str != "to_time" {
            ordered_cols.push(col(name_str));
        }
    }

    // d. Apply the exact order and sort chronologically
    combined_lf = combined_lf
        .select(ordered_cols)
        .sort(vec!["from_time"], Default::default());
    // ---------------------------------------------------------

    // 3. SINK TO PARQUET
    let parsed_date = from_date.parse::<DateTime<Utc>>()?;
    let year = parsed_date.format("%Y").to_string();
    let month = parsed_date.format("%m").to_string();
    let ymd = parsed_date.format("%Y%m%d").to_string();

    let dir_path = Path::new(output_dir)
        .join("climateData")
        .join(cell_id)
        .join(&year)
        .join(&month);

    fs::create_dir_all(&dir_path)?;

    let file_path = dir_path.join(format!("combined_{}.parquet", ymd));
    println!("Preparing to sink data to: {:?}", file_path);

    let mut df = combined_lf.collect()?;

    let file = File::create(&file_path)?;
    ParquetWriter::new(file).finish(&mut df)?;

    println!("✅ Success! Data saved.\n");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn test_run_history_fetches_and_saves() {
        // 1. Create temporary directory
        let temp_dir = tempfile::tempdir().unwrap();
        let output_path = temp_dir.path().to_str().unwrap();

        // 2. Setup fixed historical test parameters
        let cell_id = "10km_617_50";
        let from_date = "2024-01-01T00:00:00Z";
        let to_date = "2024-01-02T00:00:00Z"; // Just 1 day of data
        let params = vec!["mean_temp".to_string()];

        // 3. Run the historical fetcher
        let result = run_history(cell_id, from_date, to_date, &params, output_path).await;

        // 4. Assert it succeeded
        assert!(
            result.is_ok(),
            "History function crashed: {:?}",
            result.err()
        );

        // 5. Verify the directory structure was created (checking the base folder)
        let base_output_dir = temp_dir.path().join("climateData").join(cell_id);

        assert!(
            base_output_dir.exists(),
            "History base directory was not created at {:?}",
            base_output_dir
        );
    }
}
