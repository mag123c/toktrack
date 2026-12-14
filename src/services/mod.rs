//! Services for data aggregation and processing

pub mod aggregator;
pub mod audit;
pub mod cache;
pub mod config;
pub mod data_loader;
pub mod normalizer;
pub mod pricing;
pub mod project_roots;
pub mod recap;
pub mod remote;
pub mod update_checker;
pub mod worktrees;

pub use aggregator::Aggregator;
pub use cache::DailySummaryCacheService;
pub use data_loader::DataLoaderService;
pub use normalizer::{display_name, normalize_model_name};
pub use pricing::PricingService;
pub use remote::{RemoteOptions, RemoteSourceService};
