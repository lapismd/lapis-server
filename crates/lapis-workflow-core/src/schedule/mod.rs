//! Schedule arithmetic shared by every host (SRV-WFL-024).

mod cron;
mod next;

pub use cron::{Cron, CronError};
pub use next::{Next, next_fire};
