use chrono::{DateTime, Utc};
use utm::wsg84_utm_to_lat_lon;

/// Validates that a cell_id matches the expected DMI grid format
pub fn validate_cell_id(cell_id: &str) -> Result<(), Box<dyn std::error::Error>> {
    let parts: Vec<&str> = cell_id.split('_').collect();

    if parts.len() != 3 || parts[0] != "10km" {
        return Err(format!(
            "Invalid cell_id '{}'. Expected format: '10km_XXX_YY'",
            cell_id
        )
        .into());
    }

    if parts[1].parse::<f64>().is_err() || parts[2].parse::<f64>().is_err() {
        return Err(format!(
            "Invalid cell_id '{}'. The coordinates must be numbers.",
            cell_id
        )
        .into());
    }

    Ok(())
}

/// Dynamically converts a DMI 10km cell_id to a center-point Latitude & Longitude
pub fn get_coords_for_cell(cell_id: &str) -> Result<(f64, f64), Box<dyn std::error::Error>> {
    validate_cell_id(cell_id)?;

    let parts: Vec<&str> = cell_id.split('_').collect();
    let northing_km: f64 = parts[1].parse().unwrap();
    let easting_km: f64 = parts[2].parse().unwrap();

    let northing_meters = (northing_km * 10_000.0) + 5_000.0;
    let easting_meters = (easting_km * 10_000.0) + 5_000.0;

    let (lat, lon) = wsg84_utm_to_lat_lon(easting_meters, northing_meters, 32, 'N')
        .map_err(|e| format!("Coordinate math failed: {:?}", e))?;

    Ok((lat, lon))
}

/// Maps standard DMI parameter names to their hourly Open-Meteo equivalents
pub fn map_dmi_to_meteo(dmi_param: &str) -> &str {
    match dmi_param {
        "mean_temp" => "temperature_2m",
        "min_temp" => "temperature_2m",
        "max_temp" => "temperature_2m",
        "mean_wind_speed" => "wind_speed_10m",
        "mean_wind_dir" => "wind_direction_10m",
        "acc_precip" => "precipitation",
        "mean_pressure" => "surface_pressure",
        "mean_cloud_cover" => "cloud_cover",
        "mean_radiation" => "shortwave_radiation",
        other => other,
    }
}

/// Validates that the provided dates are in ISO 8601 format and chronologically correct
pub fn validate_date_range(
    from_date: &str,
    to_date: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let from_dt = from_date.parse::<DateTime<Utc>>().map_err(|_| {
        format!(
            "Invalid from_date '{}'. Must be ISO 8601 UTC format (e.g., '2026-04-01T00:00:00Z')",
            from_date
        )
    })?;

    let to_dt = to_date.parse::<DateTime<Utc>>().map_err(|_| {
        format!(
            "Invalid to_date '{}'. Must be ISO 8601 UTC format (e.g., '2026-04-03T00:00:00Z')",
            to_date
        )
    })?;

    if from_dt >= to_dt {
        return Err(format!(
            "Time-travel detected! 'from_date' ({}) must be strictly before 'to_date' ({}).",
            from_date, to_date
        )
        .into());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_cell_id() {
        // Happy path
        assert!(validate_cell_id("10km_617_50").is_ok());

        // Sad paths: Bad prefix, bad numbers, missing parts
        assert!(validate_cell_id("20km_617_50").is_err());
        assert!(validate_cell_id("10km_abc_50").is_err());
        assert!(validate_cell_id("10km_617").is_err());
        assert!(validate_cell_id("10km_617_50_extra").is_err());
    }

    #[test]
    fn test_get_coords_for_cell() {
        // Happy path
        let coords = get_coords_for_cell("10km_617_50");
        assert!(coords.is_ok());

        let (lat, lon) = coords.unwrap();
        // Check that it's roughly in Denmark (Lat ~55, Lon ~9)
        assert!(
            lat > 54.0 && lat < 58.0,
            "Latitude {} is outside expected bounds",
            lat
        );
        assert!(
            lon > 8.0 && lon < 13.0,
            "Longitude {} is outside expected bounds",
            lon
        );

        // Sad path: Must fail validation early
        assert!(get_coords_for_cell("10km_abc_50").is_err());
    }

    #[test]
    fn test_map_dmi_to_meteo() {
        // Known mappings
        assert_eq!(map_dmi_to_meteo("mean_temp"), "temperature_2m");
        assert_eq!(map_dmi_to_meteo("min_temp"), "temperature_2m");
        assert_eq!(map_dmi_to_meteo("acc_precip"), "precipitation");
        assert_eq!(map_dmi_to_meteo("mean_wind_speed"), "wind_speed_10m");

        // Fallback for unknown strings
        assert_eq!(map_dmi_to_meteo("custom_weird_param"), "custom_weird_param");
    }

    #[test]
    fn test_validate_date_range() {
        // Happy path
        assert!(validate_date_range("2026-04-01T00:00:00Z", "2026-04-03T00:00:00Z").is_ok());

        // Sad path: Time travel (from_date is AFTER to_date)
        assert!(validate_date_range("2026-04-05T00:00:00Z", "2026-04-01T00:00:00Z").is_err());

        // Sad path: Same exact timestamp (should usually be strictly before)
        assert!(validate_date_range("2026-04-01T00:00:00Z", "2026-04-01T00:00:00Z").is_err());

        // Sad path: Bad formats
        assert!(validate_date_range("2026-04-01", "2026-04-03").is_err()); // Missing time and Z
        assert!(validate_date_range("hello", "world").is_err());
    }
}
