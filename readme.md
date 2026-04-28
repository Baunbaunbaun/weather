# DMI Climate Weather Fetcher & Forecaster 🌦️

A high-performance, standalone CLI tool written in Rust for fetching historical 10km grid-based climate data from the Danish Meteorological Institute (DMI) and retrieving high-resolution forecasts (powered by Open-Meteo's DMI Harmonie integration).

This tool is designed to be easily integrated into polyglot data pipelines (Python, DVC, C#, Java, TypeScript). It handles API pagination, dynamically converts coordinate systems, translates parameters on the fly, and outputs highly optimized, chronologically sorted, wide-format Parquet files.

## ✨ Features

- **Unified Historical & Forecast Data:** A single tool to fetch both past climate records and future weather predictions (up to 16 days) using the exact same workflow.
- **Seamless Translation Layer:** The tool acts as an abstraction layer. You request standard DMI parameters (like `mean_temp` or `acc_precip`) for forecasts, and the tool silently translates them to Open-Meteo equivalents, fetches the JSON, and renames them back for your Parquet output. Your ML pipelines never have to know the difference!
- **Dynamic Coordinate Math:** Automatically and safely translates DMI `10km_XXX_YY` grid identifiers into WGS84 Latitude & Longitude dead-center coordinates on the fly.
- **Zero-Maintenance Parameters:** Dynamically processes whatever parameters you pass to it. Fails gracefully and fast on bad inputs.
- **Wide-Format Parquet Output:** Joins multiple weather parameters into a single, clean time-series table ready for pandas/Polars.
- **Blazing Fast & Memory Efficient:** Powered by Rust's asynchronous `reqwest` and the `polars` DataFrame library.

## 🚀 Installation

Make sure you have the [Rust Toolchain](https://rustup.rs/) installed.

To compile and install the tool globally on your system, run this command from the root of the repository:

```bash
cargo install --path .
```

This will compile the optimized release binary and place it in your Cargo bin directory (usually `~/.cargo/bin`), which is automatically added to your system's PATH. You can now use the `dmi-climate-weather` command from anywhere!

## 💻 Usage

The CLI is split into two primary subcommands: `history` and `forecast`.

### 1. Fetching Historical Data (`history`)

Fetches past weather data from the DMI OGC API.

```bash
dmi-climate-weather history \
    --cell-id "10km_617_50" \
    --from-date "2026-04-01T00:00:00Z" \
    --to-date "2026-04-03T00:00:00Z" \
    --params mean_temp min_temp acc_precip max_wind_speed_10min
```

_(By default, this saves to `./data/dmi/climateData/...`)_

### 2. Fetching Forecast Data (`forecast`)

Fetches future weather predictions mapped to the exact center of the requested DMI grid cell.

```bash
dmi-climate-weather forecast \
    --cell-id "10km_617_50" \
    --days 7 \
    --params mean_temp acc_precip
```

_(By default, this saves to `./data/forecast/forecastData/...`)_

### Arguments Reference

#### Subcommand: `history`

| Argument       | Short | Description                             | Example                |
| :------------- | :---- | :-------------------------------------- | :--------------------- |
| `--cell-id`    | `-c`  | The 10km grid cell identifier.          | `10km_617_50`          |
| `--from-date`  | `-f`  | Start time in UTC (ISO 8601).           | `2026-04-01T00:00:00Z` |
| `--to-date`    | `-t`  | End time in UTC (ISO 8601).             | `2026-04-20T00:00:00Z` |
| `--params`     | `-p`  | Space-separated list of DMI parameters. | `mean_temp acc_precip` |
| `--output-dir` | `-o`  | Base directory for the output file.     | `./data/dmi` (default) |

#### Subcommand: `forecast`

| Argument       | Short | Description                             | Example                     |
| :------------- | :---- | :-------------------------------------- | :-------------------------- |
| `--cell-id`    | `-c`  | The 10km grid cell identifier.          | `10km_617_50`               |
| `--params`     | `-p`  | Space-separated list of DMI parameters. | `mean_temp acc_precip`      |
| `--days`       | `-d`  | Forecast horizon in days (1 to 16).     | `2` (default)               |
| `--output-dir` | `-o`  | Base directory for the output file.     | `./data/forecast` (default) |

## 📁 Output Format

The tool automatically generates a structured directory based on the command, the `cell_id`, and the date.

**History Folder Structure:**

```text
./data/
└── dmi/
    └── climateData/
        └── 10km_617_50/
            └── 2026/
                └── 04/
                    └── combined_20260401.parquet
```

**Forecast Folder Structure:**

```text
./data/
└── forecast/
    └── forecastData/
        └── 10km_617_50/
            └── forecast.parquet
```

**Data Structure (Wide Format):**
Both commands produce identical schemas. The Parquet file is chronologically sorted by `from_time` with identifier columns pinned to the left.

### Schema Types

- `cell_id`: **String** (UTF-8)
- `from_time`: **Datetime** (Int64, Microsecond precision, timezone-naive)
- `to_time`: **Datetime** (Int64, Microsecond precision, timezone-naive)
- `[parameters...]`: **Float64** (Standard 64-bit floating point)

| cell_id     | from_time           | to_time             | mean_temp | acc_precip |
| :---------- | :------------------ | :------------------ | :-------- | :--------- |
| 10km_617_50 | 2026-04-01 00:00:00 | 2026-04-01 01:00:00 | 12.4      | 0.0        |
| 10km_617_50 | 2026-04-01 01:00:00 | 2026-04-01 02:00:00 | 13.1      | 1.2        |

## 🔗 DVC Integration

Because this is a globally installed binary, it seamlessly drops into `dvc.yaml` stages using standard `params.yaml` templating.

You can set up a dual-pipeline: one stage for fetching historical training data, and another for fetching daily inference forecasts.

```yaml
stages:
  # 1. Fetch historical data for model training
  fetch_weather_history:
    foreach: ${add_weather.locations}
    do:
      cmd: >
        time dmi-climate-weather history \
          --cell-id ${item.cell_id} \
          --from-date ${dates.train_from_date}T00:00:00Z \
          --to-date ${dates.train_to_date}T00:00:00Z \
          --params ${add_weather.climate_parameters} \
          --output-dir data/training/dmi/${key}
      params:
        - add_weather.locations.${key}
        - add_weather.climate_parameters
        - dates
      outs:
        - data/training/dmi/${key}

  # 2. Fetch future forecasts for live model inference
  fetch_weather_forecast:
    foreach: ${add_weather.locations}
    do:
      cmd: >
        time dmi-climate-weather forecast \
          --cell-id ${item.cell_id} \
          --days ${inference.forecast_days} \
          --params ${add_weather.climate_parameters} \
          --output-dir data/inference/forecast/${key}
      params:
        - add_weather.locations.${key}
        - add_weather.climate_parameters
        - inference.forecast_days
      outs:
        - data/inference/forecast/${key}
```

## 📦 Using as a Rust Library

Because the core logic is decoupled from the CLI, you can easily use `dmi-climate-weather` as a dependency in other Rust projects.

First, add it to your `Cargo.toml`:

```toml
[dependencies]
# Point this to the local path of the repository
dmi-climate-weather = { path = "../dmi-climate-weather" }
tokio = { version = "1", features = ["full"] }
```

Then, you can call the asynchronous forecasting or history engines directly from your own Rust code without invoking the CLI:

```rust
use dmi_climate_weather::forecast::run_forecast;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let params = vec!["mean_temp".to_string(), "acc_precip".to_string()];

    // Fetch 5 days of forecast data directly into your app's data folder
    run_forecast("10km_617_50", &params, 5, "./my_app_data").await?;

    Ok(())
}
```
