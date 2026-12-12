//! SRV-WFL-024: schedule triggers fire on the injected clock and survive restarts.
use super::Harness;

const HOUR: u64 = 3_600_000;

#[tokio::test(flavor = "multi_thread")]
async fn an_interval_fires_once_per_period() {
    let h = Harness::new().await;
    h.ready().await;
    h.logging("w", "schedule: { every: 1h }", "fired");
    h.advance_scheduled(0).await;
    h.advance_scheduled(HOUR - 1000).await;
    h.stays_at("w", 0).await;
    h.advance_scheduled(2000).await;
    h.wait_runs("w", 1).await;
    h.stays_at("w", 1).await;
    h.advance_scheduled(HOUR).await;
    h.wait_runs("w", 2).await;
    assert_eq!(h.log(), ["fired", "fired"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_neither_replays_nor_duplicates_and_skips_missed_runs() {
    let mut h = Harness::new().await;
    h.ready().await;
    h.logging("w", "schedule: { every: 1h }", "fired");
    h.advance_scheduled(0).await;
    h.advance_scheduled(HOUR + 1000).await;
    h.wait_runs("w", 1).await;
    // Down for five periods: the missed fires are skipped, not replayed.
    h.restart_after(5 * HOUR).await;
    h.advance_scheduled(0).await;
    h.stays_at("w", 0).await;
    assert_eq!(h.log().len(), 1);
    // The next boundary after the outage still fires exactly once.
    h.advance_scheduled(HOUR).await;
    h.until("the next period's fire", || h.log().len() == 2)
        .await;
    h.stays_at("w", 1).await;
    // A restart inside a period keeps its place.
    h.restart_after(HOUR / 2).await;
    h.advance_scheduled(0).await;
    h.stays_at("w", 0).await;
    h.advance_scheduled(HOUR / 2 + 1000).await;
    h.until("the third fire", || h.log().len() == 3).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cron_fires_in_the_triggers_time_zone() {
    // The clock starts at 2023-11-14 22:13:20 UTC.
    let h = Harness::new().await;
    h.ready().await;
    h.logging(
        "utc",
        "schedule: { cron: \"0 9 * * *\", timezone: UTC }",
        "utc",
    );
    h.logging(
        "tokyo",
        "schedule: { cron: \"0 9 * * *\", timezone: Asia/Tokyo }",
        "tokyo",
    );
    h.advance_scheduled(0).await;
    // 00:00 UTC is 09:00 in Tokyo, and 09:00 UTC is 10h46m40s away.
    h.advance_scheduled(6_400_000 + 1000).await;
    h.wait_runs("tokyo", 1).await;
    h.stays_at("utc", 0).await;
    h.advance_scheduled(38_800_000 - 6_400_000).await;
    h.wait_runs("utc", 1).await;
    assert_eq!(h.log(), ["tokyo", "utc"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn editing_a_trigger_starts_its_schedule_afresh() {
    let h = Harness::new().await;
    h.ready().await;
    h.logging("w", "schedule: { every: 1h }", "fired");
    h.advance_scheduled(0).await;
    h.advance_scheduled(HOUR / 2).await;
    h.logging("w", "schedule: { every: 2h }", "fired");
    h.advance_scheduled(0).await;
    h.advance_scheduled(HOUR + 1000).await;
    h.stays_at("w", 0).await;
    h.advance_scheduled(HOUR).await;
    h.wait_runs("w", 1).await;
}
