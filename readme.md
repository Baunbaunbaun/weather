# DMI Climate Weather Fetcher 🌦️

A high-performance, standalone CLI tool written in Rust for fetching 10km grid-based climate data from the Danish Meteorological Institute (DMI) OGC API.

This tool is designed to be easily integrated into polyglot data pipelines (Python, DVC, C#, Java, TypeScript). It handles API pagination, dynamically processes requested parameters, and outputs a highly optimized, chronologically sorted, wide-format Parquet file.

## ✨ Features

* **Zero-Maintenance Parameters:** Automatically adapts to DMI API changes. It dynamically requests whatever parameters you pass to it. If a parameter is invalid or has no data, it fails gracefully, skips it, and processes the rest.
* **Wide-Format Parquet Output:** Joins multiple weather parameters into a single, clean time-series table.
* **Blazing Fast:** Powered by Rust's asynchronous `reqwest` and the `polars` DataFrame library.
* **Memory Efficient:** Uses Polars `LazyFrame` and streaming Parquet sinks to avoid loading massive datasets entirely into RAM.

## 🚀 Installation

Make sure you have the [Rust Toolchain](https://rustup.rs/) installed.

To compile and install the tool globally on your system, run this command from the root of the repository:

```bash
cargo install --path .
```

This will compile the optimized release binary and place it in your Cargo bin directory (usually `~/.cargo/bin`), which is automatically added to your system's PATH. You can now use the `dmi-climate-weather` command from anywhere!

## 💻 Usage

Run the tool via the command line by providing the grid cell ID, the date range (in UTC ISO format), the list of climate parameters, and an optional output directory.

### Example Command

```bash
dmi-climate-weather \
    --cell-id "10km_617_50" \
    --from-date "2026-04-01T00:00:00Z" \
    --to-date "2026-04-03T00:00:00Z" \
    --params mean_temp min_temp acc_precip max_wind_speed_10min
```
*(By default, this will save the Parquet file to `./data/dmi/climateData/...`)*

### Arguments

| Argument | Short | Description | Example |
| :--- | :--- | :--- | :--- |
| `--cell-id` | `-c` | The 10km grid cell identifier. | `10km_617_50` |
| `--from-date` | `-f` | Start time in UTC (ISO 8601). | `2026-04-01T00:00:00Z` |
| `--to-date` | `-t` | End time in UTC (ISO 8601). | `2026-04-20T00:00:00Z` |
| `--params` | `-p` | Space-separated list of DMI parameters. | `mean_temp acc_precip` |
| `--output-dir`| `-o` | Base directory for the output file. | `./data/dmi` (default) |

## 📁 Output Format

The tool automatically generates a structured directory based on the `cell_id` and the `from_date` (Year/Month). The output is a highly compressed `.parquet` file.

**Folder Structure:**

```text
./data/
└── climateData/
    └── 10km_617_50/
        └── 2026/
            └── 04/
                └── combined_20260401.parquet
```

**Data Structure (Wide Format):**
The resulting Parquet file is chronologically sorted by `from_time` with identifier columns pinned to the left. The `from_time` and `to_time` columns are saved as native, timezone-naive Parquet Datetimes for immediate use in analytical tools.

### Schema Types

* `cell_id`: **String** (UTF-8)
* `from_time`: **Datetime** (Int64, Microsecond precision, timezone-naive)
* `to_time`: **Datetime** (Int64, Microsecond precision, timezone-naive)
* `[parameters...]`: **Float64** (Standard 64-bit floating point for all weather measurements)

| cell_id | from_time | to_time | mean_temp | min_temp | acc_precip |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 10km_617_50 | 2026-04-01 00:00:00 | 2026-04-01 01:00:00 | 12.4 | 10.1 | 0.0 |
| 10km_617_50 | 2026-04-01 01:00:00 | 2026-04-01 02:00:00 | 13.1 | 11.2 | 1.2 |

## 🔗 DVC Integration

Because this is a globally installed binary, it can be seamlessly called from `dvc.yaml` stages, taking advantage of standard `params.yaml` templating:

```yaml
stages:
  fetch_weather:
    foreach: ${add_weather.locations}
    do:
      cmd: >
        time dmi-climate-weather \
          --cell-id ${item.cell_id} \
          --from-date ${dates.from_date}T00:00:00Z \
          --to-date ${dates.to_date}T00:00:00Z \
          --params ${add_weather.climate_parameters} \
          --output-dir data/dmi/${key}
      params:
      - add_weather.locations.${key}
      - add_weather.climate_parameters
      - dates
      outs:
      - data/dmi/${key}
```
