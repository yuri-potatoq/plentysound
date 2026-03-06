use crate::protocol::{ClientCommand, DaemonEvent, PlentyAPI, PlentyAPIResult};
use futures::stream::Stream;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

pub struct ProtocolStream<T, A>
where
    T: Send + 'static,
    A: ?Sized + PlentyAPI + Send + 'static
{
    api: Arc<A>,
    create_future:
        fn(&Arc<A>) -> Pin<Box<dyn Future<Output = PlentyAPIResult<Option<T>>> + Send>>,
    pending_future: Option<Pin<Box<dyn Future<Output = PlentyAPIResult<Option<T>>> + Send>>>,
    stream_name: &'static str,
}

impl<T, A> Stream for ProtocolStream<T, A>
where
    T: Send + std::fmt::Debug + 'static,
    A: ?Sized + PlentyAPI
{
    type Item = T;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        // If we don't have a pending future, create one
        if self.pending_future.is_none() {
            self.pending_future = Some((self.create_future)(&self.api));
        }

        if let Some(fut) = self.pending_future.as_mut() {
            match fut.as_mut().poll(cx) {
                Poll::Ready(Ok(Some(item))) => {
                    crate::log::log_info(format!(
                        "{}: received item {:?}",
                        self.stream_name, item
                    ));
                    self.pending_future = None; // Clear for next call
                    Poll::Ready(Some(item))
                }
                Poll::Ready(Ok(None)) => {
                    crate::log::log_info(format!("{}: connection closed", self.stream_name));
                    self.pending_future = None;
                    Poll::Ready(None)
                }
                Poll::Ready(Err(e)) => {
                    crate::log::log_error(format!("{}: error reading: {:?}", self.stream_name, e));
                    self.pending_future = None;
                    Poll::Ready(None)
                }
                Poll::Pending => Poll::Pending,
            }
        } else {
            Poll::Pending
        }
    }
}

// Type aliases and constructors for specific message types
pub type ClientCommandStream<A> = ProtocolStream<ClientCommand, A>;
pub type DaemonEventStream<A> = ProtocolStream<DaemonEvent, A>;

impl<A> ClientCommandStream<A> where A: ?Sized + PlentyAPI + 'static {
    pub fn new(api: Arc<A>) -> Self {
        ProtocolStream {
            api,
            create_future: |api| {
                let api = api.clone();
                Box::pin(async move { api.get_client_command().await })
            },
            pending_future: None,
            stream_name: "ClientCommandStream",
        }
    }
}

impl<A> DaemonEventStream<A> where A: ?Sized + PlentyAPI + 'static {
    pub fn new(api: Arc<A>) -> Self {
        ProtocolStream {
            api,
            create_future: |api| {
                let api = api.clone();
                Box::pin(async move { api.get_daemon_event().await })
            },
            pending_future: None,
            stream_name: "DaemonEventStream",
        }
    }
}
