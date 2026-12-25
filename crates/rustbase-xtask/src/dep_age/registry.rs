//! Registry request pacing and bounded retries for a single command.

use std::cell::Cell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::{Ecosystem, days_from_civil};

/// Keep failures too, so another version of a busy package does not
/// restart a failed request sequence within the same gate.
#[derive(Default)]
pub(super) struct Cache {
    entries: HashMap<(Ecosystem, String), Result<Value, String>>,
}

impl Cache {
    pub(super) fn lookup(
        &mut self,
        eco: Ecosystem,
        name: &str,
        fetch: impl FnOnce() -> Result<Value, String>,
    ) -> Result<&Value, String> {
        self.entries
            .entry((eco, name.to_owned()))
            .or_insert_with(fetch)
            .as_ref()
            .map_err(Clone::clone)
    }
}

struct Response<'a> {
    code: u16,
    retry_after: &'a str,
    body: &'a [u8],
}

/// curl appends the final response code and Retry-After after the body.
/// Split from the end so pretty-printed JSON and redirects are harmless.
fn response(bytes: &[u8]) -> Result<Response<'_>, String> {
    let bad = || "missing registry response status".to_owned();
    let mut parts = bytes.rsplitn(3, |byte| *byte == b'\n');
    let retry_after = std::str::from_utf8(parts.next().ok_or_else(bad)?)
        .map_err(|e| e.to_string())?;
    let code = std::str::from_utf8(parts.next().ok_or_else(bad)?)
        .ok()
        .and_then(|code| code.parse().ok())
        .ok_or_else(bad)?;
    let body = parts.next().ok_or_else(bad)?;
    Ok(Response {
        code,
        retry_after,
        body,
    })
}

fn retry_delay(header: &str, now: i64, retry: u32) -> Result<u64, String> {
    if header.is_empty() {
        return Ok(1 << retry);
    }
    if let Ok(seconds) = header.parse() {
        return Ok(seconds);
    }
    let bad = || "invalid registry Retry-After".to_owned();
    let parts: Vec<_> = header.split_ascii_whitespace().collect();
    let [weekday, day, month, year, time, "GMT"] = parts.as_slice() else {
        return Err(bad());
    };
    if !weekday.ends_with(',') || year.len() != 4 {
        return Err(bad());
    }
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct",
        "Nov", "Dec",
    ];
    let month = months.iter().position(|m| m == month).ok_or_else(bad)?;
    let day = day.parse().map_err(|_| bad())?;
    let year = year.parse().map_err(|_| bad())?;
    let fields: Vec<_> = time
        .split(':')
        .map(str::parse::<i64>)
        .collect::<Result<_, _>>()
        .map_err(|_| bad())?;
    let [hour, minute, second] = fields.as_slice() else {
        return Err(bad());
    };
    if !(1..=31).contains(&day)
        || !(0..24).contains(hour)
        || !(0..60).contains(minute)
        || !(0..60).contains(second)
    {
        return Err(bad());
    }
    let month = u32::try_from(month + 1).map_err(|_| bad())?;
    let date = days_from_civil(year, month, day) * 86400
        + hour * 3600
        + minute * 60
        + second;
    Ok(u64::try_from(date.saturating_sub(now)).unwrap_or(0))
}

pub(super) struct Pacer {
    pub(super) start: Instant,
    next: Cell<Duration>,
}

impl Default for Pacer {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            next: Cell::default(),
        }
    }
}

