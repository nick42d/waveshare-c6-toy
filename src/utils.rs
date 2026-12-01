use core::{pin::Pin, task::Poll};
use pin_project::pin_project;

#[derive(Debug, defmt::Format)]
#[pin_project]
/// Struct for the [timer_future_in] and [timer_future_at] methods.
pub struct TimerFuture<T> {
    #[pin]
    timer: embassy_time::Timer,
    return_val: Option<T>,
}

impl<T> TimerFuture<T> {
    pub fn inspect_t(&self) -> Option<&T> {
        self.return_val.as_ref()
    }
}

/// Helper type representing a future that waits for duration and then returns T
/// - to allow it to be used in trait return type.
pub fn timer_future_in<T>(t: T, in_dur: embassy_time::Duration) -> TimerFuture<T> {
    TimerFuture {
        timer: embassy_time::Timer::after(in_dur),
        return_val: Some(t),
    }
}

/// Helper type representing a future that returns T at the specified instant.
/// - to allow it to be used in trait return type.
pub fn timer_future_at<T>(t: T, at: embassy_time::Instant) -> TimerFuture<T> {
    TimerFuture {
        timer: embassy_time::Timer::at(at),
        return_val: Some(t),
    }
}

impl<T> Future for TimerFuture<T> {
    type Output = T;
    fn poll(
        self: Pin<&mut Self>,
        cx: &mut core::task::Context<'_>,
    ) -> core::task::Poll<Self::Output> {
        let this = self.project();
        match this.timer.poll(cx) {
            // Panic safety: it's an error to poll this future if it's already returned Ready.
            Poll::Ready(_) => Poll::Ready(this.return_val.take().unwrap()),
            Poll::Pending => Poll::Pending,
        }
    }
}
