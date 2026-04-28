use chrono::{DateTime, Utc};
use clap::Parser;
use dmi_climate_weather::get_climate_data;
use polars::prelude::*;
use reqwest::Client;
use std::fs::{self, File};
use std::path::Path;

const DMI_CLIMATE_API_URL: &str =
    "https://dmigw.govcloud.dk/v2/climateData/collections/10kmGridValue/items";

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    #[arg(short, long)]
    cell_id: String,

    #[arg(short, long)]
    from_date: String,

    #[arg(short, long)]
    to_date: String,

    #[arg(short, long, num_args = 1..)]
    params: Vec<String>,

    #[arg(short, long, default_value = "./data/dmi")]
    output_dir: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    println!("--- Starting weather retrieval ---");
    println!("Cell ID: {}", args.cell_id);

    let client = Client::new();
    let mut fetched_frames = Vec::new();

    // 1. FETCH & DROP 'id'
    for param in &args.params {
        println!("Fetching CLIMATE data for {}...", param);

        // This match statement gracefully handles API failures
        match get_climate_data(
            &client,
            DMI_CLIMATE_API_URL,
            &args.cell_id,
            param,
            &args.from_date,
            &args.to_date,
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

    // 1. Get the schema of our joined table
    let schema = combined_lf.collect_schema()?;

    // 2. Explicitly put our keys first
    let mut ordered_cols = vec![col("cell_id"), col("from_time"), col("to_time")];

    // 3. Dynamically add the remaining parameter columns
    for name in schema.iter_names() {
        let name_str = name.as_str();
        if name_str != "cell_id" && name_str != "from_time" && name_str != "to_time" {
            ordered_cols.push(col(name_str));
        }
    }

    // 4. Apply the exact order and sort chronologically
    combined_lf = combined_lf
        .select(ordered_cols)
        .sort(vec!["from_time"], Default::default());
    // ---------------------------------------------------------

    // 3. GENERATE PATH & SINK PARQUET
    let parsed_date = args.from_date.parse::<DateTime<Utc>>()?;
    let year = parsed_date.format("%Y").to_string();
    let month = parsed_date.format("%m").to_string();
    let ymd = parsed_date.format("%Y%m%d").to_string();

    let dir_path = Path::new(&args.output_dir)
        .join("climateData")
        .join(&args.cell_id)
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
