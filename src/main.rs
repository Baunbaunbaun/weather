use clap::{Parser, Subcommand};
use dmi_climate_weather::forecast::run_forecast;
use dmi_climate_weather::history::run_history;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
#[command(propagate_version = true)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    History {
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
    },
    Forecast {
        #[arg(short, long)]
        cell_id: String,

        #[arg(short, long, num_args = 1..)]
        params: Vec<String>,

        #[arg(short, long, default_value_t = 2, value_parser = clap::value_parser!(u32).range(1..=16))]
        days: u32,

        #[arg(short, long, default_value = "./data/forecast")]
        output_dir: String,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match cli.command {
        Commands::History {
            cell_id,
            from_date,
            to_date,
            params,
            output_dir,
        } => {
            run_history(&cell_id, &from_date, &to_date, &params, &output_dir).await?;
        }
        Commands::Forecast {
            cell_id,
            params,
            days,
            output_dir,
        } => {
            run_forecast(&cell_id, &params, days, &output_dir).await?;
        }
    }

    Ok(())
}