impl Pacer {
    pub(super) fn get(
        &self,
        clock: impl Fn() -> Duration,
        sleep: impl Fn(Duration),
        mut request: impl FnMut() -> Result<Vec<u8>, String>,
        unix_seconds: impl Fn() -> i64,
    ) -> Result<Value, String> {
        let mut budget = Duration::from_secs(30);
        for retry in 0..=2 {
            let delay = self.next.get().saturating_sub(clock());
            if !delay.is_zero() {
                sleep(delay);
            }
            self.next.set(clock() + Duration::from_secs(1));
            let bytes = request()?;
            let reply = response(&bytes)?;
            match reply.code {
                200 => {
                    return serde_json::from_slice(reply.body).map_err(|e| {
                        format!("failed to parse registry JSON: {e}")
                    });
                }
                429 if retry < 2 => {
                    let delay =
                        retry_delay(reply.retry_after, unix_seconds(), retry)?;
                    let now = clock();
                    let wait = self
                        .next
                        .get()
                        .saturating_sub(now)
                        .max(Duration::from_secs(delay));
                    budget = budget.checked_sub(wait).ok_or(
                        "registry HTTP 429 exceeds the 30-second retry budget",
                    )?;
                    self.next.set(now + wait);
                }
                429 => return Err("registry HTTP 429 after two retries".into()),
                code => {
                    return Err(format!(
                        "registry request failed: HTTP {code}"
                    ));
                }
            }
        }
        unreachable!("the last response always returns")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[test]
    fn caches_each_package_once_per_ecosystem_and_run() {
        let calls = Cell::new(0);
        let mut cache = Cache::default();
        for eco in [
            Ecosystem::Cargo,
            Ecosystem::Npm,
            Ecosystem::Npm,
            Ecosystem::Cargo,
        ] {
            let result = cache
                .lookup(eco, "demo", || {
                    calls.set(calls.get() + 1);
                    Ok(serde_json::json!({"ecosystem": format!("{eco:?}")}))
                })
                .unwrap();
            assert_eq!(result["ecosystem"], format!("{eco:?}"));
        }
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn final_response_controls_retry_after() {
        let response = response(b"{\n  \"x\": 1\n}\n429\n4").unwrap();
        assert_eq!(response.code, 429);
        assert_eq!(response.retry_after, "4");
        assert_eq!(response.body, b"{\n  \"x\": 1\n}");
        assert!(super::response(b"bad output").is_err());
    }

    #[test]
    fn retry_after_accepts_seconds_and_http_dates() {
        let now = 784_111_777;
        assert_eq!(retry_delay("4", now, 0).unwrap(), 4);
        assert_eq!(
            retry_delay("Sun, 06 Nov 1994 08:49:42 GMT", now, 0).unwrap(),
            5
        );
        assert_eq!(retry_delay("", now, 1).unwrap(), 2);
        assert!(retry_delay("invalid", now, 0).is_err());
    }

    #[test]
    fn pacing_counts_toward_the_retry_budget() {
        let clock = Cell::new(Duration::ZERO);
        let mut replies =
            ["{}\n429\n30", "{}\n429\n0", "{}\n200\n"].into_iter();
        let result = Pacer::default().get(
            || clock.get(),
            |delay| clock.set(clock.get() + delay),
            || Ok(replies.next().unwrap().as_bytes().to_vec()),
            || 0,
        );
        assert!(result.unwrap_err().contains("budget"));
        assert_eq!(clock.get(), Duration::from_secs(30));
        assert_eq!(replies.len(), 1);
    }

    #[test]
    fn retry_budget_and_pacing_are_shared_across_requests() {
        let times = RefCell::new(Vec::new());
        let clock = Cell::new(Duration::ZERO);
        let sleep = |delay| clock.set(clock.get() + delay);
        let pacer = Pacer::default();
        let mut replies =
            [("429", "3"), ("429", ""), ("200", ""), ("200", "")].into_iter();
        for _ in 0..2 {
            let value = pacer
                .get(
                    || clock.get(),
                    sleep,
                    || {
                        times.borrow_mut().push(clock.get().as_secs());
                        let (code, header) = replies.next().unwrap();
                        Ok(format!("{{}}\n{code}\n{header}").into_bytes())
                    },
                    || 0,
                )
                .unwrap();
            assert_eq!(value, serde_json::json!({}));
        }
        assert_eq!(*times.borrow(), [0, 3, 5, 6]);
        for (reply, count, elapsed) in [
            ("{}\n429\n31", 1, 0),
            ("{}\n429\n20", 2, 20),
            ("{}\n429\n0", 3, 2),
            ("{}\n503\n", 1, 0),
            ("bad\n200\n", 1, 0),
        ] {
            let pacer = Pacer::default();
            let start = clock.get();
            let calls = Cell::new(0);
            let result = pacer.get(
                || clock.get(),
                sleep,
                || {
                    calls.set(calls.get() + 1);
                    Ok(reply.as_bytes().to_vec())
                },
                || 0,
            );
            assert!(result.is_err());
            assert_eq!(calls.get(), count);
            assert_eq!(clock.get().saturating_sub(start).as_secs(), elapsed);
        }
    }
}
